use std::{fmt, marker::PhantomData};

use github_owner::Owner;
use machine_manifest_document::EstateName;

use crate::Account;

mod sealed {
    use super::{Reached, Subject};

    pub trait Answering: Sized {
        type Answer;

        fn answered(reached: Option<Reached<Self>>, subject: Subject) -> Self::Answer;
    }
}

/// Whether an access to GitHub reads or writes. Only [`Read`] and [`Write`] are accesses, each
/// choosing what it can be answered with: a read may go anonymously, a write may be refused.
///
/// A write is never answered anonymously:
///
/// ```compile_fail
/// let _ = estates::WriteAnswer::Anonymous;
/// ```
///
/// where a read is:
///
/// ```
/// let _ = estates::ReadAnswer::Anonymous;
/// ```
pub trait Access: sealed::Answering {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Read {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Write {}

impl Access for Read {}

impl Access for Write {}

impl sealed::Answering for Read {
    type Answer = ReadAnswer;

    fn answered(reached: Option<Reached<Self>>, _subject: Subject) -> ReadAnswer {
        match reached {
            Some(reached) => ReadAnswer::As(reached),
            None => ReadAnswer::Anonymous,
        }
    }
}

impl sealed::Answering for Write {
    type Answer = WriteAnswer;

    fn answered(reached: Option<Reached<Self>>, subject: Subject) -> WriteAnswer {
        match reached {
            Some(reached) => WriteAnswer::As(reached),
            None => WriteAnswer::Refused(subject),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadAnswer {
    As(Reached<Read>),
    Anonymous,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WriteAnswer {
    As(Reached<Write>),
    Refused(Subject),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Subject {
    Owner(Owner),
    Unowned,
}

impl From<Option<Owner>> for Subject {
    fn from(named: Option<Owner>) -> Self {
        match named {
            Some(owner) => Self::Owner(owner),
            None => Self::Unowned,
        }
    }
}

impl fmt::Display for Subject {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Owner(owner) => write!(formatter, "the owner {owner}"),
            Self::Unowned => formatter.write_str("nothing naming an owner"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reach {
    OwnersEstate(EstateName),
    DirectorysEstate(EstateName),
    SignedIn,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reached<A> {
    account: Account,
    reach: Reach,
    access: PhantomData<A>,
}

impl<A: Access> Reached<A> {
    pub(crate) fn new(account: Account, reach: Reach) -> Self {
        Self {
            account,
            reach,
            access: PhantomData,
        }
    }

    pub fn account(&self) -> &Account {
        &self.account
    }

    pub fn reach(&self) -> &Reach {
        &self.reach
    }
}

#[cfg(feature = "fake")]
impl Reached<Read> {
    pub fn signed_in_through_a_fake(account: Account) -> Self {
        Self::new(account, Reach::SignedIn)
    }
}

pub(crate) fn answered<A: Access>(reached: Option<Reached<A>>, subject: Subject) -> A::Answer {
    <A as sealed::Answering>::answered(reached, subject)
}

#[cfg(test)]
mod tests;
