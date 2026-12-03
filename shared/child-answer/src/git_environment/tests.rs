use super::*;

fn cleared_by(asking: &Command) -> Vec<String> {
    asking
        .get_envs()
        .filter(|(_, value)| value.is_none())
        .map(|(name, _)| name.to_string_lossy().into_owned())
        .collect()
}

#[test]
fn a_repository_inherited_from_the_environment_never_answers_for_the_one_asked_about() {
    let cleared = cleared_by(&git_command());

    for redirecting in REDIRECTING_VARIABLES {
        assert!(
            cleared.contains(&redirecting.to_owned()),
            "{redirecting} outranks -C, so a git child inheriting it answers for the \
             repository the hook is running in"
        );
    }
}

#[test]
fn configuration_inherited_from_the_environment_never_reaches_a_git_child() {
    let cleared = cleared_by(&git_command());

    for injecting in INJECTING_VARIABLES {
        assert!(
            cleared.contains(&injecting.to_owned()),
            "{injecting} injects configuration the repository on disk does not hold"
        );
    }
}

#[test]
fn a_credential_asked_for_never_answers_for_a_repository_inherited_from_the_environment() {
    let cleared = cleared_by(&credential_command());

    for redirecting in REDIRECTING_VARIABLES {
        assert!(cleared.contains(&redirecting.to_owned()), "{redirecting}");
    }
}

#[test]
fn a_credential_asked_for_still_reaches_a_helper_injected_through_configuration() {
    let cleared = cleared_by(&credential_command());

    for injecting in INJECTING_VARIABLES {
        assert!(!cleared.contains(&injecting.to_owned()), "{injecting}");
    }
}

#[test]
fn a_program_given_as_a_path_is_started_as_that_path() {
    let program = Path::new("tools").join("a-proxy");

    let asking = unredirected(&program);

    assert_eq!(Path::new(asking.get_program()), program);
}

#[test]
fn git_asked_in_a_directory_never_inherits_a_repository_from_the_environment() {
    let cleared = cleared_by(&asking_git_in(Path::new("."), &["status"]));

    for redirecting in REDIRECTING_VARIABLES {
        assert!(cleared.contains(&redirecting.to_owned()), "{redirecting}");
    }
}

#[test]
fn git_asked_in_a_directory_never_inherits_configuration_from_the_environment() {
    let cleared = cleared_by(&asking_git_in(Path::new("."), &["status"]));

    for injecting in INJECTING_VARIABLES {
        assert!(cleared.contains(&injecting.to_owned()), "{injecting}");
    }
}
