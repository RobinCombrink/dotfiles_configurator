use {
    super::*,
    crate::machine::workspace_reading::{Fingerprint, MemberReading, ObjectHash, WorkspaceReading},
    git_names::Commit,
    std::collections::BTreeSet,
};

const DIRECTORY_CARRYING_THE_NAME: &str = "path+file:///C:/cache/source/crates/stop-gate#0.1.0";
const DIRECTORY_CARRYING_ANOTHER: &str = "path+file:///C:/cache/source/crates/gate#stop-gate@0.1.0";

fn artifact(package_id: &str, kind: &str, target: &str, executable: Option<&str>) -> String {
    serde_json::json!({
        "reason": "compiler-artifact",
        "package_id": package_id,
        "target": { "kind": [kind], "name": target },
        "executable": executable,
        "fresh": true,
    })
    .to_string()
}

fn workspace_of(members: &[(&str, &[&str])]) -> WorkspaceReading {
    WorkspaceReading {
        revision: Commit::try_from("2ae2ffffb580fd56b040fe7df2f2e6ad1e44c41c")
            .expect("a full commit"),
        members: members
            .iter()
            .map(|(name, binaries)| {
                (
                    PackageName::try_from(*name).expect("a package name"),
                    MemberReading {
                        directory: std::path::Path::new("tools").join(name),
                        desired: Fingerprint {
                            crate_subtree: ObjectHash::from("aaa"),
                            workspace_bindings: BTreeMap::new(),
                            lock_closure: ObjectHash::from("ccc"),
                            dependency_subtrees: BTreeMap::new(),
                        },
                        binaries: binaries
                            .iter()
                            .map(|binary| BinaryName::try_from(*binary).unwrap())
                            .collect::<BTreeSet<_>>(),
                    },
                )
            })
            .collect(),
    }
}

fn members_built(
    cargo_output: &str,
    workspace: &WorkspaceReading,
    changed: &[&str],
) -> Vec<BuiltMember> {
    let build = WorkspaceBuild::of(
        PathBuf::from("C:/clones/tools"),
        workspace,
        changed
            .iter()
            .map(|name| PackageName::try_from(*name).expect("a package name")),
    )
    .expect("a member to build");

    BuiltBinaries::read(cargo_output)
        .expect("messages cargo prints")
        .members_of(&build)
}

fn stop_gate_built_into(executable: &str) -> Vec<BuiltMember> {
    vec![BuiltMember {
        crate_name: PackageName::try_from("stop-gate").expect("a package name"),
        binaries: vec![PathBuf::from(executable)],
    }]
}

#[test]
fn a_member_is_built_where_cargo_names_its_executable_however_its_directory_is_called() {
    let workspace = workspace_of(&[("stop-gate", &["stop-gate"])]);

    for package_id in [DIRECTORY_CARRYING_THE_NAME, DIRECTORY_CARRYING_ANOTHER] {
        let said = artifact(package_id, "bin", "stop-gate", Some("release/stop-gate"));

        assert_eq!(
            members_built(&said, &workspace, &["stop-gate"]),
            stop_gate_built_into("release/stop-gate"),
            "{package_id}"
        );
    }
}

#[test]
fn a_member_cargo_names_no_executable_of_was_not_built() {
    let workspace = workspace_of(&[("live-set", &["live-set"]), ("stop-gate", &["stop-gate"])]);
    let said = [
        artifact(
            "path+file:///C:/cache/source/crates/live-set#0.1.0",
            "custom-build",
            "build-script-build",
            None,
        ),
        artifact(
            DIRECTORY_CARRYING_THE_NAME,
            "bin",
            "stop-gate",
            Some("release/stop-gate"),
        ),
        r#"{"reason":"build-finished","success":false}"#.to_owned(),
    ]
    .join("\n");

    assert_eq!(
        members_built(&said, &workspace, &["live-set", "stop-gate"]),
        stop_gate_built_into("release/stop-gate")
    );
}

#[test]
fn a_member_with_one_of_its_binaries_unbuilt_was_not_built() {
    let workspace = workspace_of(&[("stop-gate", &["stop-gate", "sweep"])]);
    let said = artifact(
        DIRECTORY_CARRYING_THE_NAME,
        "bin",
        "stop-gate",
        Some("release/stop-gate"),
    );

    assert_eq!(members_built(&said, &workspace, &["stop-gate"]), Vec::new());
}

#[test]
fn an_executable_of_another_package_is_not_taken_for_a_members_of_the_same_name() {
    let workspace = workspace_of(&[("stop-gate", &["stop-gate"])]);
    let said = artifact(
        "path+file:///C:/cache/source/crates/live-set#0.1.0",
        "bin",
        "stop-gate",
        Some("release/stop-gate"),
    );

    assert_eq!(members_built(&said, &workspace, &["stop-gate"]), Vec::new());
}

#[test]
fn a_member_nothing_asked_for_is_left_out_of_what_was_built() {
    let workspace = workspace_of(&[("live-set", &["live-set"]), ("stop-gate", &["stop-gate"])]);
    let said = artifact(
        DIRECTORY_CARRYING_THE_NAME,
        "bin",
        "stop-gate",
        Some("release/stop-gate"),
    );

    assert_eq!(members_built(&said, &workspace, &["live-set"]), Vec::new());
}

#[test]
fn a_line_a_build_script_prints_among_cargos_messages_is_passed_over() {
    let workspace = workspace_of(&[("stop-gate", &["stop-gate"])]);
    let said = format!(
        "compiling something of my own\n{}",
        artifact(
            DIRECTORY_CARRYING_THE_NAME,
            "bin",
            "stop-gate",
            Some("release/stop-gate"),
        )
    );

    assert_eq!(
        members_built(&said, &workspace, &["stop-gate"]),
        stop_gate_built_into("release/stop-gate")
    );
}

#[test]
fn an_artifact_that_does_not_decode_is_refused_rather_than_read_as_nothing_built() {
    let misshapen = r#"{"reason":"compiler-artifact","package_id":7}"#;

    let refusal = BuiltBinaries::read(misshapen).unwrap_err();

    assert!(
        matches!(&refusal, BuildReadFailure::Undecodable { message, .. } if message == misshapen),
        "{refusal:?}"
    );
}

#[test]
fn an_executable_of_a_package_cargo_does_not_name_is_refused() {
    let said = artifact("stop-gate 0.1.0", "bin", "stop-gate", Some("release/gate"));

    let refusal = BuiltBinaries::read(&said).unwrap_err();

    assert!(
        matches!(
            &refusal,
            BuildReadFailure::PackageUnnamed { package_id } if package_id == "stop-gate 0.1.0"
        ),
        "{refusal:?}"
    );
}
