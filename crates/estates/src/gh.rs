mod processes;

use std::{
    ffi::{OsStr, OsString},
    marker::PhantomData,
    path::{Path, PathBuf},
    time::Duration,
};

use clock::{Clock, SystemClock};
use secrecy::SecretString;

use crate::{Access, Account, Reach, Reached, Read};

pub(crate) use processes::Processes;

const GITHUB_HOST: &str = "github.com";
const UNAUTHORISED: &str = "(HTTP 401)";
const CREDENTIAL_URLS: [&str; 2] = ["https://github.com", "https://gist.github.com"];
const GIT_CONFIG_KEY_UNSET: i32 = 1;
const HELD_LOGINS: [&str; 8] = [
    "auth",
    "status",
    "--hostname",
    GITHUB_HOST,
    "--json",
    "hosts",
    "--jq",
    ".hosts[][].login",
];

/// A token gh's keyring holds for an account reached for an access. A token reached for a read
/// is never handed to a write:
///
/// ```compile_fail
/// fn writing(_token: &estates::Token<estates::Write>) {}
///
/// fn handing(read: estates::Token<estates::Read>) {
///     writing(&read);
/// }
/// ```
///
/// where one reached for a write is:
///
/// ```
/// fn writing(_token: &estates::Token<estates::Write>) {}
///
/// fn handing(write: estates::Token<estates::Write>) {
///     writing(&write);
/// }
/// ```
///
/// An account signed in through gh is reached for reads alone, so its token never reaches a
/// write:
///
/// ```compile_fail
/// use std::time::Duration;
///
/// fn writing(_token: &estates::Token<estates::Write>) {}
///
/// fn signing_in(gh: &estates::Gh, account: &estates::Account) {
///     let reached = gh.sign_in(account, Duration::from_secs(600)).unwrap();
///     writing(&gh.token(&reached).unwrap());
/// }
/// ```
///
/// where an account an estate reaches for a write does:
///
/// ```
/// use estates::{Directory, Estates, Gh, Subject, Write, WriteAnswer};
///
/// fn writing(_token: &estates::Token<Write>) {}
///
/// fn reaching(gh: &Gh, estates: &Estates, subject: Subject, directory: &Directory) {
///     if let WriteAnswer::As(reached) = estates.credential_for::<Write>(subject, directory) {
///         writing(&gh.token(&reached).unwrap());
///     }
/// }
/// ```
#[derive(Debug)]
pub struct Token<A> {
    secret: SecretString,
    access: PhantomData<A>,
}

impl<A: Access> Token<A> {
    pub fn secret(&self) -> &SecretString {
        &self.secret
    }

    /// A secret kept from an earlier token is handed again only for an access the account was
    /// reached for, so a cache keeping one secret per account still hands a write no read's
    /// token:
    ///
    /// ```compile_fail
    /// use secrecy::SecretString;
    ///
    /// fn writing(_token: &estates::Token<estates::Write>) {}
    ///
    /// fn handing(read: &estates::Reached<estates::Read>, kept: SecretString) {
    ///     writing(&estates::Token::kept_for(read, kept));
    /// }
    /// ```
    ///
    /// where one reached for a write is:
    ///
    /// ```
    /// use secrecy::SecretString;
    ///
    /// fn writing(_token: &estates::Token<estates::Write>) {}
    ///
    /// fn handing(write: &estates::Reached<estates::Write>, kept: SecretString) {
    ///     writing(&estates::Token::kept_for(write, kept));
    /// }
    /// ```
    pub fn kept_for(_reached: &Reached<A>, secret: SecretString) -> Self {
        Self {
            secret,
            access: PhantomData,
        }
    }
}

#[derive(Debug)]
pub enum Assessment {
    Held(Reached<Read>),
    Expired,
    Absent,
}

#[derive(Debug, thiserror::Error)]
pub enum TokenRefused {
    #[error("gh holds no sign-in for {account}: {complaint}")]
    NoLogin { account: Account, complaint: String },
    #[error("gh could not be run for {account}: {cause}")]
    NotRun { account: Account, cause: String },
    #[error("gh answered otherwise for {account}: {detail}")]
    AnsweredOtherwise { account: Account, detail: String },
}

#[derive(Debug, thiserror::Error)]
pub enum SignInRefused {
    #[error("gh could not be run to sign in {account}: {cause}")]
    NotRun { account: Account, cause: String },
    #[error("signing in {account} did not finish within {} seconds", .within.as_secs())]
    OutOfTime { account: Account, within: Duration },
    #[error("gh did not sign in {account}: its sign-in ended unsuccessfully")]
    NotSignedIn { account: Account },
    #[error("the sign-in for {account} signed in {login} instead")]
    SignedInAsAnother { account: Account, login: String },
    #[error("the login gh signed in for {account} could not be read: {detail}")]
    LoginUnread { account: Account, detail: String },
    #[error("git's credential helper for {url} could not be kept across the sign-in: {cause}")]
    HelperUnkept { url: &'static str, cause: String },
}

#[derive(Debug, thiserror::Error)]
pub enum AnyoneRefused {
    #[error("gh could not be run to sign in: {cause}")]
    NotRun { cause: String },
    #[error("the sign-in did not finish within {} seconds", .within.as_secs())]
    OutOfTime { within: Duration },
    #[error("gh's sign-in ended unsuccessfully")]
    NotSignedIn,
    #[error("the login gh signed in could not be read: {detail}")]
    LoginUnread { detail: String },
    #[error("git's credential helper for {url} could not be kept across the sign-in: {cause}")]
    HelperUnkept { url: &'static str, cause: String },
}

#[derive(Debug, thiserror::Error)]
#[error("the accounts gh holds could not be read: {cause}")]
pub struct HeldUnread {
    cause: String,
}

enum Unfinished {
    Helper(SignInRefused),
    NotRun(String),
    OutOfTime,
    NotSignedIn,
    LoginUnread(String),
}

pub(crate) struct Said {
    pub(crate) code: Option<i32>,
    pub(crate) standard_output: Vec<u8>,
    pub(crate) standard_error: String,
}

impl Said {
    fn succeeded(&self) -> bool {
        self.code == Some(0)
    }
}

pub(crate) enum Attended {
    Finished { succeeded: bool },
    OutOfTime,
}

pub(crate) struct Started {
    pub(crate) program: PathBuf,
    pub(crate) variables: Vec<(OsString, OsString)>,
    pub(crate) cleared: Vec<OsString>,
}

pub(crate) trait Runs: Send + Sync {
    fn gh(
        &self,
        started: &Started,
        arguments: &[&str],
        token: Option<&SecretString>,
    ) -> Result<Said, String>;

    fn gh_attended(
        &self,
        started: &Started,
        arguments: &[&str],
        within: Duration,
    ) -> Result<Attended, String>;

    fn git(&self, arguments: &[&str]) -> Result<Said, String>;
}

pub struct Gh {
    started: Started,
    runs: Box<dyn Runs>,
}

impl Gh {
    pub fn at(program: PathBuf) -> Self {
        Self::timed_by(program, SystemClock)
    }

    pub fn timed_by(program: PathBuf, clock: impl Clock) -> Self {
        Self::running_through(program, Processes { clock })
    }

    pub(crate) fn running_through(program: PathBuf, runs: impl Runs + 'static) -> Self {
        Self {
            started: Started {
                program,
                variables: Vec::new(),
                cleared: Vec::new(),
            },
            runs: Box::new(runs),
        }
    }

    pub fn setting(mut self, name: impl Into<OsString>, value: impl Into<OsString>) -> Self {
        self.started.variables.push((name.into(), value.into()));
        self
    }

    pub fn clearing(mut self, name: impl Into<OsString>) -> Self {
        self.started.cleared.push(name.into());
        self
    }

    pub fn cleared(&self) -> impl Iterator<Item = &OsStr> {
        self.started.cleared.iter().map(OsString::as_os_str)
    }

    pub fn program(&self) -> &Path {
        &self.started.program
    }

    pub fn token<A: Access>(&self, reached: &Reached<A>) -> Result<Token<A>, TokenRefused> {
        let account = reached.account();
        let said = self.token_said(account)?;
        if !said.succeeded() {
            return Err(TokenRefused::NoLogin {
                account: account.clone(),
                complaint: said.standard_error.trim().to_owned(),
            });
        }
        token_in(&said.standard_output, account)
    }

    pub fn assess(&self, account: &Account) -> Result<Assessment, TokenRefused> {
        let said = self.token_said(account)?;
        if !said.succeeded() {
            return Ok(Assessment::Absent);
        }
        let token = token_in::<Read>(&said.standard_output, account)?;
        let login = self
            .runs
            .gh(&self.started, &login_arguments(), Some(token.secret()))
            .map_err(|cause| TokenRefused::NotRun {
                account: account.clone(),
                cause,
            })?;
        if !login.succeeded() {
            if login.standard_error.contains(UNAUTHORISED) {
                return Ok(Assessment::Expired);
            }
            return Err(TokenRefused::AnsweredOtherwise {
                account: account.clone(),
                detail: login.standard_error.trim().to_owned(),
            });
        }
        match login_in(&login.standard_output) {
            Some(held) if held == *account => Ok(Assessment::Held(Reached::new(
                account.clone(),
                Reach::SignedIn,
            ))),
            _ => Err(TokenRefused::AnsweredOtherwise {
                account: account.clone(),
                detail: format!(
                    "the token it holds for {account} answers as {}",
                    String::from_utf8_lossy(&login.standard_output).trim()
                ),
            }),
        }
    }

    pub fn sign_in(
        &self,
        account: &Account,
        within: Duration,
    ) -> Result<Reached<Read>, SignInRefused> {
        let login = self
            .attended_login(within)
            .map_err(|unfinished| match unfinished {
                Unfinished::Helper(refused) => refused,
                Unfinished::NotRun(cause) => SignInRefused::NotRun {
                    account: account.clone(),
                    cause,
                },
                Unfinished::OutOfTime => SignInRefused::OutOfTime {
                    account: account.clone(),
                    within,
                },
                Unfinished::NotSignedIn => SignInRefused::NotSignedIn {
                    account: account.clone(),
                },
                Unfinished::LoginUnread(detail) => SignInRefused::LoginUnread {
                    account: account.clone(),
                    detail,
                },
            })?;
        if login != *account {
            return Err(SignInRefused::SignedInAsAnother {
                account: account.clone(),
                login: login.to_string(),
            });
        }
        Ok(Reached::new(account.clone(), Reach::SignedIn))
    }

    pub fn sign_in_anyone(&self, within: Duration) -> Result<Reached<Read>, AnyoneRefused> {
        let login = self
            .attended_login(within)
            .map_err(|unfinished| match unfinished {
                Unfinished::Helper(SignInRefused::HelperUnkept { url, cause }) => {
                    AnyoneRefused::HelperUnkept { url, cause }
                }
                Unfinished::Helper(refused) => AnyoneRefused::NotRun {
                    cause: refused.to_string(),
                },
                Unfinished::NotRun(cause) => AnyoneRefused::NotRun { cause },
                Unfinished::OutOfTime => AnyoneRefused::OutOfTime { within },
                Unfinished::NotSignedIn => AnyoneRefused::NotSignedIn,
                Unfinished::LoginUnread(detail) => AnyoneRefused::LoginUnread { detail },
            })?;
        Ok(Reached::new(login, Reach::SignedIn))
    }

    pub fn held_logins(&self) -> Result<Vec<Account>, HeldUnread> {
        let said = self
            .runs
            .gh(&self.started, &HELD_LOGINS, None)
            .map_err(|cause| HeldUnread { cause })?;
        if !said.succeeded() {
            return Err(HeldUnread {
                cause: said.standard_error.trim().to_owned(),
            });
        }
        String::from_utf8_lossy(&said.standard_output)
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(|line| {
                Account::try_from(line).map_err(|_| HeldUnread {
                    cause: format!("{line:?} is not a GitHub login"),
                })
            })
            .collect()
    }

    fn attended_login(&self, within: Duration) -> Result<Account, Unfinished> {
        let helpers = self.helpers().map_err(Unfinished::Helper)?;
        let attended = self.runs.gh_attended(
            &self.started,
            &["auth", "login", "--hostname", GITHUB_HOST, "--web"],
            within,
        );
        self.restore(&helpers).map_err(Unfinished::Helper)?;
        match attended.map_err(Unfinished::NotRun)? {
            Attended::OutOfTime => return Err(Unfinished::OutOfTime),
            Attended::Finished { succeeded: false } => return Err(Unfinished::NotSignedIn),
            Attended::Finished { succeeded: true } => {}
        }
        let said = self
            .runs
            .gh(&self.started, &login_arguments(), None)
            .map_err(Unfinished::LoginUnread)?;
        if !said.succeeded() {
            return Err(Unfinished::LoginUnread(
                said.standard_error.trim().to_owned(),
            ));
        }
        login_in(&said.standard_output).ok_or_else(|| {
            Unfinished::LoginUnread(format!(
                "{:?} is not a GitHub login",
                String::from_utf8_lossy(&said.standard_output).trim()
            ))
        })
    }

    fn token_said(&self, account: &Account) -> Result<Said, TokenRefused> {
        self.runs
            .gh(
                &self.started,
                &[
                    "auth",
                    "token",
                    "--hostname",
                    GITHUB_HOST,
                    "--user",
                    account.as_declared(),
                ],
                None,
            )
            .map_err(|cause| TokenRefused::NotRun {
                account: account.clone(),
                cause,
            })
    }

    fn helpers(&self) -> Result<Vec<(&'static str, Vec<String>)>, SignInRefused> {
        CREDENTIAL_URLS
            .into_iter()
            .map(|url| {
                let key = helper_key(url);
                let said = self
                    .runs
                    .git(&["config", "--global", "--get-all", &key])
                    .map_err(|cause| SignInRefused::HelperUnkept { url, cause })?;
                if said.code == Some(GIT_CONFIG_KEY_UNSET) {
                    return Ok((url, Vec::new()));
                }
                if !said.succeeded() {
                    return Err(SignInRefused::HelperUnkept {
                        url,
                        cause: said.standard_error.trim().to_owned(),
                    });
                }
                let helpers = String::from_utf8_lossy(&said.standard_output)
                    .lines()
                    .map(str::to_owned)
                    .collect();
                Ok((url, helpers))
            })
            .collect()
    }

    fn restore(&self, before: &[(&'static str, Vec<String>)]) -> Result<(), SignInRefused> {
        let after = self.helpers()?;
        for ((url, kept), (_, now)) in before.iter().zip(&after) {
            if kept == now {
                continue;
            }
            let key = helper_key(url);
            if !now.is_empty() {
                self.git_required(url, &["config", "--global", "--unset-all", &key])?;
            }
            for helper in kept {
                self.git_required(url, &["config", "--global", "--add", &key, helper])?;
            }
        }
        Ok(())
    }

    fn git_required(&self, url: &'static str, arguments: &[&str]) -> Result<(), SignInRefused> {
        let said = self
            .runs
            .git(arguments)
            .map_err(|cause| SignInRefused::HelperUnkept { url, cause })?;
        if said.succeeded() {
            return Ok(());
        }
        Err(SignInRefused::HelperUnkept {
            url,
            cause: said.standard_error.trim().to_owned(),
        })
    }
}

fn helper_key(url: &str) -> String {
    format!("credential.{url}.helper")
}

fn login_arguments() -> [&'static str; 6] {
    ["api", "user", "--hostname", GITHUB_HOST, "--jq", ".login"]
}

fn single_word_in(said: &[u8]) -> Option<&str> {
    let word = std::str::from_utf8(said).ok()?.trim();
    if word.is_empty() || word.contains(char::is_whitespace) {
        return None;
    }
    Some(word)
}

fn token_in<A: Access>(said: &[u8], account: &Account) -> Result<Token<A>, TokenRefused> {
    single_word_in(said)
        .map(|token| Token {
            secret: SecretString::from(token.to_owned()),
            access: PhantomData,
        })
        .ok_or_else(|| TokenRefused::AnsweredOtherwise {
            account: account.clone(),
            detail: "its answer is not one token".to_owned(),
        })
}

fn login_in(said: &[u8]) -> Option<Account> {
    single_word_in(said).and_then(|login| Account::try_from(login).ok())
}

#[cfg(test)]
mod tests;
