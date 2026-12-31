use super::*;

fn linking(name: &str) -> ElevatedWork {
    ElevatedWork::Link {
        link_path: PathBuf::from(name),
        target_path: PathBuf::from("dotfiles").join(name),
    }
}

fn installing_steam() -> ElevatedWork {
    ElevatedWork::Installer {
        installer_path: PathBuf::from("SteamSetup.exe"),
        digest: ContentDigest::of(&b"Steam's installer"[..]).unwrap(),
    }
}

fn asked_by<const ASKED: usize>(entries: [(&str, ElevatedWork); ASKED]) -> ElevatedBatch<&str> {
    ElevatedBatch {
        entries: entries
            .into_iter()
            .map(|(carried, work)| Batched { work, carried })
            .collect(),
    }
}

fn settled<const SETTLED: usize>(
    entries: [(ElevatedWork, ElevatedOutcome); SETTLED],
) -> ElevatedBatch<ElevatedOutcome> {
    ElevatedBatch {
        entries: entries
            .into_iter()
            .map(|(work, carried)| Batched { work, carried })
            .collect(),
    }
}

fn failed(reason: &str) -> ElevatedOutcome {
    ElevatedOutcome::Failed {
        reason: reason.to_owned(),
    }
}

#[test]
fn each_asker_is_answered_with_the_outcome_of_its_own_work() {
    let asked = asked_by([("npm", linking(".npmrc")), ("git", linking(".gitconfig"))]);

    let answered = asked
        .answered_by(settled([
            (linking(".gitconfig"), failed("os error 5")),
            (linking(".npmrc"), ElevatedOutcome::Converged),
        ]))
        .unwrap();

    assert_eq!(
        answered,
        [
            Answered {
                asker: "npm",
                outcome: ElevatedOutcome::Converged
            },
            Answered {
                asker: "git",
                outcome: failed("os error 5")
            },
        ]
    );
}

#[test]
fn results_lacking_an_answer_to_work_that_was_asked_for_are_refused() {
    let asked = asked_by([("git", linking(".gitconfig")), ("npm", linking(".npmrc"))]);

    let answered = asked.answered_by(settled([(
        linking(".gitconfig"),
        ElevatedOutcome::Converged,
    )]));

    assert!(answered.is_err(), "{answered:?}");
}

#[test]
fn a_link_is_refused_for_want_of_a_privilege_by_os_error_1314_alone() {
    let refused = [5, 740, 1314]
        .map(OsError)
        .into_iter()
        .filter_map(|met| PrivilegeRefusal::of(linking(".gitconfig"), met))
        .map(|refusal| refusal.os_error())
        .collect::<Vec<_>>();

    assert_eq!(refused, [OsError(1314)]);
}

#[test]
fn an_installer_is_refused_for_want_of_elevation_by_os_error_740_alone() {
    let refused = [5, 740, 1314]
        .map(OsError)
        .into_iter()
        .filter_map(|met| PrivilegeRefusal::of(installing_steam(), met))
        .map(|refusal| refusal.os_error())
        .collect::<Vec<_>>();

    assert_eq!(refused, [OsError(740)]);
}

#[cfg(target_family = "windows")]
#[test]
fn the_machine_path_is_refused_for_want_of_elevation_by_os_error_5_alone() {
    let fronting = ElevatedWork::MachineSearchPathFront {
        directory: PathBuf::from("cargo-binaries"),
    };

    let refused = [5, 740, 1314]
        .map(OsError)
        .into_iter()
        .filter_map(|met| PrivilegeRefusal::of(fronting.clone(), met))
        .map(|refusal| refusal.os_error())
        .collect::<Vec<_>>();

    assert_eq!(refused, [OsError(5)]);
}
