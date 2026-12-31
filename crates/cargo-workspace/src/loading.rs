use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;

use cargo_names::PackageName;
use cargo_toml::{AbstractFilesystem, DepsSet, Manifest};

use crate::MemberDirectory;
use crate::closure::builds_with;
use crate::directory::MANIFEST;
use crate::exclusion::{Exclusion, Placement, names_no_workspace, placement, strings_in};
use crate::files::{Files, Kind};
use crate::lock::LOCK;
use crate::member::{Binding, Dependency, DependencyKind, EDITION, Member, Resolver};
use crate::refusal::{Fault, LoadRefusal};
use crate::targets::{Package, targets_of};

const GLOB_CHARACTERS: [char; 3] = ['*', '?', '['];

const DEPENDENCY_TABLES: [(&str, DependencyKind); 3] = [
    ("dependencies", DependencyKind::Normal),
    ("dev-dependencies", DependencyKind::Development),
    ("build-dependencies", DependencyKind::Build),
];

type Spelling = (&'static str, &'static str);

const UNDERSCORED_TABLES: [Spelling; 2] = [
    ("dev_dependencies", "dev-dependencies"),
    ("build_dependencies", "build-dependencies"),
];

const UNDERSCORED_LIBRARY_KEYS: [Spelling; 2] =
    [("crate_type", "crate-type"), ("proc_macro", "proc-macro")];

pub(crate) struct Loaded {
    pub members: Vec<Member>,
    pub outside: BTreeMap<MemberDirectory, Outside>,
    pub lock: Option<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Outside {
    pub dependencies: Vec<Dependency>,
    pub inherits_from: Option<MemberDirectory>,
    pub binding: Binding,
}

struct Raw {
    table: toml::Table,
    text: String,
}

impl Raw {
    fn workspace(&self) -> Option<&toml::Table> {
        self.table.get("workspace").and_then(toml::Value::as_table)
    }

    fn workspace_manifest(&self, manifest: &str) -> Result<Option<Manifest>, LoadRefusal> {
        let Some(workspace) = self.table.get("workspace") else {
            return Ok(None);
        };
        let unparsable = |reason: String| LoadRefusal::ManifestUnparsable {
            manifest: manifest.to_owned(),
            reason,
        };
        let only = toml::Table::from_iter([("workspace".to_owned(), workspace.clone())]);
        let text = toml::to_string(&only).map_err(|error| unparsable(error.to_string()))?;
        Manifest::from_str(&text)
            .map(Some)
            .map_err(|error| unparsable(error.to_string()))
    }
}

struct Parsed {
    table: toml::Table,
    package: toml::Table,
    manifest: Manifest,
    name: PackageName,
    inherited: BTreeMap<String, toml::Value>,
}

impl Parsed {
    fn of(
        raw: &Raw,
        directory: &MemberDirectory,
        workspace: Option<&toml::Table>,
    ) -> Result<Self, LoadRefusal> {
        let manifest = directory.manifest();
        let unparsable = |reason: String| LoadRefusal::ManifestUnparsable {
            manifest: manifest.clone(),
            reason,
        };
        let package = raw
            .table
            .get("package")
            .and_then(toml::Value::as_table)
            .ok_or_else(|| unparsable("it declares no [package]".to_owned()))?;
        supported_edition(package, workspace, &manifest)?;
        names_no_workspace(&raw.table, &manifest)?;
        if let Some((underscore, kebab)) = underscored_in(&raw.table) {
            return Err(unparsable(format!(
                "`{underscore}` is unsupported as of the {EDITION} edition; instead use `{kebab}`"
            )));
        }
        let parsed =
            Manifest::from_str(&raw.text).map_err(|error| unparsable(error.to_string()))?;
        let name = PackageName::try_from(
            package
                .get("name")
                .and_then(toml::Value::as_str)
                .unwrap_or_default(),
        )
        .map_err(|refusal| unparsable(refusal.to_string()))?;
        let inherited = inherited_by(wanted_by(&raw.table), &name, workspace, &manifest)?;
        Ok(Self {
            table: raw.table.clone(),
            package: package.clone(),
            manifest: parsed,
            name,
            inherited,
        })
    }

    fn completed(
        &self,
        files: &impl Files,
        directory: &MemberDirectory,
        workspace: Option<(&Raw, &MemberDirectory)>,
    ) -> Result<Manifest, LoadRefusal> {
        let workspace = match workspace {
            Some((raw, root)) => raw.workspace_manifest(&root.manifest())?,
            None => None,
        };
        let mut completed = self.manifest.clone();
        completed
            .complete_from_abstract_filesystem(
                Beneath {
                    files,
                    directory: directory.clone(),
                },
                workspace
                    .as_ref()
                    .map(|workspace| (workspace, Path::new(""))),
            )
            .map_err(|error| LoadRefusal::ManifestUnparsable {
                manifest: directory.manifest(),
                reason: error.to_string(),
            })?;
        Ok(completed)
    }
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
    let workspace = root.workspace();
    let root_package = root.table.get("package").and_then(toml::Value::as_table);
    if workspace.is_none() && root_package.is_none() {
        return Err(LoadRefusal::ManifestUnparsable {
            manifest: root_directory.manifest(),
            reason: "it declares neither a [package] nor a [workspace]".to_owned(),
        });
    }
    let resolver = resolver_of(&root.table)?;
    let bound_by = |inherited: &BTreeMap<String, toml::Value>| Binding {
        profile: root.table.get("profile").cloned(),
        patch: root.table.get("patch").cloned(),
        replace: root.table.get("replace").cloned(),
        resolver,
        inherited: inherited.clone(),
    };
    let lock = files
        .read(LOCK)
        .map_err(|fault| LoadRefusal::ManifestUnreadable {
            manifest: LOCK.to_owned(),
            fault,
        })?;

    let mut pending: Vec<(MemberDirectory, Origin)> = Vec::new();
    let exclusion = match workspace {
        Some(workspace) => {
            let exclusion = Exclusion::of(workspace);
            let mut listed = Vec::new();
            for entry in strings_in(workspace, "members") {
                match entry.contains(GLOB_CHARACTERS) {
                    true => listed.extend(
                        expanded(files, entry)?
                            .into_iter()
                            .filter(|directory| !exclusion.excludes(directory)),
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
            Some(exclusion)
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
        let parsed = Parsed::of(read_here.as_ref().unwrap_or(&root), &directory, workspace)?;
        let member = member_of(
            files,
            &directory,
            &parsed,
            workspace.map(|_| (&root, &root_directory)),
            bound_by(&parsed.inherited),
        )?;
        for dependency in &member.dependencies {
            let Some(path) = &dependency.path else {
                continue;
            };
            let origin = Origin::DependedOn {
                by: member.manifest(),
                dependency: dependency.key.clone(),
            };
            match &exclusion {
                Some(exclusion) if !exclusion.excludes(path) => {
                    pending.push((path.clone(), origin));
                }
                Some(_) | None => beyond.push((path.clone(), origin)),
            }
        }
        members.insert(directory, member);
    }

    let mut outside: BTreeMap<MemberDirectory, Outside> = BTreeMap::new();
    while let Some((directory, origin)) = beyond.pop() {
        if members.contains_key(&directory) || outside.contains_key(&directory) {
            continue;
        }
        let read_there = read(files, &directory)?.ok_or_else(|| missing(&directory, origin))?;
        let package = outside_package(files, &directory, &read_there, bound_by)?;
        for dependency in &package.dependencies {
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
        outside.insert(directory, package);
    }

    Ok(Loaded {
        members: members.into_values().collect(),
        outside,
        lock,
    })
}

fn outside_package(
    files: &impl Files,
    directory: &MemberDirectory,
    raw: &Raw,
    bound_by: impl Fn(&BTreeMap<String, toml::Value>) -> Binding,
) -> Result<Outside, LoadRefusal> {
    let held = match wanted_by(&raw.table).is_empty() {
        true => None,
        false => own_workspace_of(files, directory)?,
    };
    let parsed = Parsed::of(
        raw,
        directory,
        held.as_ref().and_then(|(_, raw)| raw.workspace()),
    )?;
    let Some((inherited_from, workspace_raw)) = held else {
        let reading = Reading::Outside {
            inherited_from: directory.clone(),
        };
        return Ok(Outside {
            dependencies: dependencies_of(&parsed.manifest, directory, reading)?,
            inherits_from: None,
            binding: bound_by(&parsed.inherited),
        });
    };
    let completed = parsed.completed(files, directory, Some((&workspace_raw, &inherited_from)))?;
    let reading = Reading::Outside {
        inherited_from: inherited_from.clone(),
    };
    Ok(Outside {
        dependencies: dependencies_of(&completed, directory, reading)?,
        inherits_from: Some(inherited_from),
        binding: bound_by(&parsed.inherited),
    })
}

fn own_workspace_of(
    files: &impl Files,
    directory: &MemberDirectory,
) -> Result<Option<(MemberDirectory, Raw)>, LoadRefusal> {
    for (at, beneath) in directory.climbing() {
        if let Some(raw) = read(files, &at)? {
            match placement(&raw.table, || Ok(beneath), &at.manifest())? {
                Placement::Holds => return Ok(Some((at, raw))),
                Placement::PassesOver => {}
            }
        }
    }
    Ok(None)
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

fn read(files: &impl Files, directory: &MemberDirectory) -> Result<Option<Raw>, LoadRefusal> {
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
    Ok(Some(Raw {
        table,
        text: text.to_owned(),
    }))
}

fn dependency_sections(manifest: &toml::Table) -> impl Iterator<Item = &toml::Table> {
    let platforms = manifest
        .get("target")
        .and_then(toml::Value::as_table)
        .into_iter()
        .flat_map(|targets| targets.values().filter_map(toml::Value::as_table));
    std::iter::once(manifest).chain(platforms)
}

fn underscored_in(table: &toml::Table) -> Option<Spelling> {
    let tables = dependency_sections(table).flat_map(|sections| {
        UNDERSCORED_TABLES
            .into_iter()
            .filter(|(underscore, _)| sections.contains_key(*underscore))
    });
    let library = table
        .get("lib")
        .and_then(toml::Value::as_table)
        .into_iter()
        .flat_map(|library| {
            UNDERSCORED_LIBRARY_KEYS
                .into_iter()
                .filter(|(underscore, _)| library.contains_key(*underscore))
        });
    tables.chain(library).next()
}

fn supported_edition(
    package: &toml::Table,
    workspace: Option<&toml::Table>,
    manifest: &str,
) -> Result<(), LoadRefusal> {
    let stated = match package.get("edition") {
        Some(edition) if opts_into_the_workspace(edition) => {
            match workspace
                .and_then(|workspace| WantedKey::entry("package", "edition").held_in(workspace))
            {
                Some(held) => Some(held),
                None => return Ok(()),
            }
        }
        stated => stated,
    };
    match stated.map(toml::Value::as_str) {
        Some(Some(EDITION)) => Ok(()),
        Some(Some(_)) | Some(None) | None => Err(LoadRefusal::EditionUnsupported {
            manifest: manifest.to_owned(),
            stated: stated.map(|edition| match edition.as_str() {
                Some(spelled) => spelled.to_owned(),
                None => edition.to_string(),
            }),
        }),
    }
}

fn resolver_of(root: &toml::Table) -> Result<Resolver, LoadRefusal> {
    let declared = root
        .get("workspace")
        .and_then(|workspace| workspace.get("resolver"))
        .or_else(|| {
            root.get("package")
                .and_then(|package| package.get("resolver"))
        });
    let Some(declared) = declared else {
        return Ok(match root.contains_key("package") {
            true => Resolver::OF_THE_EDITION,
            false => Resolver::OF_A_VIRTUAL_ROOT,
        });
    };
    declared
        .as_str()
        .and_then(Resolver::named)
        .ok_or_else(|| LoadRefusal::ManifestUnparsable {
            manifest: MemberDirectory::root().manifest(),
            reason: format!("the resolver {declared} is not one cargo has"),
        })
}

fn member_of(
    files: &impl Files,
    directory: &MemberDirectory,
    parsed: &Parsed,
    workspace: Option<(&Raw, &MemberDirectory)>,
    binding: Binding,
) -> Result<Member, LoadRefusal> {
    let completed = parsed.completed(files, directory, workspace)?;
    Ok(Member {
        targets: targets_of(
            files,
            &Package {
                directory,
                name: parsed.name.as_str(),
                table: &parsed.table,
                manifest: &parsed.manifest,
            },
        )?,
        dependencies: dependencies_of(&completed, directory, Reading::Member)?,
        metadata: parsed.package.get("metadata").cloned(),
        name: parsed.name.clone(),
        directory: directory.clone(),
        binding,
    })
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum WantedKey {
    Entry { section: String, key: String },
    Lints,
}

impl WantedKey {
    fn entry(section: &str, key: &str) -> Self {
        Self::Entry {
            section: section.to_owned(),
            key: key.to_owned(),
        }
    }

    fn spelled(&self) -> String {
        match self {
            Self::Entry { section, key } => format!("workspace.{section}.{key}"),
            Self::Lints => "workspace.lints".to_owned(),
        }
    }

    fn held_in<'workspace>(
        &self,
        workspace: &'workspace toml::Table,
    ) -> Option<&'workspace toml::Value> {
        match self {
            Self::Entry { section, key } => {
                workspace.get(section).and_then(|section| section.get(key))
            }
            Self::Lints => workspace.get("lints"),
        }
    }
}

#[derive(Default)]
struct Wanted {
    by_the_build: BTreeSet<WantedKey>,
    by_tests: BTreeSet<WantedKey>,
}

impl Wanted {
    fn is_empty(&self) -> bool {
        self.by_the_build.is_empty() && self.by_tests.is_empty()
    }
}

fn wanted_by(member: &toml::Table) -> Wanted {
    let mut wanted = Wanted::default();
    if let Some(package) = member.get("package").and_then(toml::Value::as_table) {
        wanted
            .by_the_build
            .extend(opted_in_keys(package).map(|key| WantedKey::entry("package", key)));
    }
    for sections in dependency_sections(member) {
        for (table, kind) in DEPENDENCY_TABLES {
            let Some(dependencies) = sections.get(table).and_then(toml::Value::as_table) else {
                continue;
            };
            let wanting = match builds_with(kind) {
                true => &mut wanted.by_the_build,
                false => &mut wanted.by_tests,
            };
            wanting.extend(
                opted_in_keys(dependencies).map(|key| WantedKey::entry("dependencies", key)),
            );
        }
    }

    if member.get("lints").is_some_and(opts_into_the_workspace) {
        wanted.by_the_build.insert(WantedKey::Lints);
    }
    wanted
}

fn inherited_by(
    wanted: Wanted,
    member: &PackageName,
    workspace: Option<&toml::Table>,
    manifest: &str,
) -> Result<BTreeMap<String, toml::Value>, LoadRefusal> {
    let held = |key: &WantedKey| {
        workspace
            .and_then(|workspace| key.held_in(workspace))
            .ok_or_else(|| LoadRefusal::InheritsUnheld {
                manifest: manifest.to_owned(),
                member: member.clone(),
                key: key.spelled(),
            })
    };
    for key in &wanted.by_tests {
        held(key)?;
    }
    wanted
        .by_the_build
        .iter()
        .map(|key| Ok((key.spelled(), held(key)?.clone())))
        .collect()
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

enum Reading {
    Member,
    Outside { inherited_from: MemberDirectory },
}

impl Reading {
    fn reads(&self, kind: DependencyKind) -> bool {
        match (self, kind) {
            (Reading::Outside { .. }, DependencyKind::Development) => false,
            (Reading::Member, _) | (Reading::Outside { .. }, _) => true,
        }
    }

    fn inherited_from(&self) -> MemberDirectory {
        match self {
            Reading::Member => MemberDirectory::root(),
            Reading::Outside { inherited_from } => inherited_from.clone(),
        }
    }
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
    reading: Reading,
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
        if !reading.reads(kind) {
            continue;
        }
        let detail = dependency.detail();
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
                    true => reading.inherited_from(),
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

fn joined_within_root(root: &MemberDirectory, entry: &str) -> Result<MemberDirectory, LoadRefusal> {
    root.joined(entry)
        .ok_or_else(|| LoadRefusal::PathClimbsOut {
            manifest: root.manifest(),
            path: entry.to_owned(),
        })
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
