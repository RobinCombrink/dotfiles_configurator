use {
    configuration::GitHubRepository,
    gix::{
        bstr::ByteSlice,
        credentials::protocol::Context,
        url::{Scheme, Url},
    },
};

const GITHUB: &str = "github.com";
const HTTPS_PORT: u16 = 443;

pub fn names(url: &Url, repository: &GitHubRepository) -> bool {
    is_on_github_over_https(url)
        && url
            .path
            .to_str()
            .is_ok_and(|path| repository.is_at_url_path(path))
}

pub fn is_githubs(asked: &Context) -> bool {
    asked
        .url
        .as_ref()
        .and_then(|url| gix::url::parse(url).ok())
        .is_some_and(|url| is_on_github_over_https(&url))
}

fn is_on_github_over_https(url: &Url) -> bool {
    url.scheme == Scheme::Https
        && url
            .host()
            .is_some_and(|host| host.eq_ignore_ascii_case(GITHUB))
        && url.port.is_none_or(|port| port == HTTPS_PORT)
}

pub fn without_credentials(url: &Url) -> Url {
    let mut bare = url.clone();
    if let Scheme::Http | Scheme::Https = bare.scheme {
        bare.set_user(None);
    }
    bare.set_password(None);
    bare
}

#[cfg(test)]
mod tests;
