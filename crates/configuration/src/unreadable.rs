use {
    super::{
        UndeclaredRepository,
        generation::{BUILD_GENERATION, Generation, NotAGeneration},
        names::ConfigurationName,
    },
    std::fmt::{Display, Formatter, Result},
};

// ADR 0026
#[derive(Debug)]
pub enum Unreadable {
    Malformed(anyhow::Error),
    VersionNotDeclared {
        source: ConfigurationName,
    },
    VersionNotQuoted {
        source: ConfigurationName,
        declared: serde_json::Value,
    },
    VersionNotAGeneration {
        source: ConfigurationName,
        refused: NotAGeneration,
    },
    WrongShape {
        source: ConfigurationName,
        generation: Generation,
        fault: serde_path_to_error::Error<serde_json::Error>,
    },
    RepositoryNotDeclared {
        source: ConfigurationName,
        undeclared: UndeclaredRepository,
    },
    TooNew {
        source: ConfigurationName,
        required: Generation,
        available: Generation,
    },
    TooOld {
        source: ConfigurationName,
        stated: Generation,
        oldest_readable: Generation,
    },
}

impl Unreadable {
    pub fn is_too_new(&self) -> bool {
        match self {
            Self::TooNew { .. } => true,
            Self::Malformed(_)
            | Self::VersionNotDeclared { .. }
            | Self::VersionNotQuoted { .. }
            | Self::VersionNotAGeneration { .. }
            | Self::WrongShape { .. }
            | Self::RepositoryNotDeclared { .. }
            | Self::TooOld { .. } => false,
        }
    }
}

impl Display for Unreadable {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> Result {
        match self {
            Self::Malformed(fault) => write!(formatter, "{fault:#}"),
            Self::VersionNotDeclared { source } => write!(
                formatter,
                "{source} declares no version. A configuration's version is the lowest generation \
                 of dotfiles_configurator that can read it, written as a quoted whole number, and \
                 this build is generation {BUILD_GENERATION}."
            ),
            Self::VersionNotQuoted { source, declared } => write!(
                formatter,
                "{source} declares the version {declared}, which a configuration writes as a \
                 quoted whole number. This build is generation {BUILD_GENERATION}."
            ),
            Self::VersionNotAGeneration { source, refused } => write!(
                formatter,
                "{source}: {refused}. This build reads generation {BUILD_GENERATION}, so rewrite \
                 the configuration as a generation {BUILD_GENERATION} document."
            ),
            Self::WrongShape {
                source,
                generation,
                fault,
            } => write!(
                formatter,
                "{source} is not a valid generation {generation} configuration: {fault}"
            ),
            Self::RepositoryNotDeclared { source, undeclared } => {
                write!(formatter, "{source}: {undeclared}")
            }
            Self::TooNew {
                source,
                required,
                available,
            } => write!(
                formatter,
                "{source} needs generation {required} of dotfiles_configurator, and this build is \
                 generation {available}. A newer build reads it."
            ),
            Self::TooOld {
                source,
                stated,
                oldest_readable,
            } => write!(
                formatter,
                "{source} states generation {stated} of dotfiles_configurator, and this build \
                 reads back as far as generation {oldest_readable}. Run an intervening build once, \
                 or rewrite it as a generation {BUILD_GENERATION} document."
            ),
        }
    }
}

impl std::error::Error for Unreadable {}

impl From<anyhow::Error> for Unreadable {
    fn from(fault: anyhow::Error) -> Self {
        Self::Malformed(fault)
    }
}
