use {
    super::{
        generation::{BUILD_GENERATION, Generation},
        names::ConfigurationName,
    },
    std::fmt::{Display, Formatter, Result},
};

// ADR 0026
#[derive(Debug)]
pub enum Unreadable {
    Malformed(anyhow::Error),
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
            Self::Malformed(_) | Self::TooOld { .. } => false,
        }
    }
}

impl Display for Unreadable {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> Result {
        match self {
            Self::Malformed(fault) => write!(formatter, "{fault:#}"),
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

#[cfg(test)]
#[path = "unreadable/tests.rs"]
mod tests;
