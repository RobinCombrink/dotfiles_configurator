use {
    crate::machine::gix_failure::GixFailure,
    estates::{Account, TokenRefused},
    std::{
        error::Error,
        fmt::{self, Display},
        num::NonZeroUsize,
        path::PathBuf,
        sync::Arc,
        thread,
        time::Duration,
    },
};

pub const FETCHES_SHARE: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FetchLimit(NonZeroUsize);

impl FetchLimit {
    const FEWEST: NonZeroUsize = NonZeroUsize::new(2).unwrap();

    /// ```
    /// use dotfiles_configurator::machine::clone_fetching::FetchLimit;
    /// use std::num::NonZeroUsize;
    ///
    /// let sixteen = NonZeroUsize::new(16).expect("some processors");
    /// assert_eq!(FetchLimit::for_processors(sixteen).at_once(), 8);
    /// ```
    pub fn for_processors(logical: NonZeroUsize) -> Self {
        let half = NonZeroUsize::new(logical.get() / 2).unwrap_or(Self::FEWEST);
        Self(half.max(Self::FEWEST))
    }

    pub fn of_this_machine() -> Self {
        Self::for_processors(thread::available_parallelism().unwrap_or(NonZeroUsize::MIN))
    }

    pub fn at_once(self) -> usize {
        self.0.get()
    }
}

#[derive(Debug, Clone)]
pub enum FetchOutcome {
    Fetched,
    Unfetched(FetchFailure),
}

#[derive(Debug, Clone)]
pub struct FetchFailure {
    pub clone: PathBuf,
    pub url: String,
    pub cause: FetchFailureCause,
}

#[derive(Debug, Clone)]
pub enum FetchFailureCause {
    Deadline,
    OtherAddress,
    Moved,
    UnreadToken {
        account: Account,
        refused: Arc<TokenRefused>,
    },
    RefusedCredential {
        account: Option<Account>,
    },
    Gix(GixFailure),
}

impl Display for FetchFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { url, cause, .. } = self;
        match cause {
            FetchFailureCause::Deadline => write!(
                formatter,
                "{url} was not fetched before the time the fetches share ran out"
            ),
            FetchFailureCause::OtherAddress => write!(
                formatter,
                "its branch tracks {url}, which is not the declared repository over HTTPS on \
                 github.com"
            ),
            FetchFailureCause::Moved => write!(
                formatter,
                "{url} redirects elsewhere, so the repository has moved and its declared name \
                 needs correcting"
            ),
            FetchFailureCause::UnreadToken { account, .. } => write!(
                formatter,
                "{url} was not asked, since the sign-in of {account} could not be read"
            ),
            FetchFailureCause::RefusedCredential {
                account: Some(account),
            } => write!(formatter, "{url} refused the sign-in of {account}"),
            FetchFailureCause::RefusedCredential { account: None } => write!(
                formatter,
                "{url} answers only an account signed in, and was asked as none"
            ),
            FetchFailureCause::Gix(_) => write!(formatter, "{url} could not be fetched"),
        }
    }
}

impl Error for FetchFailure {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match &self.cause {
            FetchFailureCause::UnreadToken { refused, .. } => Some(refused.as_ref()),
            FetchFailureCause::Gix(failure) => Some(failure),
            FetchFailureCause::Deadline
            | FetchFailureCause::OtherAddress
            | FetchFailureCause::Moved
            | FetchFailureCause::RefusedCredential { .. } => None,
        }
    }
}
