/// How a run that completed ended, as the exit status its caller reads.
///
/// ```
/// # use dotfiles_configurator::ending::{ApplyEnding, Convergence, Ending, Successor};
/// assert_eq!(ApplyEnding::Reached(Convergence::Converged).status(), 0);
/// assert_eq!(ApplyEnding::HandedOver(Successor { status: 3 }).status(), 3);
/// ```
pub trait Ending {
    fn status(&self) -> i32;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Convergence {
    Converged,
    Unconverged,
}

impl Ending for Convergence {
    // ADR 0004
    fn status(&self) -> i32 {
        match self {
            Convergence::Converged => 0,
            Convergence::Unconverged => 1,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Successor {
    pub status: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApplyEnding {
    Reached(Convergence),
    DidNothing,
    HandedOver(Successor),
}

impl Ending for ApplyEnding {
    // ADR 0013, ADR 0035
    fn status(&self) -> i32 {
        match self {
            ApplyEnding::Reached(convergence) => convergence.status(),
            ApplyEnding::DidNothing => 2,
            ApplyEnding::HandedOver(successor) => successor.status,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResultsWritten;

impl Ending for ResultsWritten {
    // ADR 0042
    fn status(&self) -> i32 {
        0
    }
}

#[cfg(test)]
mod tests;
