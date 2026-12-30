use std::{
    fmt::Display,
    io::{IsTerminal, Write},
    marker::PhantomData,
};

/// What a person says about the change set they have been shown. Anything but a plain yes leaves
/// the machine alone, which is what the `[y/N]` in the question promises.
///
/// ```
/// # use dotfiles_configurator::confirmation::Confirmation;
/// assert_eq!(Confirmation::from("y"), Confirmation::Proceed);
/// assert_eq!(Confirmation::from("YES\n"), Confirmation::Proceed);
/// assert_eq!(Confirmation::from(""), Confirmation::Declined);
/// assert_eq!(Confirmation::from("no"), Confirmation::Declined);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confirmation {
    Proceed,
    Declined,
}

impl From<&str> for Confirmation {
    fn from(answer: &str) -> Self {
        match answer.trim().to_ascii_lowercase().as_str() {
            "y" | "yes" => Confirmation::Proceed,
            _ => Confirmation::Declined,
        }
    }
}

pub trait Confirm {
    fn confirmation(&self, question: &str) -> Confirmation;
}

/// A yes to one question, which only putting that question to someone gives.
///
/// ```
/// # use dotfiles_configurator::confirmation::{EnactTheChangeSet, Operator, Question, Yes};
/// let yes: Option<Yes<EnactTheChangeSet>> =
///     EnactTheChangeSet::put_to(&Operator::AnsweredInAdvance);
/// assert!(yes.is_some());
/// ```
#[derive(Debug)]
#[must_use = "what was agreed to happens only where the yes is spent"]
pub struct Yes<Asked>(PhantomData<Asked>);

pub trait Question: Sized {
    const WORDS: &'static str;

    fn put_to(operator: &impl Confirm) -> Option<Yes<Self>> {
        match operator.confirmation(Self::WORDS) {
            Confirmation::Proceed => Some(Yes(PhantomData)),
            Confirmation::Declined => None,
        }
    }
}

// ADR 0013
#[derive(Debug)]
pub struct EnactTheChangeSet;

impl Question for EnactTheChangeSet {
    const WORDS: &'static str = "Enact this change set?";
}

// ADR 0019
#[derive(Debug)]
pub struct ObtainTheNewerBuild;

impl Question for ObtainTheNewerBuild {
    const WORDS: &'static str = "Obtain the newer build and read again?";
}

/// Who answers the questions a run puts before it changes anything: `--yes` in a person's place,
/// or the person themselves at a terminal.
///
/// ```
/// # use dotfiles_configurator::confirmation::{Confirm, Confirmation, Operator};
/// let answered_in_advance = Operator::of_this_run(true).unwrap();
/// assert_eq!(
///     answered_in_advance.confirmation("Enact this change set?"),
///     Confirmation::Proceed
/// );
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operator {
    AnsweredInAdvance,
    AtATerminal,
}

/// A run that could put its question to nobody and was answered by nobody in advance.
///
/// ```
/// # use dotfiles_configurator::confirmation::NoOneToAsk;
/// assert!(NoOneToAsk.to_string().contains("--yes"));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoOneToAsk;

impl Display for NoOneToAsk {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(
            "Refusing to change this machine unseen: there is no terminal to show the change set \
             on and none to read an answer from. Pass --yes to apply without being asked.",
        )
    }
}

const ANSWER_SHAPE: &str = "[y/N]";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asking {
    Possible,
    Impossible,
}

impl Asking {
    // ADR 0013
    pub fn of_this_process() -> Self {
        match std::io::stdin().is_terminal() && std::io::stderr().is_terminal() {
            true => Asking::Possible,
            false => Asking::Impossible,
        }
    }
}

impl Operator {
    pub fn of_this_run(answered_in_advance: bool) -> Result<Self, NoOneToAsk> {
        Self::of(answered_in_advance, Asking::of_this_process())
    }

    fn of(answered_in_advance: bool, asking: Asking) -> Result<Self, NoOneToAsk> {
        match (answered_in_advance, asking) {
            (true, _) => Ok(Operator::AnsweredInAdvance),
            (false, Asking::Possible) => Ok(Operator::AtATerminal),
            (false, Asking::Impossible) => Err(NoOneToAsk),
        }
    }
}

impl Confirm for Operator {
    fn confirmation(&self, question: &str) -> Confirmation {
        match self {
            Operator::AnsweredInAdvance => Confirmation::Proceed,
            Operator::AtATerminal => ask_at_the_terminal(question),
        }
    }
}

fn ask_at_the_terminal(question: &str) -> Confirmation {
    let mut question_goes_to = std::io::stderr();
    let _ = write!(question_goes_to, "{question} {ANSWER_SHAPE} ");
    let _ = question_goes_to.flush();

    let mut answer = String::new();
    match std::io::stdin().read_line(&mut answer) {
        Ok(0) | Err(_) => Confirmation::Declined,
        Ok(_) => Confirmation::from(answer.as_str()),
    }
}

#[cfg(test)]
mod tests;
