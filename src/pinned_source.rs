use std::{
    fmt::{self, Display},
    path::PathBuf,
};

use estates::{Account, Answer, Reached, Read, SignInRefused, Sought, Unsigned};

use {
    crate::{
        configuration_source::{AbsoluteDirectory, ConfigurationSource},
        confirmation::Asking,
        desired_state::SourceLocation,
        machine::{HeadUnread, ReadMachine, SourceHead, WriteMachine},
        prerequisite::{AsAReaderOf, CannotRead, EstateUnread, SignInAnnouncement, SignInCheck},
    },
    configuration::GitHubRepository,
};

// ADR 0054
#[derive(Debug)]
pub struct PinnedSource(Pin);

#[derive(Debug)]
pub(crate) enum Pin {
    Checkout {
        directory: AbsoluteDirectory,
        checkout: AbsoluteDirectory,
    },
    Commit {
        repository: GitHubRepository,
        directory: String,
        head: SourceHead,
    },
}

impl PinnedSource {
    // ADR 0025
    pub fn in_a_checkout(directory: &AbsoluteDirectory) -> Result<Self, SourceUnpinned> {
        directory
            .enclosing_checkout()
            .map(|checkout| {
                Self(Pin::Checkout {
                    directory: directory.clone(),
                    checkout,
                })
            })
            .ok_or_else(|| SourceUnpinned::OutsideACheckout(directory.as_ref().to_path_buf()))
    }

    pub fn named(&self) -> ConfigurationSource {
        match &self.0 {
            Pin::Checkout { directory, .. } => {
                ConfigurationSource::LocalDirectory(directory.clone())
            }
            Pin::Commit {
                repository,
                directory,
                ..
            } => ConfigurationSource::GitHubRepository {
                repository: repository.clone(),
                directory: directory.clone(),
            },
        }
    }

    pub fn location(&self) -> SourceLocation {
        match &self.0 {
            Pin::Checkout { checkout, .. } => SourceLocation::Checkout(checkout.clone()),
            Pin::Commit { repository, .. } => SourceLocation::Repository(repository.clone()),
        }
    }

    pub fn repository(&self) -> Option<&GitHubRepository> {
        match &self.0 {
            Pin::Checkout { .. } => None,
            Pin::Commit { repository, .. } => Some(repository),
        }
    }

    pub(crate) fn pin(&self) -> &Pin {
        &self.0
    }
}

#[derive(Debug, thiserror::Error)]
pub enum SourceUnpinned {
    #[error(
        "{} is inside no checkout, so there is nothing to read a configuration's files out of. \
         Read it from the repository it was written in instead.",
        .0.display()
    )]
    OutsideACheckout(PathBuf),
    #[error(
        "{} needs {} signed in, and this run has no terminal to ask at: run it from one",
        .0.repository,
        .0.reader
    )]
    NoOneToAsk(AwaitedSignIn),
    #[error("{repository} needs {reader} signed in: {refused}")]
    Unsigned {
        repository: GitHubRepository,
        reader: AwaitedReader,
        refused: SignInRefused,
    },
    #[error(transparent)]
    HeldUnread(estates::HeldUnread),
    #[error(transparent)]
    EstatesUnread(EstateUnread),
    #[error("the sign-in of {account} could not be assessed: {cause}")]
    Unassessed { account: Account, cause: String },
    #[error("{account} cannot read {repository}: {cause}")]
    Unreadable {
        repository: GitHubRepository,
        account: Account,
        cause: String,
    },
    #[error(transparent)]
    HeadUnasked(HeadUnasked),
}

#[derive(Debug, thiserror::Error)]
#[error("whether {account} can read {repository} could not be asked: {cause}")]
pub struct HeadUnasked {
    pub repository: GitHubRepository,
    pub account: Account,
    pub cause: String,
}

impl SourceUnpinned {
    fn of_head(repository: &GitHubRepository, account: &Account, unread: HeadUnread) -> Self {
        let (repository, account) = (repository.clone(), account.clone());
        match unread {
            HeadUnread::Unreadable(cause) => Self::Unreadable {
                repository,
                account,
                cause,
            },
            HeadUnread::Unasked(cause) => Self::HeadUnasked(HeadUnasked {
                repository,
                account,
                cause,
            }),
        }
    }
}

#[derive(Debug)]
pub struct SourcesUnpinned(Vec<SourceUnpinned>);

impl SourcesUnpinned {
    fn of(failures: Vec<SourceUnpinned>) -> Option<Self> {
        (!failures.is_empty()).then_some(Self(failures))
    }

    pub fn each(&self) -> &[SourceUnpinned] {
        &self.0
    }
}

impl From<SourceUnpinned> for SourcesUnpinned {
    fn from(failure: SourceUnpinned) -> Self {
        Self(vec![failure])
    }
}

impl Display for SourcesUnpinned {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut failures = self.0.iter();
        if let Some(first) = failures.next() {
            write!(formatter, "{first}")?;
        }
        failures.try_for_each(|failure| write!(formatter, "\n{failure}"))
    }
}

impl std::error::Error for SourcesUnpinned {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AwaitedSignIn {
    pub repository: GitHubRepository,
    pub directory: String,
    pub reader: AwaitedReader,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AwaitedReader {
    EstatesAccount(Account),
    AnyoneWhoCanRead,
}

impl Display for AwaitedReader {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EstatesAccount(account) => write!(formatter, "{account}"),
            Self::AnyoneWhoCanRead => formatter.write_str("an account that can read it"),
        }
    }
}

impl Display for AwaitedSignIn {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.reader {
            AwaitedReader::EstatesAccount(account) => write!(formatter, "sign in {account}"),
            AwaitedReader::AnyoneWhoCanRead => write!(
                formatter,
                "sign in an account that can read {}",
                self.repository
            ),
        }
    }
}

#[derive(Debug)]
enum Assessed {
    Readable(PinnedSource),
    Needs(AwaitedSignIn),
}

struct AnyoneReading<'machine, Machine> {
    machine: &'machine Machine,
    repository: &'machine GitHubRepository,
}

impl<Machine: ReadMachine> Sought for AnyoneReading<'_, Machine> {
    type Satisfaction = SourceHead;
    type Obstacle = HeadUnasked;
    type Wanted = AsAReaderOf;
    type Misfit = CannotRead;

    fn wanted(&self) -> AsAReaderOf {
        self.repository.clone().into()
    }

    async fn answered_by(
        &self,
        reached: Reached<Read>,
    ) -> Result<Answer<SourceHead, CannotRead>, HeadUnasked> {
        match self.machine.source_head(self.repository, &reached).await {
            Ok(head) => Ok(Answer::Satisfied(head)),
            Err(HeadUnread::Unreadable(cause)) => Ok(Answer::AskAgain(CannotRead {
                account: reached.account().clone(),
                repository: self.repository.clone(),
                cause,
            })),
            Err(HeadUnread::Unasked(cause)) => Err(HeadUnasked {
                repository: self.repository.clone(),
                account: reached.account().clone(),
                cause,
            }),
        }
    }
}

struct SourcePhase<'run, Machine> {
    machine: &'run Machine,
    sign_ins: &'run mut SignInCheck,
}

impl<Machine: ReadMachine> SourcePhase<'_, Machine> {
    async fn assessed_each(
        &mut self,
        sources: &[ConfigurationSource],
    ) -> (Vec<Assessed>, Vec<SourceUnpinned>) {
        let mut assessed = Vec::new();
        let mut failures = Vec::new();
        for source in sources {
            match self.assessed(source).await {
                Ok(answer) => assessed.push(answer),
                Err(failure) => failures.push(failure),
            }
        }
        (assessed, failures)
    }

    async fn assessed(&mut self, source: &ConfigurationSource) -> Result<Assessed, SourceUnpinned> {
        match source {
            ConfigurationSource::LocalDirectory(directory) => {
                PinnedSource::in_a_checkout(directory).map(Assessed::Readable)
            }
            ConfigurationSource::GitHubRepository {
                repository,
                directory,
            } => self.assessed_on_github(repository, directory).await,
        }
    }

    async fn assessed_on_github(
        &mut self,
        repository: &GitHubRepository,
        directory: &str,
    ) -> Result<Assessed, SourceUnpinned> {
        let estates_account = self
            .sign_ins
            .account_reaching(&repository.owner)
            .map_err(SourceUnpinned::EstatesUnread)?;
        let (head, reader) = match estates_account {
            Some(account) => (
                self.head_as(&account, repository).await?,
                AwaitedReader::EstatesAccount(account),
            ),
            None => (
                self.head_as_anyone_held(repository).await?,
                AwaitedReader::AnyoneWhoCanRead,
            ),
        };
        let (repository, directory) = (repository.clone(), directory.to_owned());
        Ok(match head {
            Some(head) => Assessed::Readable(PinnedSource(Pin::Commit {
                repository,
                directory,
                head,
            })),
            None => Assessed::Needs(AwaitedSignIn {
                repository,
                directory,
                reader,
            }),
        })
    }

    async fn head_as(
        &mut self,
        account: &Account,
        repository: &GitHubRepository,
    ) -> Result<Option<SourceHead>, SourceUnpinned> {
        let held = self
            .sign_ins
            .reached(account, self.machine)
            .map_err(|cause| SourceUnpinned::Unassessed {
                account: account.clone(),
                cause,
            })?;
        match held {
            Some(reached) => self.head_reached(&reached, repository).await.map(Some),
            None => Ok(None),
        }
    }

    async fn head_reached(
        &self,
        reached: &Reached<Read>,
        repository: &GitHubRepository,
    ) -> Result<SourceHead, SourceUnpinned> {
        self.machine
            .source_head(repository, reached)
            .await
            .map_err(|unread| SourceUnpinned::of_head(repository, reached.account(), unread))
    }

    async fn head_as_anyone_held(
        &mut self,
        repository: &GitHubRepository,
    ) -> Result<Option<SourceHead>, SourceUnpinned> {
        let mut unasked = None;
        for login in self
            .machine
            .held_logins()
            .map_err(SourceUnpinned::HeldUnread)?
        {
            match self.head_as(&login, repository).await {
                Ok(Some(head)) => return Ok(Some(head)),
                Ok(None) | Err(SourceUnpinned::Unreadable { .. }) => {}
                Err(failure) => {
                    unasked.get_or_insert(failure);
                }
            }
        }
        match unasked {
            Some(failure) => Err(failure),
            None => Ok(None),
        }
    }
}

impl<Machine: WriteMachine> SourcePhase<'_, Machine> {
    async fn signed_in(
        &mut self,
        awaited: AwaitedSignIn,
        announce: &mut impl FnMut(SignInAnnouncement),
    ) -> Result<PinnedSource, SourceUnpinned> {
        let head = match &awaited.reader {
            AwaitedReader::EstatesAccount(account) => {
                match self
                    .sign_ins
                    .signing_in(account, self.machine, announce)
                    .await
                {
                    Ok(reached) => self.head_reached(&reached, &awaited.repository).await?,
                    Err(Unsigned::Refused(refused)) => {
                        return Err(SourceUnpinned::Unsigned {
                            repository: awaited.repository,
                            reader: awaited.reader,
                            refused,
                        });
                    }
                }
            }
            AwaitedReader::AnyoneWhoCanRead => {
                let anyone = AnyoneReading {
                    machine: self.machine,
                    repository: &awaited.repository,
                };
                match self
                    .sign_ins
                    .signing_in(&anyone, self.machine, announce)
                    .await
                {
                    Ok(head) => head,
                    Err(Unsigned::Refused(refused)) => {
                        return Err(SourceUnpinned::Unsigned {
                            repository: awaited.repository,
                            reader: awaited.reader,
                            refused,
                        });
                    }
                    Err(Unsigned::Obstructed(unasked)) => {
                        return Err(SourceUnpinned::HeadUnasked(unasked));
                    }
                }
            }
        };
        Ok(PinnedSource(Pin::Commit {
            repository: awaited.repository,
            directory: awaited.directory,
            head,
        }))
    }
}

pub async fn pinned_applying(
    sources: &[ConfigurationSource],
    machine: &impl WriteMachine,
    sign_ins: &mut SignInCheck,
    asking: Asking,
    announce: &mut impl FnMut(SignInAnnouncement),
) -> Result<Vec<PinnedSource>, SourcesUnpinned> {
    let mut phase = SourcePhase { machine, sign_ins };
    let (assessed, mut failures) = phase.assessed_each(sources).await;
    if asking == Asking::Impossible {
        failures.extend(assessed.iter().filter_map(|answer| match answer {
            Assessed::Readable(_) => None,
            Assessed::Needs(awaited) => Some(SourceUnpinned::NoOneToAsk(awaited.clone())),
        }));
    }
    if let Some(unpinned) = SourcesUnpinned::of(failures) {
        return Err(unpinned);
    }

    let mut pinned = Vec::new();
    let mut someone_signed_in = false;
    for answer in assessed {
        let answer = match answer {
            Assessed::Needs(awaited) if someone_signed_in => {
                phase
                    .assessed_on_github(&awaited.repository, &awaited.directory)
                    .await?
            }
            unchanged => unchanged,
        };
        match answer {
            Assessed::Readable(source) => pinned.push(source),
            Assessed::Needs(awaited) => {
                pinned.push(phase.signed_in(awaited, announce).await?);
                someone_signed_in = true;
            }
        }
    }
    Ok(pinned)
}

#[derive(Debug)]
pub enum PlannedSources {
    Pinned(Vec<PinnedSource>),
    SignInFirst(Vec<AwaitedSignIn>),
}

pub async fn pinned_planning(
    sources: &[ConfigurationSource],
    machine: &impl ReadMachine,
    sign_ins: &mut SignInCheck,
) -> Result<PlannedSources, SourcesUnpinned> {
    let mut phase = SourcePhase { machine, sign_ins };
    let (assessed, failures) = phase.assessed_each(sources).await;
    if let Some(unpinned) = SourcesUnpinned::of(failures) {
        return Err(unpinned);
    }

    let mut pinned = Vec::new();
    let mut awaited = Vec::new();
    for answer in assessed {
        match answer {
            Assessed::Readable(source) => pinned.push(source),
            Assessed::Needs(sign_in) => awaited.push(sign_in),
        }
    }
    Ok(match awaited.is_empty() {
        true => PlannedSources::Pinned(pinned),
        false => PlannedSources::SignInFirst(awaited),
    })
}
