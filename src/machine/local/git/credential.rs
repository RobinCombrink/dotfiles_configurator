use {
    super::address::is_githubs,
    crate::machine::clone_fetching::FetchFailureCause,
    estates::{Account, Reached, Read, ReadAnswer, Token, TokenRefused, TokenUnanswered},
    gix::{
        credentials::{helper::Action, protocol::Context, protocol::Outcome},
        sec::identity,
    },
    secrecy::ExposeSecret,
    std::sync::Arc,
};

#[derive(Debug, Clone)]
pub struct Credential(Option<Arc<Held>>);

#[derive(Debug)]
struct Held {
    account: Account,
    token: Token<Read>,
}

#[derive(Debug, thiserror::Error)]
#[error("the sign-in of {account} could not be read")]
pub struct UnreadToken {
    pub account: Account,
    #[source]
    pub refused: TokenRefused,
}

impl Credential {
    pub fn of(
        answer: &ReadAnswer,
        token_of: impl FnOnce(&Reached<Read>) -> Result<Token<Read>, TokenRefused>,
    ) -> Result<Self, UnreadToken> {
        Self::holding(answer, token_of, |account, refused| UnreadToken {
            account,
            refused,
        })
    }

    pub fn handed_over_in_time(
        answer: &ReadAnswer,
        token_of: impl FnOnce(&Reached<Read>) -> Result<Token<Read>, TokenUnanswered>,
    ) -> Result<Self, FetchFailureCause> {
        Self::holding(answer, token_of, |account, unanswered| match unanswered {
            TokenUnanswered::OutOfTime { .. } => FetchFailureCause::Deadline,
            TokenUnanswered::Refused(refused) => UnreadToken { account, refused }.into(),
        })
    }

    fn holding<Refusal, Unread>(
        answer: &ReadAnswer,
        token_of: impl FnOnce(&Reached<Read>) -> Result<Token<Read>, Refusal>,
        unread: impl FnOnce(Account, Refusal) -> Unread,
    ) -> Result<Self, Unread> {
        let reached = match answer {
            ReadAnswer::As(reached) => reached,
            ReadAnswer::Anonymous => return Ok(Self(None)),
        };
        let account = reached.account().clone();
        match token_of(reached) {
            Ok(token) => Ok(Self(Some(Arc::new(Held { account, token })))),
            Err(refusal) => Err(unread(account, refusal)),
        }
    }

    pub fn account(&self) -> Option<&Account> {
        self.0.as_ref().map(|held| &held.account)
    }

    pub fn answering(&self) -> impl FnMut(Action) -> gix::Result<Option<Outcome>> + 'static {
        let held = self.0.clone();
        move |action| {
            Ok(match action {
                Action::Get(asked) if is_githubs(&asked) => {
                    held.as_ref().map(|held| held.answer_to(asked))
                }
                Action::Get(_) | Action::Store(_) | Action::Erase(_) => None,
            })
        }
    }
}

impl Held {
    fn answer_to(&self, asked: Context) -> Outcome {
        Outcome {
            identity: identity::Account {
                username: self.account.as_declared().to_owned(),
                password: self.token.secret().expose_secret().to_owned(),
                oauth_refresh_token: None,
            },
            next: asked.into(),
        }
    }
}

#[cfg(test)]
mod tests;
