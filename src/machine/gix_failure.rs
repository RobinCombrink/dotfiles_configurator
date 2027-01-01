use std::{
    fmt::{self, Display},
    sync::Arc,
};

#[derive(Debug, Clone)]
pub struct GixFailure {
    error: Arc<gix::Error>,
    told: usize,
    cause: Option<Box<GixFailure>>,
}

impl From<gix::Error> for GixFailure {
    fn from(error: gix::Error) -> Self {
        let error = Arc::new(error);
        let mut causes: Vec<(usize, String)> = words_of(&error).enumerate().collect();
        causes.dedup_by(|(_, later), (_, earlier)| later == earlier);

        let cause = causes
            .into_iter()
            .skip(1)
            .rev()
            .fold(None, |cause, (told, _)| {
                Some(Box::new(Self {
                    error: Arc::clone(&error),
                    told,
                    cause,
                }))
            });
        Self {
            error,
            told: 0,
            cause,
        }
    }
}

fn words_of(error: &gix::Error) -> impl Iterator<Item = String> {
    error
        .iter_errors()
        .filter(|cause| !cause.is::<gix::Error>())
        .map(ToString::to_string)
}

impl Display for GixFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match words_of(&self.error).nth(self.told) {
            Some(words) => formatter.write_str(&words),
            None => write!(formatter, "{}", self.error),
        }
    }
}

impl std::error::Error for GixFailure {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.cause.as_ref().map(|cause| cause.as_ref() as _)
    }
}
