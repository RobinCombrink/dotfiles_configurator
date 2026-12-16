use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;

use cargo_names::PackageName;
use cargo_toml::{AbstractFilesystem, DepsSet, Manifest};

use crate::MemberDirectory;
use crate::directory::MANIFEST;
use crate::exclusion::{Exclusion, strings_in};
use crate::files::{Files, Kind};
use crate::lock::{LOCK, Lock};
use crate::member::{Binding, Dependency, DependencyKind, Edition, Member, Resolver};
use crate::refusal::{Fault, LoadRefusal};
use crate::targets::{Package, targets_of};

const GLOB_CHARACTERS: [char; 3] = ['*', '?', '['];

const DEPENDENCY_TABLES: [&str; 3] = ["dependencies", "dev-dependencies", "build-dependencies"];

type Spelling = (&'static str, &'static str);

const UNDERSCORED_TABLES: [Spelling; 2] = [
    ("dev_dependencies", "dev-dependencies"),
    ("build_dependencies", "build-dependencies"),
];

const UNDERSCORED_LIBRARY_KEYS: [Spelling; 2] =
    [("crate_type", "crate-type"), ("proc_macro", "proc-macro")];

pub(crate) struct Loaded {
    pub members: Vec<Member>,
    pub outside: BTreeMap<MemberDirectory, Vec<Dependency>>,
    pub lock: Option<Lock>,
}

struct Read {
    table: toml::Table,
    manifest: Manifest,
    underscored: Vec<Spelling>,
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
    let root_package_named = match root_package {
        Some(package) => Some((package, name_of(&root, &root_directory)?)),
        None => None,
    };
    let resolver = resolver_of(&root.table, root_package_named.as_ref())?;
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
            match &exclusion {
                Some(exclusion) if !exclusion.excludes(path) => {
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
        let dependencies = outside_dependencies(files, &directory, &read_there)?;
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

fn outside_dependencies(
    files: &impl Files,
    directory: &MemberDirectory,
    read_there: &Read,
) -> Result<Vec<Dependency>, LoadRefusal> {
    let manifest = directory.manifest();
    let wanted = wanted_by(&read_there.table);
    if wanted.is_nothing() {
        return dependencies_of(
            &read_there.manifest,
            directory,
            Reading::Outside {
                inherited_from: directory.clone(),
            },
        );
    }
    let name = name_of(read_there, directory)?;
    let Some((inherited_from, workspace_read)) =
        own_workspace_of(files, directory, &read_there.table)?
    else {
        return Err(LoadRefusal::InheritsUnheld {
            manifest,
            member: name,
            key: wanted.first(),
        });
    };
    let workspace = workspace_read
        .table
        .get("workspace")
        .and_then(toml::Value::as_table);
    inherited_by(wanted, &name, workspace, &manifest)?;
    let mut completed = read_there.manifest.clone();
    completed
        .complete_from_abstract_filesystem(
            Beneath {
                files,
                directory: directory.clone(),
            },
            Some((&workspace_read.manifest, Path::new(""))),
        )
        .map_err(|error| LoadRefusal::ManifestUnparsable {
            manifest: manifest.clone(),
            reason: error.to_string(),
        })?;
    dependencies_of(&completed, directory, Reading::Outside { inherited_from })
}

fn own_workspace_of(
    files: &impl Files,
    directory: &MemberDirectory,
    table: &toml::Table,
) -> Result<Option<(MemberDirectory, Read)>, LoadRefusal> {
    let named = table
        .get("package")
        .and_then(|package| package.get("workspace"))
        .and_then(toml::Value::as_str);
    if let Some(named) = named {
        let root = directory
            .joined(named)
            .ok_or_else(|| LoadRefusal::PathClimbsOut {
                manifest: directory.manifest(),
                path: named.to_owned(),
            })?;
        return Ok(read(files, &root)?.map(|read| (root, read)));
    }
    let mut ancestor = Some(directory.clone());
    while let Some(at) = ancestor {
        if let Some(read) = read(files, &at)? {
            let excluded = match read.table.get("workspace").and_then(toml::Value::as_table) {
                None => true,
                Some(workspace) => relative_to(directory, &at)
                    .is_none_or(|relative| Exclusion::of(workspace).excludes(&relative)),
            };
            if !excluded {
                return Ok(Some((at, read)));
            }
        }
        ancestor = at.parent();
    }
    Ok(None)
}

fn relative_to(directory: &MemberDirectory, ancestor: &MemberDirectory) -> Option<MemberDirectory> {
    let beneath = match ancestor.is_root() {
        true => Some(directory.as_str()),
        false if directory == ancestor => Some(""),
        false => directory
            .as_str()
            .strip_prefix(ancestor.as_str())
            .and_then(|rest| rest.strip_prefix('/')),
    };
    beneath.and_then(|beneath| MemberDirectory::root().joined(beneath))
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
    let raw: toml::Table = toml::from_str(text).map_err(|error| unparsable(error.to_string()))?;
    let (table, underscored) = kebab_cased(raw);
    for edition in stated_editions(&table) {
        if Edition::named(edition).is_none() {
            return Err(LoadRefusal::EditionUnrecognised {
                manifest,
                edition: edition.to_owned(),
            });
        }
    }
    let manifest_read =
        Manifest::from_str(&table.to_string()).map_err(|error| unparsable(error.to_string()))?;
    Ok(Some(Read {
        table,
        manifest: manifest_read,
        underscored,
    }))
}

fn kebab_cased(mut table: toml::Table) -> (toml::Table, Vec<Spelling>) {
    let mut underscored = Vec::new();
    respelled(&mut table, &UNDERSCORED_TABLES, &mut underscored);
    if let Some(targets) = table.get_mut("target").and_then(toml::Value::as_table_mut) {
        for (_, platform) in targets.iter_mut() {
            if let Some(platform) = platform.as_table_mut() {
                respelled(platform, &UNDERSCORED_TABLES, &mut underscored);
            }
        }
    }
    if let Some(library) = table.get_mut("lib").and_then(toml::Value::as_table_mut) {
        respelled(library, &UNDERSCORED_LIBRARY_KEYS, &mut underscored);
    }
    (table, underscored)
}

fn respelled(table: &mut toml::Table, spellings: &[Spelling], underscored: &mut Vec<Spelling>) {
    for spelling @ (underscore, kebab) in spellings {
        if let Some(value) = table.remove(*underscore) {
            underscored.push(*spelling);
            table.entry(*kebab).or_insert(value);
        }
    }
}

fn spelled_for(edition: Edition, read: &Read, manifest: &str) -> Result<(), LoadRefusal> {
    match read.underscored.first() {
        Some((underscore, kebab)) if edition >= Edition::E2024 => {
            Err(LoadRefusal::ManifestUnparsable {
                manifest: manifest.to_owned(),
                reason: format!(
                    "`{underscore}` is unsupported as of the 2024 edition; instead use `{kebab}`"
                ),
            })
        }
        Some(_) | None => Ok(()),
    }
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

fn resolver_of(
    root: &toml::Table,
    root_package: Option<&(&toml::Table, PackageName)>,
) -> Result<Resolver, LoadRefusal> {
    let declared = root
        .get("workspace")
        .and_then(|workspace| workspace.get("resolver"))
        .or_else(|| root_package.and_then(|(package, _)| package.get("resolver")));
    if let Some(declared) = declared {
        return declared.as_str().and_then(Resolver::named).ok_or_else(|| {
            LoadRefusal::ManifestUnparsable {
                manifest: MemberDirectory::root().manifest(),
                reason: format!("the resolver {declared} is not one cargo has"),
            }
        });
    }
    let Some((package, name)) = root_package else {
        return Ok(Resolver::V1);
    };
    let edition = match package.get("edition") {
        None => return Ok(Resolver::V1),
        Some(edition) if opts_into_the_workspace(edition) => root
            .get("workspace")
            .and_then(|workspace| workspace.get("package"))
            .and_then(|package| package.get("edition"))
            .ok_or_else(|| LoadRefusal::InheritsUnheld {
                manifest: MemberDirectory::root().manifest(),
                member: name.clone(),
                key: "workspace.package.edition".to_owned(),
            })?,
        Some(edition) => edition,
    };
    Ok(edition
        .as_str()
        .and_then(Edition::named)
        .map_or(Resolver::V1, Edition::implied_resolver))
}

fn name_of(read: &Read, directory: &MemberDirectory) -> Result<PackageName, LoadRefusal> {
    let unparsable = |reason: String| LoadRefusal::ManifestUnparsable {
        manifest: directory.manifest(),
        reason,
    };
    let package = read
        .manifest
        .package
        .as_ref()
        .ok_or_else(|| unparsable("it declares no [package]".to_owned()))?;
    PackageName::try_from(package.name()).map_err(|refusal| unparsable(refusal.to_string()))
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
    let name = name_of(read, directory)?;
    let workspace = root.table.get("workspace").and_then(toml::Value::as_table);
    let binding = Binding {
        profile: root.table.get("profile").cloned(),
        patch: root.table.get("patch").cloned(),
        replace: root.table.get("replace").cloned(),
        resolver,
        inherited: inherited_by(wanted_by(&read.table), &name, workspace, &manifest)?,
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
    spelled_for(edition, read, &manifest)?;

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

    Ok(Member {
        targets: targets_of(
            files,
            &Package {
                directory,
                name: name.as_str(),
                edition,
                table: &read.table,
                manifest: &read.manifest,
            },
        )?,
        dependencies: dependencies_of(&completed, directory, Reading::Member)?,
        metadata: package.get("metadata").cloned(),
        name,
        directory: directory.clone(),
        edition,
        binding,
    })
}

struct Wanted {
    keys: BTreeSet<(String, String)>,
    lints: bool,
}

impl Wanted {
    fn is_nothing(&self) -> bool {
        self.keys.is_empty() && !self.lints
    }

    fn first(&self) -> String {
        self.keys.first().map_or_else(
            || "workspace.lints".to_owned(),
            |(section, key)| format!("workspace.{section}.{key}"),
        )
    }
}

fn wanted_by(member: &toml::Table) -> Wanted {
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
        for table in DEPENDENCY_TABLES {
            if let Some(dependencies) = sections.get(table).and_then(toml::Value::as_table) {
                wanted.extend(
                    opted_in_keys(dependencies)
                        .map(|key| ("dependencies".to_owned(), key.to_owned())),
                );
            }
        }
    }

    Wanted {
        keys: wanted,
        lints: member.get("lints").is_some_and(opts_into_the_workspace),
    }
}

fn inherited_by(
    wanted: Wanted,
    member: &PackageName,
    workspace: Option<&toml::Table>,
    manifest: &str,
) -> Result<BTreeMap<String, toml::Value>, LoadRefusal> {
    let unheld = |key: String| LoadRefusal::InheritsUnheld {
        manifest: manifest.to_owned(),
        member: member.clone(),
        key,
    };
    let mut inherited = BTreeMap::new();
    for (section, key) in wanted.keys {
        let path = format!("workspace.{section}.{key}");
        let held = workspace
            .and_then(|workspace| workspace.get(&section))
            .and_then(|section| section.get(&key))
            .ok_or_else(|| unheld(path.clone()))?;
        inherited.insert(path, held.clone());
    }
    if wanted.lints {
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
