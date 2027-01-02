use std::{
    convert::Infallible,
    fmt::{self, Display},
    future::Future,
    time::Duration,
};

use crate::{Account, Reached, Read, SignInRefused};

#[derive(Debug)]
pub enum Answer<Satisfaction, Misfit> {
    Satisfied(Satisfaction),
    AskAgain(Misfit),
}

pub trait Sought {
    type Satisfaction;
    type Obstacle;
    type Wanted;
    type Misfit;

    fn wanted(&self) -> Self::Wanted;

    fn answered_by(
        &self,
        reached: Reached<Read>,
    ) -> impl Future<Output = Result<Answer<Self::Satisfaction, Self::Misfit>, Self::Obstacle>>;
}

/// ```
/// use estates::{Account, SignInRefused, Sought, Unsigned};
///
/// fn refusal(ended: Unsigned<<Account as Sought>::Obstacle>) -> SignInRefused {
///     let Unsigned::Refused(refused) = ended;
///     refused
/// }
/// ```
#[derive(Debug)]
pub enum Unsigned<Obstacle> {
    Refused(SignInRefused),
    Obstructed(Obstacle),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Announcement<Wanted, Misfit> {
    SignIn { wanted: Wanted, within: Duration },
    AskingAgain { misfit: Misfit, kept: Account },
}

impl<Wanted: Display, Misfit: Display> Display for Announcement<Wanted, Misfit> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SignIn { wanted, within } => write!(
                formatter,
                "Sign in to GitHub {wanted}: gh opens the browser, and gives up after {} minutes",
                within.as_secs() / 60
            ),
            Self::AskingAgain { misfit, kept } => {
                write!(formatter, "{misfit}. gh keeps {kept}.")
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[repr(transparent)]
pub struct AsAccount(Account);

impl From<Account> for AsAccount {
    fn from(account: Account) -> Self {
        Self(account)
    }
}

impl Display for AsAccount {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "as {}", self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnotherAccount {
    pub signed_in: Account,
    pub wanted: Account,
}

impl Display for AnotherAccount {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "That signed in {}, not {}",
            self.signed_in, self.wanted
        )
    }
}

impl Sought for Account {
    type Satisfaction = Reached<Read>;
    type Obstacle = Infallible;
    type Wanted = AsAccount;
    type Misfit = AnotherAccount;

    fn wanted(&self) -> AsAccount {
        self.clone().into()
    }

    async fn answered_by(
        &self,
        reached: Reached<Read>,
    ) -> Result<Answer<Reached<Read>, AnotherAccount>, Infallible> {
        Ok(match reached.account() == self {
            true => Answer::Satisfied(reached),
            false => Answer::AskAgain(AnotherAccount {
                signed_in: reached.account().clone(),
                wanted: self.clone(),
            }),
        })
    }
}

pub async fn sign_in<Kind: Sought>(
    sought: &Kind,
    within: Duration,
    mut attempt: impl FnMut(Duration) -> Result<Reached<Read>, SignInRefused>,
    announce: &mut impl FnMut(Announcement<Kind::Wanted, Kind::Misfit>),
) -> Result<Kind::Satisfaction, Unsigned<Kind::Obstacle>> {
    loop {
        announce(Announcement::SignIn {
            wanted: sought.wanted(),
            within,
        });
        let reached = attempt(within).map_err(Unsigned::Refused)?;
        let kept = reached.account().clone();
        match sought
            .answered_by(reached)
            .await
            .map_err(Unsigned::Obstructed)?
        {
            Answer::Satisfied(satisfaction) => return Ok(satisfaction),
            Answer::AskAgain(misfit) => announce(Announcement::AskingAgain { misfit, kept }),
        }
    }
}
