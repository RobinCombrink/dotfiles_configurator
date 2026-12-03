use super::*;

fn refused_because(spelled: &str) -> Result<RemoteName, RemoteNameRule> {
    RemoteName::try_from(spelled).map_err(|refused| refused.because)
}

#[test]
fn a_name_breaking_no_rule_is_a_remote_name() {
    assert_eq!(
        RemoteName::try_from("upstream").map(|remote| remote.to_string()),
        Ok("upstream".to_owned())
    );
}

#[test]
fn an_empty_name_is_not_a_remote_name() {
    assert_eq!(refused_because(""), Err(RemoteNameRule::Empty));
}

#[test]
fn a_name_holding_a_slash_is_not_a_remote_name() {
    assert_eq!(refused_because("origin/main"), Err(RemoteNameRule::Slash));
}

#[test]
fn a_name_holding_whitespace_is_not_a_remote_name() {
    assert_eq!(
        refused_because("my origin"),
        Err(RemoteNameRule::Whitespace)
    );
}

#[test]
fn a_name_holding_a_control_character_is_not_a_remote_name() {
    assert_eq!(refused_because("origin\u{7}"), Err(RemoteNameRule::Control));
}

#[test]
fn a_name_git_refuses_beneath_refs_remotes_is_not_a_remote_name() {
    for (spelled, broken) in [
        ("C:", RemoteNameRule::Forbidden(':')),
        ("C:\\repos\\x.git", RemoteNameRule::Forbidden(':')),
        ("repos\\x.git", RemoteNameRule::Forbidden('\\')),
        ("origin?", RemoteNameRule::Forbidden('?')),
        ("origin*", RemoteNameRule::Forbidden('*')),
        ("origin[1]", RemoteNameRule::Forbidden('[')),
        ("origin~1", RemoteNameRule::Forbidden('~')),
        ("origin^", RemoteNameRule::Forbidden('^')),
        ("my origin", RemoteNameRule::Whitespace),
        ("up..stream", RemoteNameRule::TwoDots),
        ("origin@{1}", RemoteNameRule::AtBrace),
        (".origin", RemoteNameRule::LeadingDot),
        ("origin.lock", RemoteNameRule::TrailingLock),
    ] {
        assert_eq!(refused_because(spelled), Err(broken), "{spelled:?}");
    }
}

#[test]
fn a_name_git_admits_beneath_refs_remotes_is_a_remote_name() {
    for spelled in [
        "origin",
        "up.stream",
        "origin.locked",
        "fork-2",
        "a@b",
        "-x",
    ] {
        assert_eq!(
            RemoteName::try_from(spelled).map(|remote| remote.to_string()),
            Ok(spelled.to_owned()),
            "{spelled:?}"
        );
    }
}

#[test]
fn origin_is_the_remote_named_origin() {
    assert_eq!(RemoteName::try_from("origin"), Ok(RemoteName::origin()));
}
