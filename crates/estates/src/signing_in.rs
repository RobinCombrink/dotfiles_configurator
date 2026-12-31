use std::{convert::Infallible, future::Future, time::Duration};

use crate::{Account, Reached, Read, SignInRefused};

#[derive(Debug)]
pub enum Answer<Satisfaction> {
    Satisfied(Satisfaction),
    AskAgain { because: String },
}

pub trait Sought {
    type Satisfaction;
    type Obstacle;

    fn as_whom(&self) -> String;

    fn answered_by(
        &self,
        reached: Reached<Read>,
    ) -> impl Future<Output = Result<Answer<Self::Satisfaction>, Self::Obstacle>>;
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

impl Sought for Account {
    type Satisfaction = Reached<Read>;
    type Obstacle = Infallible;

    fn as_whom(&self) -> String {
        format!("as {self}")
    }

    async fn answered_by(
        &self,
        reached: Reached<Read>,
    ) -> Result<Answer<Reached<Read>>, Infallible> {
        Ok(match reached.account() == self {
            true => Answer::Satisfied(reached),
            false => Answer::AskAgain {
                because: format!("That signed in {}, not {self}", reached.account()),
            },
        })
    }
}

pub async fn sign_in<Kind: Sought>(
    sought: &Kind,
    within: Duration,
    mut attempt: impl FnMut(Duration) -> Result<Reached<Read>, SignInRefused>,
    announce: &mut impl FnMut(&str),
) -> Result<Kind::Satisfaction, Unsigned<Kind::Obstacle>> {
    loop {
        announce(&format!(
            "Sign in to GitHub {}: gh opens the browser, and gives up after {} minutes",
            sought.as_whom(),
            within.as_secs() / 60
        ));
        let reached = attempt(within).map_err(Unsigned::Refused)?;
        let login = reached.account().clone();
        match sought
            .answered_by(reached)
            .await
            .map_err(Unsigned::Obstructed)?
        {
            Answer::Satisfied(satisfaction) => return Ok(satisfaction),
            Answer::AskAgain { because } => announce(&format!("{because}. gh keeps {login}.")),
        }
    }
}
