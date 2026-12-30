use std::{
    collections::BTreeMap,
    ffi::OsString,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use secrecy::ExposeSecret;
use seeding::{Seeding, letters};

use super::*;
use crate::{Write, seeders::account};

const GH_HELPERS: [&str; 2] = ["", "!/usr/bin/gh auth git-credential"];

#[derive(Default)]
struct State {
    tokens: BTreeMap<String, String>,
    logins: BTreeMap<String, Option<String>>,
    signing_in: Option<SigningIn>,
    active: Option<String>,
    helpers: BTreeMap<String, Vec<String>>,
    handed: Vec<Option<String>>,
    asked: Vec<Vec<String>>,
    started_with: Vec<Vec<(OsString, OsString)>>,
    within: Option<Duration>,
}

#[derive(Clone)]
enum SigningIn {
    As {
        login: String,
        rewriting_helpers: bool,
    },
    Abandoned,
    OutOfTime,
}

#[derive(Clone, Default)]
struct Keyring(Arc<Mutex<State>>);

impl Keyring {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn holding(self, account: &Account, token: &str, working: bool) -> Self {
        let login = working.then(|| account.as_declared().to_owned());
        {
            let mut state = self.state();
            state
                .tokens
                .insert(account.as_declared().to_ascii_lowercase(), token.to_owned());
            state.logins.insert(token.to_owned(), login);
        }
        self
    }

    fn answering_a_sign_in(self, signing_in: SigningIn) -> Self {
        self.state().signing_in = Some(signing_in);
        self
    }

    fn with_helpers(self, url: &str, helpers: &[&str]) -> Self {
        self.state().helpers.insert(
            helper_key(url),
            helpers.iter().map(|helper| (*helper).to_owned()).collect(),
        );
        self
    }

    fn gh(&self) -> Gh {
        Gh::running_through(PathBuf::from("gh"), self.clone())
    }
}

fn said(code: i32, standard_output: &str, standard_error: &str) -> Said {
    Said {
        code: Some(code),
        standard_output: standard_output.as_bytes().to_vec(),
        standard_error: standard_error.to_owned(),
    }
}

impl Runs for Keyring {
    fn gh(
        &self,
        started: &Started,
        arguments: &[&str],
        token: Option<&SecretString>,
    ) -> Result<Said, String> {
        let mut state = self.state();
        state.started_with.push(started.variables.clone());
        state.asked.push(
            arguments
                .iter()
                .map(|argument| (*argument).to_owned())
                .collect(),
        );
        state
            .handed
            .push(token.map(|token| token.expose_secret().to_owned()));
        match arguments {
            [
                "auth",
                "token",
                "--hostname",
                GITHUB_HOST,
                "--user",
                account,
            ] => Ok(match state.tokens.get(&account.to_ascii_lowercase()) {
                Some(token) => said(0, &format!("{token}\n"), ""),
                None => said(1, "", "no oauth token found for github.com"),
            }),
            [
                "auth",
                "status",
                "--hostname",
                GITHUB_HOST,
                "--json",
                "hosts",
                "--jq",
                ".hosts[][].login",
            ] => Ok(said(
                0,
                &state
                    .tokens
                    .keys()
                    .map(|login| format!("{login}\n"))
                    .collect::<String>(),
                "",
            )),
            ["api", "user", "--hostname", GITHUB_HOST, "--jq", ".login"] => {
                let login = match token {
                    Some(token) => state.logins.get(token.expose_secret()).cloned().flatten(),
                    None => state.active.clone(),
                };
                Ok(match login {
                    Some(login) => said(0, &format!("{login}\n"), ""),
                    None => said(1, "", "gh: Bad credentials (HTTP 401)"),
                })
            }
            _ => Err(format!("gh was asked {arguments:?}")),
        }
    }

    fn gh_attended(
        &self,
        _started: &Started,
        arguments: &[&str],
        within: Duration,
    ) -> Result<Attended, String> {
        let mut state = self.state();
        if arguments != ["auth", "login", "--hostname", GITHUB_HOST, "--web"] {
            return Err(format!("gh was attended for {arguments:?}"));
        }
        state.within = Some(within);
        match state.signing_in.clone() {
            Some(SigningIn::As {
                login,
                rewriting_helpers,
            }) => {
                state.active = Some(login);
                if rewriting_helpers {
                    for url in CREDENTIAL_URLS {
                        state.helpers.insert(
                            helper_key(url),
                            GH_HELPERS
                                .iter()
                                .map(|helper| (*helper).to_owned())
                                .collect(),
                        );
                    }
                }
                Ok(Attended::Finished { succeeded: true })
            }
            Some(SigningIn::Abandoned) => Ok(Attended::Finished { succeeded: false }),
            Some(SigningIn::OutOfTime) => Ok(Attended::OutOfTime),
            None => Err("no sign-in was expected".to_owned()),
        }
    }

    fn git(&self, arguments: &[&str]) -> Result<Said, String> {
        let mut state = self.state();
        match arguments {
            ["config", "--global", "--get-all", key] => Ok(match state.helpers.get(*key) {
                Some(helpers) if !helpers.is_empty() => said(0, &(helpers.join("\n") + "\n"), ""),
                _ => said(GIT_CONFIG_KEY_UNSET, "", ""),
            }),
            ["config", "--global", "--unset-all", key] => {
                state.helpers.remove(*key);
                Ok(said(0, "", ""))
            }
            ["config", "--global", "--add", key, helper] => {
                state
                    .helpers
                    .entry((*key).to_owned())
                    .or_default()
                    .push((*helper).to_owned());
                Ok(said(0, "", ""))
            }
            _ => Err(format!("git was asked {arguments:?}")),
        }
    }
}

fn token(seeding: &mut Seeding) -> String {
    format!("gho_{}", letters(seeding, 20))
}

fn reached_for_a_write(account: &Account) -> Reached<Write> {
    Reached::new(
        account.clone(),
        Reach::OwnersEstate(machine_manifest_document::EstateName::try_from("work").unwrap()),
    )
}

const DEADLINE: Duration = Duration::from_secs(600);

#[test]
fn a_reached_accounts_token_is_the_one_gh_holds_for_that_account() {
    let mut seeding = seeding::seeding!();
    let reaching = account(&mut seeding);
    let held = token(&mut seeding);
    let keyring = Keyring::default().holding(&reaching, &held, true);

    let token = keyring
        .gh()
        .token(&reached_for_a_write(&reaching))
        .expect("a held token");

    assert_eq!(token.secret().expose_secret(), held);
    assert_eq!(
        keyring.state().asked,
        [vec![
            "auth".to_owned(),
            "token".to_owned(),
            "--hostname".to_owned(),
            GITHUB_HOST.to_owned(),
            "--user".to_owned(),
            reaching.as_declared().to_owned(),
        ]]
    );
}

#[test]
fn a_gh_asked_for_a_token_carries_every_variable_its_caller_set() {
    let mut seeding = seeding::seeding!();
    let reaching = account(&mut seeding);
    let held = token(&mut seeding);
    let keyring = Keyring::default().holding(&reaching, &held, true);
    let mark = letters(&mut seeding, 12);

    keyring
        .gh()
        .setting("A_CALLERS_MARK", &mark)
        .token(&reached_for_a_write(&reaching))
        .expect("a held token");

    assert_eq!(
        keyring.state().started_with,
        [vec![(
            OsString::from("A_CALLERS_MARK"),
            OsString::from(mark)
        )]]
    );
}

#[test]
fn a_reached_account_gh_holds_no_token_for_is_refused_naming_the_account() {
    let mut seeding = seeding::seeding!();
    let reaching = account(&mut seeding);

    let refusal = Keyring::default()
        .gh()
        .token(&reached_for_a_write(&reaching))
        .expect_err("no token held");

    let TokenRefused::NoLogin { account, .. } = refusal else {
        panic!("a missing token was refused as {refusal}");
    };
    assert_eq!(account, reaching);
}

#[test]
fn a_token_answer_that_is_not_one_word_is_refused_without_showing_it() {
    let mut seeding = seeding::seeding!();
    let reaching = account(&mut seeding);
    let keyring = Keyring::default().holding(&reaching, "two words", true);

    let refusal = keyring
        .gh()
        .token(&reached_for_a_write(&reaching))
        .expect_err("not one token");

    let TokenRefused::AnsweredOtherwise { .. } = refusal else {
        panic!("a garbled token was refused as {refusal}");
    };
    assert!(!refusal.to_string().contains("two words"));
}

#[test]
fn an_account_whose_held_token_answers_as_it_is_held_as_signed_in() {
    let mut seeding = seeding::seeding!();
    let reaching = account(&mut seeding);
    let held = token(&mut seeding);
    let keyring = Keyring::default().holding(&reaching, &held, true);

    let assessment = keyring.gh().assess(&reaching).expect("an assessment");

    let Assessment::Held(reached) = assessment else {
        panic!("a working sign-in was assessed as {assessment:?}");
    };
    assert_eq!(reached.account(), &reaching);
    assert_eq!(reached.reach(), &Reach::SignedIn);
    assert_eq!(keyring.state().handed.last(), Some(&Some(held)));
}

#[test]
fn an_account_whose_held_token_github_answers_401_is_expired() {
    let mut seeding = seeding::seeding!();
    let reaching = account(&mut seeding);
    let held = token(&mut seeding);
    let keyring = Keyring::default().holding(&reaching, &held, false);

    let assessment = keyring.gh().assess(&reaching).expect("an assessment");

    let Assessment::Expired = assessment else {
        panic!("a rejected token was assessed as {assessment:?}");
    };
}

#[test]
fn an_account_gh_holds_no_token_for_is_absent() {
    let mut seeding = seeding::seeding!();
    let reaching = account(&mut seeding);

    let assessment = Keyring::default()
        .gh()
        .assess(&reaching)
        .expect("an assessment");

    let Assessment::Absent = assessment else {
        panic!("an account with no token was assessed as {assessment:?}");
    };
}

#[test]
fn a_sign_in_as_the_account_asked_for_reaches_it_as_signed_in() {
    let mut seeding = seeding::seeding!();
    let reaching = account(&mut seeding);
    let keyring = Keyring::default().answering_a_sign_in(SigningIn::As {
        login: reaching.as_declared().to_ascii_lowercase(),
        rewriting_helpers: false,
    });

    let reached = keyring
        .gh()
        .sign_in(&reaching, DEADLINE)
        .expect("a sign-in");

    assert_eq!(reached.account(), &reaching);
    assert_eq!(reached.reach(), &Reach::SignedIn);
    assert_eq!(keyring.state().within, Some(DEADLINE));
}

#[test]
fn a_sign_in_as_another_account_is_refused_naming_both() {
    let mut seeding = seeding::seeding!();
    let reaching = account(&mut seeding);
    let other = account(&mut seeding);
    let keyring = Keyring::default().answering_a_sign_in(SigningIn::As {
        login: other.as_declared().to_owned(),
        rewriting_helpers: false,
    });

    let refusal = keyring
        .gh()
        .sign_in(&reaching, DEADLINE)
        .expect_err("another account");

    let SignInRefused::SignedInAsAnother { account, login } = refusal else {
        panic!("a sign-in as another account was refused as {refusal}");
    };
    assert_eq!((account, login), (reaching, other.as_declared().to_owned()));
}

#[test]
fn a_sign_in_that_runs_past_its_deadline_is_refused() {
    let mut seeding = seeding::seeding!();
    let reaching = account(&mut seeding);
    let keyring = Keyring::default().answering_a_sign_in(SigningIn::OutOfTime);

    let refusal = keyring
        .gh()
        .sign_in(&reaching, DEADLINE)
        .expect_err("out of time");

    let SignInRefused::OutOfTime { within, .. } = refusal else {
        panic!("a sign-in out of time was refused as {refusal}");
    };
    assert_eq!(within, DEADLINE);
}

#[test]
fn a_sign_in_gh_ends_unsuccessfully_is_refused() {
    let mut seeding = seeding::seeding!();
    let reaching = account(&mut seeding);
    let keyring = Keyring::default().answering_a_sign_in(SigningIn::Abandoned);

    let refusal = keyring
        .gh()
        .sign_in(&reaching, DEADLINE)
        .expect_err("abandoned");

    let SignInRefused::NotSignedIn { account } = refusal else {
        panic!("an abandoned sign-in was refused as {refusal}");
    };
    assert_eq!(account, reaching);
}

#[test]
fn a_credential_helper_gh_rewrites_while_signing_in_is_put_back() {
    let mut seeding = seeding::seeding!();
    let reaching = account(&mut seeding);
    let keyring = Keyring::default()
        .with_helpers(CREDENTIAL_URLS[0], &["", "estates"])
        .answering_a_sign_in(SigningIn::As {
            login: reaching.as_declared().to_owned(),
            rewriting_helpers: true,
        });

    keyring
        .gh()
        .sign_in(&reaching, DEADLINE)
        .expect("a sign-in");

    let state = keyring.state();
    assert_eq!(
        state.helpers.get(&helper_key(CREDENTIAL_URLS[0])),
        Some(&vec![String::new(), "estates".to_owned()])
    );
    assert_eq!(state.helpers.get(&helper_key(CREDENTIAL_URLS[1])), None);
}

#[test]
fn a_credential_helper_gh_rewrites_is_put_back_even_when_the_sign_in_is_refused() {
    let mut seeding = seeding::seeding!();
    let reaching = account(&mut seeding);
    let other = account(&mut seeding);
    let keyring = Keyring::default()
        .with_helpers(CREDENTIAL_URLS[1], &["estates"])
        .answering_a_sign_in(SigningIn::As {
            login: other.as_declared().to_owned(),
            rewriting_helpers: true,
        });

    let _refused = keyring.gh().sign_in(&reaching, DEADLINE);

    assert_eq!(
        keyring.state().helpers.get(&helper_key(CREDENTIAL_URLS[1])),
        Some(&vec!["estates".to_owned()])
    );
}

#[test]
fn the_logins_gh_holds_are_every_account_its_keyring_holds_a_token_for() {
    let mut seeding = seeding::seeding!();
    let one = account(&mut seeding);
    let other = account(&mut seeding);
    let keyring = Keyring::default()
        .holding(&one, &token(&mut seeding), true)
        .holding(&other, &token(&mut seeding), false);

    let mut held = keyring.gh().held_logins().expect("the held logins");
    held.sort();
    let mut expected = vec![one, other];
    expected.sort();

    assert_eq!(held, expected);
}

#[test]
fn a_sign_in_naming_no_account_reaches_whoever_signed_in_for_reads() {
    let mut seeding = seeding::seeding!();
    let whoever = account(&mut seeding);
    let keyring = Keyring::default().answering_a_sign_in(SigningIn::As {
        login: whoever.as_declared().to_owned(),
        rewriting_helpers: false,
    });

    let reached = keyring.gh().sign_in_anyone(DEADLINE).expect("a sign-in");

    assert_eq!(reached.account(), &whoever);
    assert_eq!(reached.reach(), &Reach::SignedIn);
    assert_eq!(keyring.state().within, Some(DEADLINE));
}

#[test]
fn a_sign_in_naming_no_account_that_runs_past_its_deadline_is_refused() {
    let keyring = Keyring::default().answering_a_sign_in(SigningIn::OutOfTime);

    let refused = keyring.gh().sign_in_anyone(DEADLINE);

    assert!(matches!(refused, Err(AnyoneRefused::OutOfTime { within }) if within == DEADLINE));
}
