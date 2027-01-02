use {
    crate::{
        configuration_source::{ConfigurationSource, DEFAULT_SOURCE, NotASource},
        machine::{FileReadFailure, ReadMachine},
    },
    configuration::{Labels, RecordedSource},
    machine_manifest_document::{EitherGeneration, MachineManifest},
    std::{
        fmt::{Display, Formatter},
        path::PathBuf,
    },
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedRun {
    pub labels: Labels,
    pub sources: Vec<ConfigurationSource>,
}

// ADR 0039, ADR 0043
pub trait ReplaysTheRecordedRun {
    const REPLAYING: ReplayingRun;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplayingRun {
    Plan,
    Apply,
}

impl Display for ReplayingRun {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            ReplayingRun::Plan => "A plan naming no machine plans",
            ReplayingRun::Apply => "An apply naming no machine applies",
        })
    }
}

#[derive(Debug, Clone)]
pub enum UnrecordedRun {
    NoManifest {
        run: ReplayingRun,
        manifest: PathBuf,
    },
    ManifestUnreadable(FileReadFailure),
    NoRecordedRun {
        manifest: PathBuf,
        cause: String,
    },
    SourceUnreadable {
        manifest: PathBuf,
        cause: NotASource,
    },
}

const NAMING_THE_MACHINE: &str = "name the machine with --machine and --host together, or \
                                  apply once so that the run is recorded";

impl Display for UnrecordedRun {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            UnrecordedRun::NoManifest { run, manifest } => write!(
                formatter,
                "{run} what the last apply recorded, and this machine holds no manifest at {}; \
                 {NAMING_THE_MACHINE}",
                manifest.display()
            ),
            UnrecordedRun::ManifestUnreadable(failure) => write!(
                formatter,
                "The manifest at {} could not be read: {}; {NAMING_THE_MACHINE}",
                failure.path.display(),
                failure.error
            ),
            UnrecordedRun::NoRecordedRun { manifest, cause } => write!(
                formatter,
                "The manifest at {} records no run: {cause}; {NAMING_THE_MACHINE}",
                manifest.display()
            ),
            UnrecordedRun::SourceUnreadable { manifest, cause } => write!(
                formatter,
                "The manifest at {} records a source that cannot be read: {cause}; \
                 {NAMING_THE_MACHINE}",
                manifest.display()
            ),
        }
    }
}

impl std::error::Error for UnrecordedRun {}

impl PlannedRun {
    pub fn resolved<Run: ReplaysTheRecordedRun>(
        named_labels: Option<Labels>,
        named_sources: Vec<ConfigurationSource>,
        machine: &impl ReadMachine,
    ) -> Result<Self, UnrecordedRun> {
        if let Some(named) = named_labels {
            let sources = match named_sources.is_empty() {
                true => vec![default_source()],
                false => named_sources,
            };
            return Ok(Self {
                labels: named,
                sources,
            });
        }

        let recorded = Self::recorded_on::<Run>(machine)?;
        match named_sources.is_empty() {
            true => Ok(recorded),
            false => Ok(Self {
                labels: recorded.labels,
                sources: named_sources,
            }),
        }
    }

    fn recorded_on<Run: ReplaysTheRecordedRun>(
        machine: &impl ReadMachine,
    ) -> Result<Self, UnrecordedRun> {
        let manifest = MachineManifest::path_within(machine.home_directory());
        let document = match machine.text_file_at(&manifest) {
            Ok(Some(document)) => document,
            Ok(None) => {
                return Err(UnrecordedRun::NoManifest {
                    run: Run::REPLAYING,
                    manifest,
                });
            }
            Err(failure) => return Err(UnrecordedRun::ManifestUnreadable(failure)),
        };
        let recorded = serde_json::from_str::<EitherGeneration>(&document)
            .map(MachineManifest::from)
            .map_err(|error| UnrecordedRun::NoRecordedRun {
                manifest: manifest.clone(),
                cause: error.to_string(),
            })?;
        let sources = recorded
            .configuration_sources
            .iter()
            .map(ConfigurationSource::of_recorded)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|cause| UnrecordedRun::SourceUnreadable {
                manifest: manifest.clone(),
                cause,
            })?;
        Ok(Self {
            labels: recorded.labels,
            sources,
        })
    }
}

fn default_source() -> ConfigurationSource {
    ConfigurationSource::of_recorded(&RecordedSource::from(DEFAULT_SOURCE.to_owned()))
        .expect("the default source is a GitHub source that parses")
}
