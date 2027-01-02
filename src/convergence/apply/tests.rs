use {
    super::*,
    crate::{
        convergence::{Impediment, UnreadableReason},
        desired_state::Resolved,
        prerequisite::{SignIn, SignInStanding, SignInUnmet},
    },
    configuration::{Application, EstateName},
    proptest::{array::uniform8, prelude::*},
    std::iter::repeat_with,
};

fn nothing_left_standing() -> LeftStanding {
    LeftStanding {
        blocked: Vec::new(),
        uncloned: Vec::new(),
        unfetched: Vec::new(),
        unverified: Vec::new(),
        unremoved: Vec::new(),
        undecided: Vec::new(),
    }
}

#[test]
fn a_run_handed_to_a_newer_build_closes_without_a_word_on_what_it_left_standing() {
    assert_eq!(WorkDone::default().closing().left_standing, None);
}

#[test]
fn a_run_that_finished_closes_on_what_it_left_standing_even_where_that_is_nothing() {
    let outcome = ApplyOutcome {
        work: WorkDone::default(),
        left: nothing_left_standing(),
    };

    assert_eq!(
        outcome.closing().left_standing,
        Some(StillStanding::default())
    );
}

fn a_resource() -> ChangeSetResource {
    ChangeSetResource::Declared(Resolved::of_the_run(Resource::Application(
        Application::ReleasedBinary(currency::own_currency()),
    )))
}

fn an_estate() -> EstateName {
    EstateName::try_from("personal").expect("an estate name")
}

fn an_account() -> Account {
    Account::try_from("alice").expect("an account login")
}

fn a_failure() -> Failure {
    Failure {
        resource: a_resource(),
        reason: FailureReason::Error(anyhow!("it was refused")),
    }
}

fn a_held_resource() -> Held {
    Held {
        resource: a_resource(),
        reason: HeldReason::ElevationDeclined,
    }
}

fn an_unmet_sign_in() -> UnsignedIn {
    UnsignedIn {
        sign_in: SignIn {
            estate: an_estate(),
            account: an_account(),
            standing: SignInStanding::Absent,
        },
        unmet: SignInUnmet::NoOneToAsk,
    }
}

fn an_unassessed_sign_in() -> UnassessedSignIn {
    UnassessedSignIn {
        estate: an_estate(),
        account: an_account(),
        cause: "gh did not answer".to_owned(),
    }
}

fn a_withdrawal() -> Withdrawal {
    Withdrawal::Unlink {
        link_path: ".gitconfig".into(),
        target: "dotfiles/.gitconfig".into(),
        repository: "dotfiles".into(),
    }
}

fn a_blocked_resource() -> Blocked {
    Blocked {
        resource: a_resource(),
        impediment: Impediment::ActualStateUnreadable(UnreadableReason::WingetListsNoIdColumn),
    }
}

proptest! {
    #[test]
    fn a_finished_run_closes_on_how_much_converged_failed_was_held_removed_and_blocked(
        [converged, failed, held, removed, unsigned, unassessed, unremoved, blocked]
            in uniform8(0..4_usize),
        estate_is_unread: bool,
    ) {
        let outcome = ApplyOutcome {
            work: WorkDone {
                converged: repeat_with(a_resource).take(converged).collect(),
                failed: repeat_with(a_failure).take(failed).collect(),
                held: repeat_with(a_held_resource).take(held).collect(),
                removed: repeat_with(a_withdrawal).take(removed).collect(),
                unsigned: repeat_with(an_unmet_sign_in).take(unsigned).collect(),
                unassessed: repeat_with(an_unassessed_sign_in).take(unassessed).collect(),
                estate_unread: estate_is_unread.then(|| EstateUnread {
                    estate: "personal".to_owned(),
                    cause: "it is not JSON".to_owned(),
                }),
                ..WorkDone::default()
            },
            left: LeftStanding {
                blocked: repeat_with(a_blocked_resource).take(blocked).collect(),
                unremoved: repeat_with(a_withdrawal).take(unremoved).collect(),
                ..nothing_left_standing()
            },
        };

        let closing = outcome.closing();

        prop_assert_eq!(
            (closing.converged, closing.failed, closing.held, closing.removed),
            (
                converged,
                failed + unsigned + unassessed + unremoved + usize::from(estate_is_unread),
                held,
                removed,
            )
        );
        prop_assert_eq!(
            closing.left_standing.map(|standing| standing.blocked.len()),
            Some(blocked)
        );
    }
}
