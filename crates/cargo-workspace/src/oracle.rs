use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use child_answer::git_environment::{unredirected, without_a_console_window};
use child_answer::{Answered, CouldNotAsk, NotText, ask};
use serde::Deserialize;

use crate::directory::normalised;
use crate::member::{DependencyKind, EDITION, Member, Resolver, TargetSource};
use crate::{MemberDirectory, WorkingTree, Workspace};

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Difference {
    RefusedOnlyByModel(String),
    RefusedOnlyByCargo(String),
    MemberOnlyInModel(String),
    MemberOnlyInCargo(String),
    Manifest {
        member: String,
        model: String,
        cargo: String,
    },
    Edition {
        member: String,
        model: String,
        cargo: String,
    },
    Resolver {
        member: String,
        model: Resolver,
        cargo: Resolver,
    },
    Targets {
        member: String,
        model_only: BTreeSet<TargetView>,
        cargo_only: BTreeSet<TargetView>,
    },
    Dependencies {
        member: String,
        model_only: BTreeSet<Edge>,
        cargo_only: BTreeSet<Edge>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct TargetView {
    pub name: String,
    pub kinds: Vec<String>,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
pub struct Edge {
    pub name: String,
    pub rename: Option<String>,
    pub kind: Option<String>,
    pub target: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum Unanswered {
    #[error("cargo could not be run: {0}")]
    CouldNotAsk(#[from] CouldNotAsk),
    #[error("cargo answered with something other than text: {0}")]
    NotText(#[from] NotText),
    #[error("cargo answered JSON this could not read: {0}")]
    Unreadable(#[from] serde_json::Error),
    #[error("cargo named {}, which is not beneath {}", path.display(), root.display())]
    Outside { path: PathBuf, root: PathBuf },
}

#[derive(Debug, PartialEq, Eq)]
struct View {
    manifest: String,
    edition: String,
    targets: BTreeSet<TargetView>,
    dependencies: BTreeSet<Edge>,
}

#[derive(Deserialize)]
struct Metadata {
    packages: Vec<Package>,
    workspace_root: PathBuf,
}

#[derive(Deserialize)]
struct Package {
    name: String,
    manifest_path: PathBuf,
    edition: String,
    targets: Vec<CargoTarget>,
    dependencies: Vec<Edge>,
}

#[derive(Deserialize)]
struct CargoTarget {
    name: String,
    kind: Vec<String>,
    src_path: PathBuf,
}

pub fn compare(root: &Path) -> Result<Vec<Difference>, Unanswered> {
    let loaded = Workspace::load(WorkingTree::at(root));
    let mut asking = unredirected("cargo");
    without_a_console_window(&mut asking);
    asking
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .current_dir(root);
    match (loaded, ask(&mut asking)?.required()) {
        (Err(_), Err(_)) => Ok(Vec::new()),
        (Err(refusal), Ok(_)) => Ok(vec![Difference::RefusedOnlyByModel(refusal.to_string())]),
        (Ok(_), Err(refused)) => Ok(vec![Difference::RefusedOnlyByCargo(refused.to_string())]),
        (Ok(workspace), Ok(answered)) => compared(&workspace, &answered),
    }
}

fn compared(
    workspace: &Workspace<WorkingTree>,
    answered: &Answered,
) -> Result<Vec<Difference>, Unanswered> {
    let model: BTreeMap<String, View> = workspace
        .members()
        .map(|member| (member.name().to_string(), view_of(member)))
        .collect();
    let metadata: Metadata = serde_json::from_str(answered.said()?)?;
    let cargo = metadata
        .packages
        .into_iter()
        .map(|package| {
            let relative = |path: &Path| relative_to(path, &metadata.workspace_root);
            Ok((
                package.name,
                View {
                    manifest: relative(&package.manifest_path)?,
                    edition: package.edition,
                    targets: package
                        .targets
                        .into_iter()
                        .map(|target| {
                            Ok(TargetView {
                                name: target.name,
                                kinds: target.kind,
                                source: source_relative_to(
                                    &target.src_path,
                                    &metadata.workspace_root,
                                ),
                            })
                        })
                        .collect::<Result<_, Unanswered>>()?,
                    dependencies: package.dependencies.into_iter().collect(),
                },
            ))
        })
        .collect::<Result<BTreeMap<String, View>, Unanswered>>()?;

    let mut found = differences(&model, &cargo);
    found.extend(resolvers_differing(workspace, answered));
    Ok(found)
}

const VIRTUAL_ROOT_DEFAULTING_TO_ONE: &str = "virtual workspace defaulting to `resolver = \"1\"`";

fn resolvers_differing(workspace: &Workspace<WorkingTree>, answered: &Answered) -> Vec<Difference> {
    if !answered
        .complaint()
        .contains(VIRTUAL_ROOT_DEFAULTING_TO_ONE)
    {
        return Vec::new();
    }
    workspace
        .members()
        .filter(|member| member.binding().resolver() != Resolver::V1)
        .map(|member| Difference::Resolver {
            member: member.name().to_string(),
            model: member.binding().resolver(),
            cargo: Resolver::V1,
        })
        .collect()
}

fn view_of(member: &Member) -> View {
    View {
        manifest: member.manifest(),
        edition: EDITION.to_owned(),
        targets: member
            .targets()
            .iter()
            .map(|target| TargetView {
                name: target.name().to_owned(),
                kinds: target.kind().kinds(),
                source: spelled(target.source()),
            })
            .collect(),
        dependencies: member
            .dependencies()
            .iter()
            .map(|dependency| Edge {
                name: dependency.package().to_string(),
                rename: dependency.renamed().map(str::to_owned),
                kind: match dependency.kind() {
                    DependencyKind::Normal => None,
                    DependencyKind::Development => Some("dev".to_owned()),
                    DependencyKind::Build => Some("build".to_owned()),
                },
                target: dependency.platform().map(str::to_owned),
            })
            .collect(),
    }
}

fn differences(model: &BTreeMap<String, View>, cargo: &BTreeMap<String, View>) -> Vec<Difference> {
    let mut found = Vec::new();
    for name in model.keys().filter(|name| !cargo.contains_key(*name)) {
        found.push(Difference::MemberOnlyInModel(name.clone()));
    }
    for name in cargo.keys().filter(|name| !model.contains_key(*name)) {
        found.push(Difference::MemberOnlyInCargo(name.clone()));
    }
    for (name, modelled) in model {
        let Some(read) = cargo.get(name) else {
            continue;
        };
        let member = name.clone();
        if modelled.manifest != read.manifest {
            found.push(Difference::Manifest {
                member: member.clone(),
                model: modelled.manifest.clone(),
                cargo: read.manifest.clone(),
            });
        }
        if modelled.edition != read.edition {
            found.push(Difference::Edition {
                member: member.clone(),
                model: modelled.edition.clone(),
                cargo: read.edition.clone(),
            });
        }
        if modelled.targets != read.targets {
            found.push(Difference::Targets {
                member: member.clone(),
                model_only: modelled
                    .targets
                    .difference(&read.targets)
                    .cloned()
                    .collect(),
                cargo_only: read
                    .targets
                    .difference(&modelled.targets)
                    .cloned()
                    .collect(),
            });
        }
        if modelled.dependencies != read.dependencies {
            found.push(Difference::Dependencies {
                member,
                model_only: modelled
                    .dependencies
                    .difference(&read.dependencies)
                    .cloned()
                    .collect(),
                cargo_only: read
                    .dependencies
                    .difference(&modelled.dependencies)
                    .cloned()
                    .collect(),
            });
        }
    }
    found.sort();
    found
}

fn spelled(source: &TargetSource) -> String {
    match source {
        TargetSource::Beneath(beneath) => beneath.clone(),
        TargetSource::Outside(outside) => outside.to_string_lossy().replace('\\', "/"),
    }
}

fn source_relative_to(path: &Path, root: &Path) -> String {
    let placed = path.strip_prefix(root).unwrap_or(path);
    normalised(placed).to_string_lossy().replace('\\', "/")
}

fn relative_to(path: &Path, root: &Path) -> Result<String, Unanswered> {
    let outside = || Unanswered::Outside {
        path: path.to_path_buf(),
        root: root.to_path_buf(),
    };
    let relative = path.strip_prefix(root).map_err(|_| outside())?;
    MemberDirectory::of_relative(relative)
        .map(|relative| relative.as_str().to_owned())
        .ok_or_else(outside)
}

#[cfg(test)]
mod tests;
