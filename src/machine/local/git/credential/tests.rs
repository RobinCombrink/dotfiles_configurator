use {super::*, secrecy::SecretString};

const NOTES: &str = "https://github.com/Alice/notes";

fn alice() -> Account {
    Account::try_from("alice").expect("an account")
}

fn as_alice() -> ReadAnswer {
    ReadAnswer::As(Reached::signed_in_through_a_fake(alice()))
}

fn alices_token(reached: &Reached<Read>) -> Result<Token<Read>, TokenRefused> {
    Ok(Token::kept_for(
        reached,
        SecretString::from("token-of-alice"),
    ))
}

fn held_by_alice() -> Credential {
    Credential::of(&as_alice(), alices_token).expect("her token is read")
}

fn anonymous() -> Credential {
    Credential::of(&ReadAnswer::Anonymous, |_| {
        panic!("no token is read for an anonymous answer")
    })
    .expect("nothing to read")
}

fn identity_answered(credential: &Credential, url: &str) -> Option<(String, String)> {
    credential.answering()(Action::get_for_url(url))
        .expect("an answer")
        .map(|answered| (answered.identity.username, answered.identity.password))
}

#[test]
fn a_get_is_answered_from_the_answer_it_was_given() {
    assert_eq!(
        identity_answered(&held_by_alice(), NOTES),
        Some(("alice".to_owned(), "token-of-alice".to_owned()))
    );
    assert_eq!(identity_answered(&anonymous(), NOTES), None);
}

#[test]
fn a_store_and_an_erase_are_answered_with_nothing() {
    for credential in [held_by_alice(), anonymous()] {
        for action in [Action::Store(NOTES.into()), Action::Erase(NOTES.into())] {
            assert_eq!(credential.answering()(action).expect("an answer"), None);
        }
    }
}

#[test]
fn a_token_is_handed_to_no_address_but_githubs_over_https() {
    for elsewhere in [
        "http://github.com/Alice/notes",
        "https://github.com.example/Alice/notes",
        "https://github.com:8443/Alice/notes",
        "http://127.0.0.1:4000/Alice/notes",
    ] {
        assert_eq!(
            identity_answered(&held_by_alice(), elsewhere),
            None,
            "{elsewhere}"
        );
    }
}

#[test]
fn a_token_not_handed_over_by_the_deadline_is_the_deadlines_failure_and_a_refusal_is_ghs() {
    let asked = |refusal| {
        Credential::handed_over_in_time(&as_alice(), |_| Err(refusal))
            .expect_err("no token is read")
    };

    let late = asked(TokenUnanswered::OutOfTime { account: alice() });
    let refused = asked(TokenUnanswered::Refused(TokenRefused::NoLogin {
        account: alice(),
        complaint: "no oauth token found".to_owned(),
    }));

    assert!(matches!(late, FetchFailureCause::Deadline), "{late:?}");
    let FetchFailureCause::UnreadToken { account, .. } = refused else {
        panic!("{refused:?}");
    };
    assert_eq!(account, alice());
}

#[test]
fn a_token_that_cannot_be_read_is_refused_naming_the_account() {
    let refused = Credential::of(&as_alice(), |reached| {
        Err(TokenRefused::NoLogin {
            account: reached.account().clone(),
            complaint: "no oauth token found".to_owned(),
        })
    })
    .expect_err("no token is read");

    assert_eq!(refused.account, alice());
    assert!(refused.to_string().contains("alice"), "{refused}");
}
