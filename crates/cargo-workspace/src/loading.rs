use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;

use cargo_names::{BinaryName, PackageName};
use cargo_toml::{AbstractFilesystem, DepsSet, Manifest, OptionalFile, Product};

use crate::MemberDirectory;
use crate::directory::MANIFEST;
use crate::files::{Files, Kind};
use crate::lock::{LOCK, Lock};
use crate::member::{
    Binding, Dependency, DependencyKind, Edition, Member, Resolver, Target, TargetKind,
};
use crate::refusal::{Fault, LoadRefusal};

const GLOB_CHARACTERS: [char; 3] = ['*', '?', '['];

const CARGO_BUILD_DIRECTORIES: [&str; 4] = ["deps", "examples", "build", "incremental"];

const DEPENDENCY_TABLES: [(&str, DependencyKind); 5] = [
    ("dependencies", DependencyKind::Normal),
    ("dev-dependencies", DependencyKind::Development),
    ("dev_dependencies", DependencyKind::Development),
    ("build-dependencies", DependencyKind::Build),
    ("build_dependencies", DependencyKind::Build),
];

pub(crate) struct Loaded {
    pub members: Vec<Member>,
    pub outside: BTreeMap<MemberDirectory, Vec<Dependency>>,
    pub lock: Option<Lock>,
}

struct Read {
    table: toml::Table,
    manifest: Manifest,
}

enum Origin {
    Listed,
    DependedOn { by: String, dependency: String },
}

pub(crate) fn load(files: &impl Files) -> Result<Loaded, LoadRefusal> {
    let root_directory = MemberDirectory::root();
    let root = read(files, &root_directory)?.ok_or_else(|| LoadRefusal::ManifestUnreadable {
        manifest: root_directory.manifest(),
        fault: Fault::Absent,
    })?;
    let workspace = root.table.get("workspace").and_then(toml::Value::as_table);
    let root_package = root.table.get("package").and_then(toml::Value::as_table);
    if workspace.is_none() && root_package.is_none() {
        return Err(LoadRefusal::ManifestUnparsable {
            manifest: root_directory.manifest(),
            reason: "it declares neither a [package] nor a [workspace]".to_owned(),
        });
    }
    let resolver = resolver_of(&root.table)?;
    let lock = match files
        .read(LOCK)
        .map_err(|fault| LoadRefusal::ManifestUnreadable {
            manifest: LOCK.to_owned(),
            fault,
        })? {
        Some(text) => Some(Lock::parsed(&text)?),
        None => None,
    };

    let mut pending: Vec<(MemberDirectory, Origin)> = Vec::new();
    let excluded = match workspace {
        Some(workspace) => {
            let excluded = directories_named(workspace, "exclude")?;
            let mut listed = Vec::new();
            for entry in strings_in(workspace, "members") {
                match entry.contains(GLOB_CHARACTERS) {
                    true => listed.extend(
                        expanded(files, entry)?
                            .into_iter()
                            .filter(|directory| !is_excluded(directory, &excluded)),
                    ),
                    false => listed.push(joined_within_root(&root_directory, entry)?),
                }
            }
            if root_package.is_some() {
                listed.push(root_directory.clone());
            }
            pending.extend(
                listed
                    .into_iter()
                    .map(|directory| (directory, Origin::Listed)),
            );
            Some(excluded)
        }
        None => {
            pending.push((root_directory.clone(), Origin::Listed));
            None
        }
    };

    let mut members: BTreeMap<MemberDirectory, Member> = BTreeMap::new();
    let mut beyond: Vec<(MemberDirectory, Origin)> = Vec::new();
    while let Some((directory, origin)) = pending.pop() {
        if members.contains_key(&directory) {
            continue;
        }
        let read_here = match directory.is_root() {
            true => None,
            false => Some(read(files, &directory)?.ok_or_else(|| missing(&directory, origin))?),
        };
        let manifest = read_here.as_ref().unwrap_or(&root);
        let member = member_of(files, &directory, manifest, &root, resolver)?;
        for dependency in &member.dependencies {
            let Some(path) = &dependency.path else {
                continue;
            };
            let origin = Origin::DependedOn {
                by: member.manifest(),
                dependency: dependency.key.clone(),
            };
            match &excluded {
                Some(excluded) if !is_excluded(path, excluded) => {
                    pending.push((path.clone(), origin));
                }
                Some(_) | None => beyond.push((path.clone(), origin)),
            }
        }
        members.insert(directory, member);
    }

    let mut outside: BTreeMap<MemberDirectory, Vec<Dependency>> = BTreeMap::new();
    while let Some((directory, origin)) = beyond.pop() {
        if members.contains_key(&directory) || outside.contains_key(&directory) {
            continue;
        }
        let read_there = read(files, &directory)?.ok_or_else(|| missing(&directory, origin))?;
        let dependencies = dependencies_of(&read_there.manifest, &directory, false)?;
        for dependency in &dependencies {
            if let Some(path) = &dependency.path {
                beyond.push((
                    path.clone(),
                    Origin::DependedOn {
                        by: directory.manifest(),
                        dependency: dependency.key.clone(),
                    },
                ));
            }
        }
        outside.insert(directory, dependencies);
    }

    if let Some(lock) = &lock {
        for member in members.values() {
            let entries = lock.entries_for(&member.name);
            if entries != 1 {
                return Err(LoadRefusal::LockEntryNotUnique {
                    lock: LOCK.to_owned(),
                    member: member.name.clone(),
                    entries,
                });
            }
        }
    }

    Ok(Loaded {
        members: members.into_values().collect(),
        outside,
        lock,
    })
}

fn missing(directory: &MemberDirectory, origin: Origin) -> LoadRefusal {
    match origin {
        Origin::Listed => LoadRefusal::ManifestUnreadable {
            manifest: directory.manifest(),
            fault: Fault::Absent,
        },
        Origin::DependedOn { by, dependency } => LoadRefusal::DependencyMissing {
            manifest: by,
            dependency,
            directory: directory.clone(),
        },
    }
}

fn read(files: &impl Files, directory: &MemberDirectory) -> Result<Option<Read>, LoadRefusal> {
    let manifest = directory.manifest();
    let Some(bytes) = files
        .read(&manifest)
        .map_err(|fault| LoadRefusal::ManifestUnreadable {
            manifest: manifest.clone(),
            fault,
        })?
    else {
        return Ok(None);
    };
    let unparsable = |reason: String| LoadRefusal::ManifestUnparsable {
        manifest: manifest.clone(),
        reason,
    };
    let text = std::str::from_utf8(&bytes).map_err(|error| unparsable(error.to_string()))?;
    let table: toml::Table = toml::from_str(text).map_err(|error| unparsable(error.to_string()))?;
    for edition in stated_editions(&table) {
        if Edition::named(edition).is_none() {
            return Err(LoadRefusal::EditionUnrecognised {
                manifest,
                edition: edition.to_owned(),
            });
        }
    }
    let manifest_read =
        Manifest::from_slice(&bytes).map_err(|error| unparsable(error.to_string()))?;
    Ok(Some(Read {
        table,
        manifest: manifest_read,
    }))
}

fn stated_editions(table: &toml::Table) -> impl Iterator<Item = &str> {
    let package = table
        .get("package")
        .and_then(|package| package.get("edition"))
        .and_then(toml::Value::as_str);
    let workspace = table
        .get("workspace")
        .and_then(|workspace| workspace.get("package"))
        .and_then(|package| package.get("edition"))
        .and_then(toml::Value::as_str);
    package.into_iter().chain(workspace)
}

fn resolver_of(root: &toml::Table) -> Result<Resolver, LoadRefusal> {
    let root_package = root.get("package").and_then(toml::Value::as_table);
    let declared = root
        .get("workspace")
        .and_then(|workspace| workspace.get("resolver"))
        .or_else(|| root_package.and_then(|package| package.get("resolver")));
    if let Some(declared) = declared {
        return declared.as_str().and_then(Resolver::named).ok_or_else(|| {
            LoadRefusal::ManifestUnparsable {
                manifest: MemberDirectory::root().manifest(),
                reason: format!("the resolver {declared} is not one cargo has"),
            }
        });
    }
    let edition = match root_package.and_then(|package| package.get("edition")) {
        None => return Ok(Resolver::V1),
        Some(edition) if opts_into_the_workspace(edition) => root
            .get("workspace")
            .and_then(|workspace| workspace.get("package"))
            .and_then(|package| package.get("edition"))
            .ok_or_else(|| LoadRefusal::InheritsUnheld {
                manifest: MemberDirectory::root().manifest(),
                member: package_name_in(root),
                key: "workspace.package.edition".to_owned(),
            })?,
        Some(edition) => edition,
    };
    Ok(edition
        .as_str()
        .and_then(Edition::named)
        .map_or(Resolver::V1, Edition::implied_resolver))
}

fn package_name_in(table: &toml::Table) -> String {
    table
        .get("package")
        .and_then(|package| package.get("name"))
        .and_then(toml::Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn member_of(
    files: &impl Files,
    directory: &MemberDirectory,
    read: &Read,
    root: &Read,
    resolver: Resolver,
) -> Result<Member, LoadRefusal> {
    let manifest = directory.manifest();
    let unparsable = |reason: String| LoadRefusal::ManifestUnparsable {
        manifest: manifest.clone(),
        reason,
    };
    let Some(package) = read.table.get("package").and_then(toml::Value::as_table) else {
        return Err(unparsable("it declares no [package]".to_owned()));
    };
    let workspace = root.table.get("workspace").and_then(toml::Value::as_table);
    let binding = Binding {
        profile: root.table.get("profile").cloned(),
        patch: root.table.get("patch").cloned(),
        replace: root.table.get("replace").cloned(),
        resolver,
        inherited: inherited_by(&read.table, workspace, &manifest)?,
    };
    let edition = match package.get("edition") {
        None => Edition::E2015,
        Some(edition) => {
            let stated = match opts_into_the_workspace(edition) {
                true => binding.inherited.get("workspace.package.edition"),
                false => Some(edition),
            };
            stated
                .and_then(toml::Value::as_str)
                .and_then(Edition::named)
                .ok_or_else(|| unparsable(format!("its edition {edition} is not a string")))?
        }
    };

    let mut completed = read.manifest.clone();
    let workspace_manifest = workspace.map(|_| (&root.manifest, Path::new("")));
    completed
        .complete_from_abstract_filesystem(
            Beneath {
                files,
                directory: directory.clone(),
            },
            workspace_manifest,
        )
        .map_err(|error| unparsable(error.to_string()))?;
    let name = PackageName::try_from(completed.package().name())
        .map_err(|refusal| unparsable(refusal.to_string()))?;

    Ok(Member {
        targets: targets_of(&completed, directory)?,
        dependencies: dependencies_of(&completed, directory, true)?,
        metadata: package.get("metadata").cloned(),
        name,
        directory: directory.clone(),
        edition,
        binding,
    })
}

fn inherited_by(
    member: &toml::Table,
    workspace: Option<&toml::Table>,
    manifest: &str,
) -> Result<BTreeMap<String, toml::Value>, LoadRefusal> {
    let mut wanted: BTreeSet<(String, String)> = BTreeSet::new();
    if let Some(package) = member.get("package").and_then(toml::Value::as_table) {
        wanted.extend(opted_in_keys(package).map(|key| ("package".to_owned(), key.to_owned())));
    }
    let per_target = member
        .get("target")
        .and_then(toml::Value::as_table)
        .into_iter()
        .flat_map(|targets| targets.values().filter_map(toml::Value::as_table));
    for sections in std::iter::once(member).chain(per_target) {
        for (table, _) in DEPENDENCY_TABLES {
            if let Some(dependencies) = sections.get(table).and_then(toml::Value::as_table) {
                wanted.extend(
                    opted_in_keys(dependencies)
                        .map(|key| ("dependencies".to_owned(), key.to_owned())),
                );
            }
        }
    }

    let unheld = |key: String| LoadRefusal::InheritsUnheld {
        manifest: manifest.to_owned(),
        member: package_name_in(member),
        key,
    };
    let mut inherited = BTreeMap::new();
    for (section, key) in wanted {
        let path = format!("workspace.{section}.{key}");
        let held = workspace
            .and_then(|workspace| workspace.get(&section))
            .and_then(|section| section.get(&key))
            .ok_or_else(|| unheld(path.clone()))?;
        inherited.insert(path, held.clone());
    }
    if member.get("lints").is_some_and(opts_into_the_workspace) {
        let lints = workspace
            .and_then(|workspace| workspace.get("lints"))
            .ok_or_else(|| unheld("workspace.lints".to_owned()))?;
        inherited.insert("workspace.lints".to_owned(), lints.clone());
    }
    Ok(inherited)
}

fn opts_into_the_workspace(value: &toml::Value) -> bool {
    value
        .as_table()
        .and_then(|table| table.get("workspace"))
        .and_then(toml::Value::as_bool)
        == Some(true)
}

fn opted_in_keys(table: &toml::Table) -> impl Iterator<Item = &str> {
    table
        .iter()
        .filter(|(_, value)| opts_into_the_workspace(value))
        .map(|(key, _)| key.as_str())
}

fn targets_of(
    manifest: &Manifest,
    directory: &MemberDirectory,
) -> Result<Vec<Target>, LoadRefusal> {
    let unparsable = |reason: String| LoadRefusal::ManifestUnparsable {
        manifest: directory.manifest(),
        reason,
    };
    let source_of = |product: &Product| -> Option<String> {
        product.path.as_deref().map(|path| {
            directory.joined(path).map_or_else(
                || path.replace('\\', "/"),
                |joined| joined.as_str().to_owned(),
            )
        })
    };
    let named = |product: &Product, what: &str| -> Result<String, LoadRefusal> {
        product
            .name
            .clone()
            .ok_or_else(|| unparsable(format!("a {what} target names no name")))
    };
    let mut targets = Vec::new();
    if let Some(library) = &manifest.lib
        && let Some(source) = source_of(library)
    {
        let crate_types = match library.proc_macro {
            true => vec!["proc-macro".to_owned()],
            false => library.crate_type.clone(),
        };
        targets.push(Target {
            name: named(library, "library")?,
            kind: TargetKind::Library { crate_types },
            source,
        });
    }
    for binary in &manifest.bin {
        let Some(source) = source_of(binary) else {
            continue;
        };
        let name = named(binary, "binary")?;
        if CARGO_BUILD_DIRECTORIES.contains(&name.as_str()) {
            return Err(unparsable(format!(
                "the binary {name} is named for a directory cargo builds into"
            )));
        }
        let binary_name = BinaryName::try_from(name.as_str())
            .map_err(|refusal| unparsable(refusal.to_string()))?;
        targets.push(Target {
            name,
            kind: TargetKind::Binary(binary_name),
            source,
        });
    }
    for (products, kind, what) in [
        (&manifest.example, TargetKind::Example, "example"),
        (&manifest.test, TargetKind::Test, "test"),
        (&manifest.bench, TargetKind::Bench, "bench"),
    ] {
        for product in products {
            let Some(source) = source_of(product) else {
                continue;
            };
            targets.push(Target {
                name: named(product, what)?,
                kind: kind.clone(),
                source,
            });
        }
    }
    if let Some(OptionalFile::Path(script)) = manifest.package().build.as_ref() {
        let script = script.to_string_lossy();
        targets.push(Target {
            name: "build-script-build".to_owned(),
            kind: TargetKind::BuildScript,
            source: directory.joined(&script).map_or_else(
                || script.replace('\\', "/"),
                |joined| joined.as_str().to_owned(),
            ),
        });
    }
    Ok(targets)
}

type Declared<'manifest> = (
    Option<String>,
    DependencyKind,
    &'manifest String,
    &'manifest cargo_toml::Dependency,
);

fn tables<'manifest>(
    platform: Option<&String>,
    normal: &'manifest DepsSet,
    dev: &'manifest DepsSet,
    build: &'manifest DepsSet,
) -> Vec<Declared<'manifest>> {
    [
        (DependencyKind::Normal, normal),
        (DependencyKind::Development, dev),
        (DependencyKind::Build, build),
    ]
    .into_iter()
    .flat_map(|(kind, set)| {
        set.iter()
            .map(move |(key, dependency)| (platform.cloned(), kind, key, dependency))
    })
    .collect()
}

fn dependencies_of(
    manifest: &Manifest,
    directory: &MemberDirectory,
    follows_inherited: bool,
) -> Result<Vec<Dependency>, LoadRefusal> {
    let mut declared = tables(
        None,
        &manifest.dependencies,
        &manifest.dev_dependencies,
        &manifest.build_dependencies,
    );
    for (platform, target) in &manifest.target {
        declared.extend(tables(
            Some(platform),
            &target.dependencies,
            &target.dev_dependencies,
            &target.build_dependencies,
        ));
    }

    let mut dependencies = Vec::new();
    for (platform, kind, key, dependency) in declared {
        let detail = dependency.detail();
        if detail.is_some_and(|detail| detail.inherited) && !follows_inherited {
            continue;
        }
        let package = detail
            .and_then(|detail| detail.package.as_deref())
            .unwrap_or(key);
        let package =
            PackageName::try_from(package).map_err(|refusal| LoadRefusal::ManifestUnparsable {
                manifest: directory.manifest(),
                reason: refusal.to_string(),
            })?;
        let path = match detail
            .and_then(|detail| detail.path.as_deref().map(|path| (path, detail.inherited)))
        {
            None => None,
            Some((path, inherited)) => {
                let base = match inherited {
                    true => MemberDirectory::root(),
                    false => directory.clone(),
                };
                Some(
                    base.joined(path)
                        .ok_or_else(|| LoadRefusal::PathClimbsOut {
                            manifest: directory.manifest(),
                            path: path.to_owned(),
                        })?,
                )
            }
        };
        dependencies.push(Dependency {
            package,
            key: key.clone(),
            kind,
            platform,
            path,
        });
    }
    dependencies.sort();
    Ok(dependencies)
}

fn strings_in<'table>(table: &'table toml::Table, key: &str) -> Vec<&'table str> {
    table
        .get(key)
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(toml::Value::as_str)
        .collect()
}

fn directories_named(
    workspace: &toml::Table,
    key: &str,
) -> Result<Vec<MemberDirectory>, LoadRefusal> {
    strings_in(workspace, key)
        .into_iter()
        .map(|entry| joined_within_root(&MemberDirectory::root(), entry))
        .collect()
}

fn joined_within_root(root: &MemberDirectory, entry: &str) -> Result<MemberDirectory, LoadRefusal> {
    root.joined(entry)
        .ok_or_else(|| LoadRefusal::PathClimbsOut {
            manifest: root.manifest(),
            path: entry.to_owned(),
        })
}

fn is_excluded(directory: &MemberDirectory, excluded: &[MemberDirectory]) -> bool {
    excluded
        .iter()
        .any(|exclusion| !exclusion.is_root() && exclusion.contains(directory.as_str()))
}

fn expanded(files: &impl Files, entry: &str) -> Result<Vec<MemberDirectory>, LoadRefusal> {
    let root = MemberDirectory::root();
    let normalised = entry.replace('\\', "/");
    let pattern = normalised.trim_start_matches("./").trim_end_matches('/');
    let unparsable = |reason: String| LoadRefusal::ManifestUnparsable {
        manifest: root.manifest(),
        reason,
    };
    let matcher = globset::GlobBuilder::new(pattern)
        .literal_separator(true)
        .build()
        .map_err(|error| unparsable(error.to_string()))?
        .compile_matcher();
    let literal: Vec<&str> = pattern
        .split('/')
        .take_while(|part| !part.contains(GLOB_CHARACTERS))
        .collect();
    let base = joined_within_root(&root, &literal.join("/"))?;
    let depth = match pattern.contains("**") {
        true => None,
        false => Some(pattern.split('/').count() - literal.len()),
    };

    let mut matched = Vec::new();
    let mut pending = vec![(base, 0)];
    while let Some((directory, descended)) = pending.pop() {
        if depth.is_some_and(|depth| descended >= depth) {
            continue;
        }
        let listing = files
            .entries_in(&directory)
            .map_err(|fault| LoadRefusal::ManifestUnreadable {
                manifest: directory.manifest(),
                fault,
            })?
            .unwrap_or_default();
        if let Some(undecodable) = listing
            .undecodable
            .iter()
            .find(|undecodable| undecodable.crate_directory)
        {
            return Err(LoadRefusal::ManifestUnreadable {
                manifest: format!("{}/{MANIFEST}", directory.beneath(&undecodable.lossy)),
                fault: Fault::NotUtf8,
            });
        }
        for (name, kind) in listing.named {
            if kind != Kind::Directory {
                continue;
            }
            let Some(child) = directory.joined(&name) else {
                continue;
            };
            if matcher.is_match(child.as_str()) {
                matched.push(child.clone());
            }
            pending.push((child, descended + 1));
        }
    }
    matched.sort();
    Ok(matched)
}

struct Beneath<'files, F: Files> {
    files: &'files F,
    directory: MemberDirectory,
}

impl<F: Files> AbstractFilesystem for Beneath<'_, F> {
    fn file_names_in(&self, relative: &str) -> std::io::Result<HashSet<Box<str>>> {
        let directory = self.directory.joined(relative).ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::NotFound, relative.to_owned())
        })?;
        match self.files.entries_in(&directory) {
            Ok(Some(listing)) => Ok(listing
                .named
                .into_keys()
                .map(String::into_boxed_str)
                .collect()),
            Ok(None) => Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                directory.to_string(),
            )),
            Err(fault) => Err(std::io::Error::other(fault.to_string())),
        }
    }
}
