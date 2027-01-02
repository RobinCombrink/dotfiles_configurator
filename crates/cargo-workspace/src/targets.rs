use std::collections::{BTreeMap, BTreeSet};

use cargo_names::BinaryName;
use cargo_toml::Product;

use crate::MemberDirectory;
use crate::files::{Files, Kind};
use crate::member::{Target, TargetKind, TargetSource};
use crate::refusal::{LoadRefusal, UnsupportedLayout};

const CARGO_BUILD_DIRECTORIES: [&str; 4] = ["deps", "examples", "build", "incremental"];

pub(crate) struct Package<'read> {
    pub directory: &'read MemberDirectory,
    pub name: &'read str,
    pub table: &'read toml::Table,
    pub manifest: &'read cargo_toml::Manifest,
}

struct Family {
    table: &'static str,
    automatic: &'static str,
    directory: &'static str,
    products: fn(&cargo_toml::Manifest) -> &[Product],
}

fn binaries(manifest: &cargo_toml::Manifest) -> &[Product] {
    &manifest.bin
}

fn examples(manifest: &cargo_toml::Manifest) -> &[Product] {
    &manifest.example
}

fn tests(manifest: &cargo_toml::Manifest) -> &[Product] {
    &manifest.test
}

fn benches(manifest: &cargo_toml::Manifest) -> &[Product] {
    &manifest.bench
}

const BINARIES: Family = Family {
    table: "bin",
    automatic: "autobins",
    directory: "src/bin",
    products: binaries,
};

const EXAMPLES: Family = Family {
    table: "example",
    automatic: "autoexamples",
    directory: "examples",
    products: examples,
};

const TESTS: Family = Family {
    table: "test",
    automatic: "autotests",
    directory: "tests",
    products: tests,
};

const BENCHES: Family = Family {
    table: "bench",
    automatic: "autobenches",
    directory: "benches",
    products: benches,
};

struct Inferred {
    name: String,
    relative: String,
}

pub(crate) fn targets_of(
    files: &impl Files,
    package: &Package<'_>,
) -> Result<Vec<Target>, LoadRefusal> {
    let reading = Reading { files, package };
    if let Some(layout) = reading.unsupported_layout() {
        return Err(LoadRefusal::LayoutUnsupported {
            manifest: package.directory.manifest(),
            layout,
        });
    }
    let mut targets = Vec::new();
    targets.extend(reading.library()?);
    for (name, source, harness) in reading.family(&BINARIES, &reading.inferred_binaries()?)? {
        if CARGO_BUILD_DIRECTORIES.contains(&name.as_str()) {
            return Err(reading.unparsable(format!(
                "the binary {name} is named for a directory cargo builds into"
            )));
        }
        let binary = BinaryName::try_from(name.as_str())
            .map_err(|refusal| reading.unparsable(refusal.to_string()))?;
        targets.push(Target {
            name,
            kind: TargetKind::Binary(binary),
            source,
            harness,
        });
    }
    for (family, kind) in [
        (&EXAMPLES, TargetKind::Example),
        (&TESTS, TargetKind::Test),
        (&BENCHES, TargetKind::Bench),
    ] {
        let inferred = reading.rust_files_beneath(family.directory)?;
        for (name, source, harness) in reading.family(family, &inferred)? {
            targets.push(Target {
                name,
                kind: kind.clone(),
                source,
                harness,
            });
        }
    }
    targets.extend(reading.build_script()?);
    if targets
        .iter()
        .all(|target| target.kind == TargetKind::BuildScript)
    {
        return Err(reading.unparsable(
            "no targets specified in the manifest; either src/lib.rs, src/main.rs, a [lib] \
             section, or [[bin]] section must be present"
                .to_owned(),
        ));
    }
    Ok(targets)
}

struct Reading<'reading, F: Files> {
    files: &'reading F,
    package: &'reading Package<'reading>,
}

impl<F: Files> Reading<'_, F> {
    fn unparsable(&self, reason: String) -> LoadRefusal {
        LoadRefusal::ManifestUnparsable {
            manifest: self.package.directory.manifest(),
            reason,
        }
    }

    fn package_key(&self, key: &str) -> Option<&toml::Value> {
        self.package
            .table
            .get("package")
            .and_then(|package| package.get(key))
    }

    fn unsupported_layout(&self) -> Option<UnsupportedLayout> {
        if self.package_key("build") == Some(&toml::Value::Boolean(true)) {
            return Some(UnsupportedLayout::ForcedBuildScript);
        }
        let library = self
            .package
            .table
            .get("lib")
            .and_then(toml::Value::as_table);
        if library.is_some_and(|library| {
            library.get("proc-macro") == Some(&toml::Value::Boolean(true))
                && library.contains_key("crate-type")
        }) {
            return Some(UnsupportedLayout::MacroWithCrateType);
        }
        let declared = [&BINARIES, &EXAMPLES, &TESTS, &BENCHES]
            .into_iter()
            .filter_map(|family| self.package.table.get(family.table))
            .filter_map(toml::Value::as_array)
            .flatten()
            .filter_map(toml::Value::as_table);
        library
            .into_iter()
            .chain(declared)
            .any(|target| target.contains_key("edition"))
            .then_some(UnsupportedLayout::TargetEdition)
    }

    fn source(&self, relative: &str) -> TargetSource {
        TargetSource::declared_in(self.package.directory, relative)
    }

    fn listed(&self, relative: &str) -> Result<BTreeMap<String, Kind>, LoadRefusal> {
        let Some(directory) = self.package.directory.joined(relative) else {
            return Ok(BTreeMap::new());
        };
        let listing =
            self.files
                .entries_in(&directory)
                .map_err(|fault| LoadRefusal::ManifestUnreadable {
                    manifest: self.package.directory.manifest(),
                    fault,
                })?;
        Ok(listing.map(|listing| listing.named).unwrap_or_default())
    }

    fn holds_file(&self, relative: &str) -> Result<bool, LoadRefusal> {
        let (parent, name) = relative.rsplit_once('/').unwrap_or(("", relative));
        Ok(self.listed(parent)?.get(name) == Some(&Kind::File))
    }

    fn rust_files_beneath(&self, relative: &str) -> Result<Vec<Inferred>, LoadRefusal> {
        let mut inferred = Vec::new();
        for (name, kind) in self.listed(relative)? {
            if name.starts_with('.') {
                continue;
            }
            match kind {
                Kind::File => {
                    if let Some(stem) = name.strip_suffix(".rs") {
                        inferred.push(Inferred {
                            name: stem.to_owned(),
                            relative: format!("{relative}/{name}"),
                        });
                    }
                }
                Kind::Directory => {
                    let main = format!("{relative}/{name}/main.rs");
                    if self.holds_file(&main)? {
                        inferred.push(Inferred {
                            name,
                            relative: main,
                        });
                    }
                }
            }
        }
        Ok(inferred)
    }

    fn inferred_binaries(&self) -> Result<Vec<Inferred>, LoadRefusal> {
        let mut inferred = Vec::new();
        if self.holds_file("src/main.rs")? {
            inferred.push(Inferred {
                name: self.package.name.to_owned(),
                relative: "src/main.rs".to_owned(),
            });
        }
        inferred.extend(self.rust_files_beneath(BINARIES.directory)?);
        Ok(inferred)
    }

    fn library(&self) -> Result<Option<Target>, LoadRefusal> {
        let declared = self.package.manifest.lib.as_ref();
        let name = declared
            .and_then(|library| library.name.clone())
            .unwrap_or_else(|| self.package.name.replace('-', "_"));
        let inferred = self.holds_file("src/lib.rs")?;
        let source = match declared {
            Some(library) => match (&library.path, inferred) {
                (Some(path), _) => self.source(path),
                (None, true) => self.source("src/lib.rs"),
                (None, false) => {
                    return Err(self.unparsable(format!(
                        "can't find library `{name}`, rename file to `src/lib.rs` or specify lib.path"
                    )));
                }
            },
            None => {
                let automatic = self.package_key("autolib").and_then(toml::Value::as_bool);
                if automatic == Some(false) || !inferred {
                    return Ok(None);
                }
                self.source("src/lib.rs")
            }
        };
        let crate_types = match declared {
            Some(library) if library.proc_macro => vec!["proc-macro".to_owned()],
            Some(library) if !library.crate_type.is_empty() => library.crate_type.clone(),
            Some(_) | None => vec!["lib".to_owned()],
        };
        Ok(Some(Target {
            name,
            kind: TargetKind::Library { crate_types },
            source,
            harness: declared.is_none_or(|library| library.harness),
        }))
    }

    fn declared(&self, family: &Family) -> Option<&[Product]> {
        self.package
            .table
            .contains_key(family.table)
            .then(|| (family.products)(self.package.manifest))
    }

    fn family(
        &self,
        family: &Family,
        inferred: &[Inferred],
    ) -> Result<Vec<(String, TargetSource, bool)>, LoadRefusal> {
        let automatic = self
            .package_key(family.automatic)
            .and_then(toml::Value::as_bool);
        let mut targets: Vec<(String, TargetSource, bool)> = Vec::new();
        let mut names: BTreeSet<String> = BTreeSet::new();
        let mut paths: BTreeSet<TargetSource> = BTreeSet::new();
        let discovers = match self.declared(family) {
            None => automatic != Some(false),
            Some(products) => {
                for product in products {
                    let name = product.name.clone().ok_or_else(|| {
                        self.unparsable(format!("a {} target names no name", family.table))
                    })?;
                    let source = match &product.path {
                        Some(path) => {
                            let source = self.source(path);
                            paths.insert(source.clone());
                            source
                        }
                        None => self.inferred_path(family, &name, inferred)?,
                    };
                    if !names.insert(name.clone()) {
                        return Err(self.duplicated(family, &name));
                    }
                    targets.push((name, source, product.harness));
                }
                automatic.unwrap_or(true)
            }
        };
        if discovers {
            let declared = names.clone();
            for found in inferred {
                let source = self.source(&found.relative);
                if declared.contains(&found.name) || paths.contains(&source) {
                    continue;
                }
                if !names.insert(found.name.clone()) {
                    return Err(self.duplicated(family, &found.name));
                }
                targets.push((found.name.clone(), source, true));
            }
        }
        Ok(targets)
    }

    fn duplicated(&self, family: &Family, name: &str) -> LoadRefusal {
        self.unparsable(format!(
            "found duplicate {} name {name}, but all {} targets must have a unique name",
            family.table, family.table
        ))
    }

    fn inferred_path(
        &self,
        family: &Family,
        name: &str,
        inferred: &[Inferred],
    ) -> Result<TargetSource, LoadRefusal> {
        let mut matching = inferred.iter().filter(|found| found.name == name);
        match (matching.next(), matching.next()) {
            (Some(found), None) => return Ok(self.source(&found.relative)),
            (Some(first), Some(second)) => {
                return Err(self.unparsable(format!(
                    "cannot infer path for `{name}` {table}, both `{}` and `{}` match it",
                    first.relative,
                    second.relative,
                    table = family.table,
                )));
            }
            (None, _) => {}
        }
        Err(self.unparsable(format!(
            "can't find `{name}` {table} at `{directory}/{name}.rs` or `{directory}/{name}/main.rs`",
            table = family.table,
            directory = family.directory,
        )))
    }

    fn build_script(&self) -> Result<Option<Target>, LoadRefusal> {
        let declared = match self.package_key("build") {
            Some(toml::Value::String(path)) => Some(path.clone()),
            Some(toml::Value::Boolean(false)) => None,
            Some(_) | None => self.holds_file("build.rs")?.then(|| "build.rs".to_owned()),
        };
        Ok(declared.map(|script| Target {
            name: format!("build-script-{}", stem_of(&script)),
            kind: TargetKind::BuildScript,
            source: self.source(&script),
            harness: true,
        }))
    }
}

fn stem_of(path: &str) -> &str {
    let file = path.rsplit(['/', '\\']).next().unwrap_or(path);
    file.rsplit_once('.').map_or(file, |(stem, _)| stem)
}

#[cfg(test)]
pub(crate) mod tests;
