use {
    crate::{
        configuration::{BinaryName, CrateName},
        machine::WorkspaceBuild,
    },
    serde::Deserialize,
    std::{collections::BTreeMap, path::PathBuf},
};

#[cfg(test)]
mod tests;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuiltMember {
    pub crate_name: CrateName,
    pub binaries: Vec<PathBuf>,
}

#[derive(Debug)]
pub struct WorkspaceBuilt {
    pub members: Vec<BuiltMember>,
    pub unfinished: Option<anyhow::Error>,
}

impl WorkspaceBuilt {
    pub fn nothing(unfinished: anyhow::Error) -> Self {
        Self {
            members: Vec::new(),
            unfinished: Some(unfinished),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum BuildReadFailure {
    #[error("cargo said something about its build that does not read as a message: {message}")]
    Undecodable {
        message: String,
        source: serde_json::Error,
    },
    #[error("cargo built an executable of a package it named only as {package_id}")]
    PackageUnnamed { package_id: String },
}

#[derive(Deserialize)]
#[serde(tag = "reason", rename_all = "kebab-case")]
enum BuildMessage {
    CompilerArtifact(Artifact),
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
struct Artifact {
    package_id: String,
    target: ArtifactTarget,
    executable: Option<PathBuf>,
}

#[derive(Deserialize)]
struct ArtifactTarget {
    name: String,
    kind: Vec<String>,
}

const BINARY_TARGET: &str = "bin";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuiltBinaries(BTreeMap<(String, String), PathBuf>);

impl BuiltBinaries {
    // 2026-12-30: with `--message-format=json-render-diagnostics` cargo prints one JSON object a
    // line on its standard output, a `compiler-artifact` for each target it built or found fresh
    // and none for one that failed, and leaves the diagnostics on its standard error. A build
    // script or macro may print there too, so only a line opening on `{` is cargo's. cargo 1.99.1.
    pub fn read(cargo_output: &str) -> Result<Self, BuildReadFailure> {
        let mut executables = BTreeMap::new();
        for line in cargo_output.lines().filter(|line| line.starts_with('{')) {
            let message =
                serde_json::from_str(line).map_err(|source| BuildReadFailure::Undecodable {
                    message: line.to_owned(),
                    source,
                })?;
            let BuildMessage::CompilerArtifact(artifact) = message else {
                continue;
            };
            let Some(executable) = artifact.executable else {
                continue;
            };
            if !artifact
                .target
                .kind
                .iter()
                .any(|kind| kind == BINARY_TARGET)
            {
                continue;
            }

            let Some(package) = package_named_by(&artifact.package_id) else {
                return Err(BuildReadFailure::PackageUnnamed {
                    package_id: artifact.package_id,
                });
            };
            executables.insert((package.to_owned(), artifact.target.name), executable);
        }
        Ok(Self(executables))
    }

    pub fn members_of(&self, build: &WorkspaceBuild<'_>) -> Vec<BuiltMember> {
        build
            .binaries_by_member()
            .filter_map(|(crate_name, binaries)| {
                let binaries = binaries
                    .iter()
                    .map(|binary| self.executable_of(crate_name, binary))
                    .collect::<Option<Vec<PathBuf>>>()?;
                (!binaries.is_empty()).then(|| BuiltMember {
                    crate_name: crate_name.clone(),
                    binaries,
                })
            })
            .collect()
    }

    fn executable_of(&self, crate_name: &CrateName, binary: &BinaryName) -> Option<PathBuf> {
        self.0
            .get(&(crate_name.to_string(), binary.to_string()))
            .cloned()
    }
}

// 2026-12-30: cargo identifies a package as `path+file:///<directory>#<name>@<version>`, and as
// `path+file:///<directory>#<version>` where the directory carries the package's own name. cargo
// 1.99.1.
fn package_named_by(package_id: &str) -> Option<&str> {
    let (source, fragment) = package_id.rsplit_once('#')?;
    match fragment.split_once('@') {
        Some((name, _)) => Some(name),
        None => source.rsplit('/').next(),
    }
}
