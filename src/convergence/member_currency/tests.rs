use {super::*, member_currency::Staleness};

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
fn a_current_copy_shadowed_by_another_file_is_a_finding_rather_than_drift() {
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
fn a_stale_copy_shadowed_by_another_file_is_still_installed() {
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
