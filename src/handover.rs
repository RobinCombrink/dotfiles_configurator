use crate::confirmation::{EnactTheChangeSet, ObtainTheNewerBuild, Yes};

/// What a run hands to the newer build that carries it on, made only from the yes that let that
/// build be installed.
///
/// ```
/// # use dotfiles_configurator::{
/// #     confirmation::{EnactTheChangeSet, ObtainTheNewerBuild, Operator, Question},
/// #     handover::Handover,
/// # };
/// let operator = Operator::AnsweredInAdvance;
/// let enacting = EnactTheChangeSet::put_to(&operator).unwrap();
/// assert!(Handover::from(enacting).confirms_the_change_set());
/// let obtaining = ObtainTheNewerBuild::put_to(&operator).unwrap();
/// assert!(!Handover::from(obtaining).confirms_the_change_set());
/// ```
// ADR 0035
#[derive(Debug, PartialEq, Eq)]
pub struct Handover {
    confirms_the_change_set: bool,
}

impl Handover {
    pub fn confirms_the_change_set(&self) -> bool {
        self.confirms_the_change_set
    }
}

impl From<Yes<EnactTheChangeSet>> for Handover {
    fn from(_: Yes<EnactTheChangeSet>) -> Self {
        Handover {
            confirms_the_change_set: true,
        }
    }
}

impl From<Yes<ObtainTheNewerBuild>> for Handover {
    fn from(_: Yes<ObtainTheNewerBuild>) -> Self {
        Handover {
            confirms_the_change_set: false,
        }
    }
}
