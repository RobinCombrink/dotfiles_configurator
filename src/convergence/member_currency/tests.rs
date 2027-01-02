use {
    super::*,
    crate::machine::{Exited, FailedExit, workspace_reading::tests::an_empty_crates_fingerprint},
    git_names::Commit,
    git_reading::Presence,
    member_currency::{Staleness, UnreadableStamp, currency_of},
};

fn stop_gate() -> BinaryName {
    BinaryName::try_from("stop-gate").expect("a binary name")
}

fn judging(own_copy: OwnCopy, resolution: Resolution) -> Assessment {
    judged([(stop_gate(), own_copy, resolution)])
}

fn binary_drifts(assessment: Assessment) -> Vec<BinaryDrift> {
    let Assessment::Drifted(DriftReason::OwnCopies { installs, .. }) = assessment else {
        panic!("{assessment:?}");
    };
    installs
}

const NOT_IN_THIS_CLONE: &str = "0123456789abcdef0123456789abcdef01234567";

fn copy_answering(binary: &BinaryName, asked: Result<&str, VersionReportFailure>) -> OwnCopy {
    let tracked = Commit::try_from("2ae2ffffb580fd56b040fe7df2f2e6ad1e44c41c").expect("a commit");
    currency_of(
        Some(Stamp::reported_by(binary, asked)),
        &tracked,
        &an_empty_crates_fingerprint(),
        |commit| {
            Err(WorkspaceReadFailure::NotACommitHere {
                commit: commit.clone(),
                presence: Presence::Absent,
            })
        },
    )
}

#[test]
fn a_workspace_crate_cargo_installed_from_content_the_dotfiles_repository_cannot_account_for_is_a_change()
 {
    let copy = copy_answering(
        &stop_gate(),
        Ok(&format!("stop-gate {NOT_IN_THIS_CLONE}\n")),
    );

    let drifts = binary_drifts(judging(copy, Resolution::Ours));

    let [
        BinaryDrift {
            binary,
            copy:
                CopyDrift::Stale(Staleness::UnreadableCommit {
                    commit,
                    failure: WorkspaceReadFailure::NotACommitHere { .. },
                }),
            shadowed_by: None,
        },
    ] = drifts.as_slice()
    else {
        panic!("{drifts:?}");
    };
    assert_eq!((binary, commit.as_str()), (&stop_gate(), NOT_IN_THIS_CLONE));
}

#[test]
fn a_workspace_crate_whose_binary_does_not_report_the_build_it_was_made_from_is_a_change() {
    let session_mining = BinaryName::try_from("session-mining").expect("a binary name");
    let sweep = BinaryName::try_from("sweep").expect("a binary name");
    let copy = copy_answering(&sweep, Ok("sweep 0.1.0\n"));

    let drifts = binary_drifts(judged([
        (session_mining, OwnCopy::Current, Resolution::Ours),
        (sweep.clone(), copy, Resolution::Ours),
    ]));

    let [
        BinaryDrift {
            binary,
            copy: CopyDrift::Stale(_),
            ..
        },
    ] = drifts.as_slice()
    else {
        panic!("{drifts:?}");
    };
    assert_eq!(*binary, sweep);
}

#[test]
fn a_workspace_crate_whose_binary_refuses_the_version_request_is_a_change() {
    let refused = FailedExit {
        exited: Exited::Code(2),
        standard_error: "error: unexpected argument".to_owned(),
    };
    let copy = copy_answering(
        &stop_gate(),
        Err(VersionReportFailure::Refused(refused.clone())),
    );

    let drifts = binary_drifts(judging(copy, Resolution::Ours));

    let [
        BinaryDrift {
            binary,
            copy:
                CopyDrift::Stale(Staleness::Unreadable(UnreadableStamp::RunFailed(
                    VersionReportFailure::Refused(failed),
                ))),
            shadowed_by: None,
        },
    ] = drifts.as_slice()
    else {
        panic!("{drifts:?}");
    };
    assert_eq!((binary, failed), (&stop_gate(), &refused));
}

#[test]
fn a_member_installing_one_binary_still_names_what_the_search_path_resolves_for_the_others() {
    let named = |name: &str| BinaryName::try_from(name).expect("a binary name");
    let shadowing = PathBuf::from("C:\\tools\\reach.exe");

    let assessment = judged([
        (
            named("sweep"),
            OwnCopy::Drifted(CopyDrift::Stale(Staleness::Unrecorded)),
            Resolution::Ours,
        ),
        (
            named("reach"),
            OwnCopy::Current,
            Resolution::Another(shadowing.clone()),
        ),
        (
            named("session-census"),
            OwnCopy::Current,
            Resolution::Nothing,
        ),
    ]);

    let Assessment::Drifted(DriftReason::OwnCopies { on_search_path, .. }) = assessment else {
        panic!("{assessment:?}");
    };
    assert_eq!(
        on_search_path,
        vec![
            SearchPathFinding::Shadowed {
                binary: named("reach"),
                by: shadowing,
            },
            SearchPathFinding::Unresolved {
                binary: named("session-census"),
            },
        ]
    );
}

#[test]
fn a_current_copy_that_the_search_path_resolves_to_is_converged() {
    let assessment = judging(OwnCopy::Current, Resolution::Ours);

    assert!(
        matches!(assessment, Assessment::Converged),
        "{assessment:?}"
    );
}

#[test]
fn a_workspace_crate_whose_binary_another_file_shadows_on_the_search_path_is_converged_and_reported()
 {
    let assessment = judging(
        OwnCopy::Current,
        Resolution::Another(PathBuf::from("C:\\tools\\stop-gate.exe")),
    );

    let Assessment::Found(finding) = assessment else {
        panic!("{assessment:?}");
    };
    assert_eq!(
        finding,
        Finding::OnSearchPath(vec![SearchPathFinding::Shadowed {
            binary: stop_gate(),
            by: PathBuf::from("C:\\tools\\stop-gate.exe"),
        }])
    );
}

#[test]
fn a_current_copy_nothing_on_the_search_path_resolves_is_a_finding_rather_than_drift() {
    let assessment = judging(OwnCopy::Current, Resolution::Nothing);

    let Assessment::Found(finding) = assessment else {
        panic!("{assessment:?}");
    };
    assert_eq!(
        finding,
        Finding::OnSearchPath(vec![SearchPathFinding::Unresolved {
            binary: stop_gate(),
        }])
    );
}

#[test]
fn a_shadowed_workspace_crate_whose_own_binary_is_behind_the_repository_is_still_a_change() {
    let drifts = binary_drifts(judging(
        OwnCopy::Drifted(CopyDrift::Stale(Staleness::Unrecorded)),
        Resolution::Another(PathBuf::from("C:\\tools\\stop-gate.exe")),
    ));

    let [
        BinaryDrift {
            binary,
            copy: CopyDrift::Stale(Staleness::Unrecorded),
            shadowed_by,
        },
    ] = drifts.as_slice()
    else {
        panic!("{drifts:?}");
    };
    assert_eq!(*binary, stop_gate());
    assert_eq!(
        *shadowed_by,
        Some(PathBuf::from("C:\\tools\\stop-gate.exe"))
    );
}

#[test]
fn an_absent_copy_is_installed_and_named_as_absent() {
    let drifts = binary_drifts(judging(
        OwnCopy::Drifted(CopyDrift::Absent),
        Resolution::Nothing,
    ));

    let [
        BinaryDrift {
            binary,
            copy: CopyDrift::Absent,
            shadowed_by: None,
        },
    ] = drifts.as_slice()
    else {
        panic!("{drifts:?}");
    };
    assert_eq!(*binary, stop_gate());
}

#[test]
fn a_member_names_every_binary_it_installs_for_with_its_verdict() {
    let drifts = binary_drifts(judged([
        (
            BinaryName::try_from("sweep").expect("a binary name"),
            OwnCopy::Drifted(CopyDrift::Stale(Staleness::Unrecorded)),
            Resolution::Ours,
        ),
        (
            BinaryName::try_from("reach").expect("a binary name"),
            OwnCopy::Current,
            Resolution::Ours,
        ),
        (
            BinaryName::try_from("tool-use-statistics").expect("a binary name"),
            OwnCopy::Drifted(CopyDrift::Absent),
            Resolution::Nothing,
        ),
    ]));

    let [
        BinaryDrift {
            binary: stale,
            copy: CopyDrift::Stale(Staleness::Unrecorded),
            shadowed_by: None,
        },
        BinaryDrift {
            binary: absent,
            copy: CopyDrift::Absent,
            shadowed_by: None,
        },
    ] = drifts.as_slice()
    else {
        panic!("{drifts:?}");
    };
    assert_eq!(
        *stale,
        BinaryName::try_from("sweep").expect("a binary name")
    );
    assert_eq!(
        *absent,
        BinaryName::try_from("tool-use-statistics").expect("a binary name")
    );
}
