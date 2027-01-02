use {
    super::*,
    crate::{
        convergence::Lane,
        machine::{CommandFailed, superseded_name},
        reporting::{Entry, Reported, RunKind, Screen},
        test_support::Transcript,
    },
    chrono::DateTime,
    clock::FakeClock,
    configuration::{
        ApplicationName, ApplicationSource, CargoPackage, CargoSource, Package, PresenceCheck,
        Resource, Shell, Version,
    },
    proptest::prelude::*,
    tokio::io::AsyncReadExt,
};

// 2027-01-02: what GitHub answered a request without an account about `cli/cli`, with every
// person and the release's notes replaced.
const LATEST_RELEASE: &str = include_str!("tests/recordings/latest_release.json");

#[tokio::test]
async fn the_latest_release_is_the_version_its_tag_names_with_every_assets_name_and_address() {
    let recorded: serde_json::Value = serde_json::from_str(LATEST_RELEASE).unwrap();
    let recorded_assets: Vec<(&str, &str)> = recorded["assets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|asset| {
            (
                asset["name"].as_str().unwrap(),
                asset["browser_download_url"].as_str().unwrap(),
            )
        })
        .collect();
    let github = crate::test_support::github_answering("200 OK", LATEST_RELEASE.to_owned()).await;

    let release = latest_release_through(&github.client, &crate::prerequisite::gh_repository())
        .await
        .unwrap()
        .unwrap();

    assert_eq!(release.version, Version::try_from("2.108.0").unwrap());
    assert_eq!(
        release
            .assets
            .iter()
            .map(|asset| (asset.name.as_str(), asset.download_url.as_str()))
            .collect::<Vec<_>>(),
        recorded_assets
    );
    assert_eq!(recorded_assets.len(), 22);
    assert_eq!(
        github.request_line.await.unwrap(),
        "GET /repos/cli/cli/releases/latest HTTP/1.1"
    );
}

// 2027-01-02: `https://index.crates.io/se/mv/semver`.
const SEMVER: &str = include_str!("tests/recordings/semver.jsonl");

#[tokio::test]
async fn the_newest_release_of_a_crate_is_read_out_of_its_file_of_the_index() {
    let index = crate::test_support::server_answering("200 OK", SEMVER.to_owned()).await;
    let semver = PackageName::try_from("semver").unwrap();

    let newest = newest_published_through(&Client::default(), &index.address, &semver)
        .await
        .unwrap();

    assert_eq!(newest, CrateVersion::try_from("1.0.28").unwrap());
    assert_eq!(
        index.request_line.await.unwrap(),
        "GET /se/mv/semver HTTP/1.1"
    );
}

fn a_binary_at(directory: &Path, name: &str, contents: &str) -> PathBuf {
    let path = directory.join(name);
    fs::write(&path, contents).unwrap();
    path
}

#[test]
fn a_program_checked_for_by_its_whole_file_name_is_looked_for_as_named() {
    let extensions = extensions_beside_none(Some(OsString::from(".EXE;.BAT")), Platform::Windows);

    assert_eq!(extensions, ["", ".EXE", ".BAT"]);
}

#[cfg(target_family = "windows")]
pub(super) fn link_to_a_directory(link: &Path, target: &Path) {
    let junction = std::process::Command::new("cmd")
        .arg("/C")
        .arg("mklink")
        .arg("/J")
        .arg(link)
        .arg(target)
        .output()
        .unwrap();
    assert!(junction.status.success(), "{junction:?}");
}

#[cfg(target_family = "unix")]
pub(super) fn link_to_a_directory(link: &Path, target: &Path) {
    std::os::unix::fs::symlink(target, link).unwrap();
}

fn a_directory_holding(directory: &Path, name: &str, contents: &str) -> PathBuf {
    let path = directory.join(name);
    fs::create_dir(&path).unwrap();
    a_binary_at(&path, "settings", contents);
    path
}

#[test]
fn a_link_to_a_directory_is_removed_to_make_way_for_its_replacement() {
    let directory = tempfile::tempdir().unwrap();
    let target = a_directory_holding(directory.path(), "target", "the settings");
    let link = directory.path().join("link");
    link_to_a_directory(&link, &target);

    replace_existing_link(&link).unwrap();

    assert!(link.symlink_metadata().is_err() && target.is_dir());
}

#[test]
fn a_link_whose_replacement_is_refused_still_leads_where_it_did() {
    let directory = tempfile::tempdir().unwrap();
    let old = a_directory_holding(directory.path(), "old", "the old settings");
    let link = directory.path().join("link");
    link_to_a_directory(&link, &old);

    let swapped = link_swapped_in(&link, |_| Err(anyhow!("a privilege is not held")));

    assert_eq!(
        (
            swapped.unwrap_err().to_string(),
            fs::read_to_string(link.join("settings")).unwrap(),
        ),
        (
            "a privilege is not held".to_owned(),
            "the old settings".to_owned(),
        )
    );
}

#[test]
fn a_replaced_link_leads_to_the_new_target_and_leaves_nothing_beside_it() {
    let directory = tempfile::tempdir().unwrap();
    let old = a_directory_holding(directory.path(), "old", "the old settings");
    let new = a_directory_holding(directory.path(), "new", "the new settings");
    let link = directory.path().join("link");
    link_to_a_directory(&link, &old);
    link_to_a_directory(&incoming_name(&link), &old);

    link_swapped_in(&link, |incoming| {
        link_to_a_directory(incoming, &new);
        Ok(())
    })
    .unwrap();

    assert_eq!(
        (
            fs::read_to_string(link.join("settings")).unwrap(),
            incoming_name(&link).symlink_metadata().is_ok(),
            fs::read_to_string(old.join("settings")).unwrap(),
        ),
        (
            "the new settings".to_owned(),
            false,
            "the old settings".to_owned(),
        )
    );
}

#[test]
fn a_file_where_a_link_is_declared_is_kept_and_no_link_is_asked_for() {
    let directory = tempfile::tempdir().unwrap();
    let own_file = a_binary_at(directory.path(), ".gitconfig", "written by hand");
    let mut asked_for = false;

    let swapped = link_swapped_in(&own_file, |_| {
        asked_for = true;
        Err(anyhow!("a privilege is not held"))
    });

    assert!(swapped.is_err(), "{swapped:?}");
    assert_eq!(
        (asked_for, fs::read_to_string(&own_file).unwrap()),
        (false, "written by hand".to_owned())
    );
}

#[test]
fn a_file_holding_text_is_read_as_the_text_it_holds() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("machine.json");
    fs::write(&path, "{ \"machine\": {} }").unwrap();

    assert_eq!(
        read_text_file(&path).unwrap(),
        Some("{ \"machine\": {} }".to_owned())
    );
}

#[test]
fn a_path_holding_nothing_is_read_as_nothing_being_there() {
    let directory = tempfile::tempdir().unwrap();

    let held = read_text_file(&directory.path().join("machine.json")).unwrap();

    assert_eq!(held, None);
}

#[test]
fn a_file_that_is_there_but_is_not_text_is_refused_rather_than_read_as_absent() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("machine.json");
    fs::write(&path, [0xF0, 0x28, 0x8C, 0x28]).unwrap();

    let failure = read_text_file(&path).unwrap_err();

    assert_eq!(failure.path, path);
    assert_eq!(failure.error.kind(), std::io::ErrorKind::InvalidData);
}

#[test]
fn what_is_left_behind_keeps_its_extension_so_the_search_path_cannot_invoke_it() {
    let superseded = superseded_name(Path::new("C:\\cargo\\bin\\claude-session.exe"));

    assert_eq!(
        superseded,
        PathBuf::from("C:\\cargo\\bin\\claude-session.exe.superseded")
    );
}

#[test]
fn an_unset_or_empty_cargo_home_is_the_one_under_the_home_directory() {
    let home_directory = Path::new("home");
    let named = |value: &str| cargo_home(Some(value.into()), home_directory);

    assert_eq!(
        cargo_home(None, home_directory),
        home_directory.join(".cargo")
    );
    assert_eq!(named(""), home_directory.join(".cargo"));
    assert_eq!(named("elsewhere"), Path::new("elsewhere"));
}

fn a_machine_in<'report>(directory: &Path, report: &'report RunReport) -> LocalMachine<'report> {
    LocalMachine {
        gh: gh_at(Path::new("gh")),
        reading_clients: ReadingClients::default(),
        home_directory: directory.to_path_buf(),
        tool_directory: directory.to_path_buf(),
        installers: Mutex::default(),
        cargo_home: directory.to_path_buf(),
        http_client: Client::default(),
        report,
        elevated: false,
    }
}

async fn a_server_going_silent_after(answered: &'static str) -> Url {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let _ = stream.read(&mut [0_u8; 4096]).await.unwrap();
        stream.write_all(answered.as_bytes()).await.unwrap();
        std::future::pending::<()>().await;
    });
    Url::parse(&format!("http://{address}/rg.zip")).unwrap()
}

async fn a_server_answering(body: &'static str) -> Url {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let _ = stream.read(&mut [0_u8; 4096]).await.unwrap();
        let length = body.len();
        stream
            .write_all(
                format!("HTTP/1.1 200 OK\r\ncontent-length: {length}\r\n\r\n{body}").as_bytes(),
            )
            .await
            .unwrap();
    });
    Url::parse(&format!("http://{address}/release.zip")).unwrap()
}

#[tokio::test]
async fn a_download_whose_server_goes_silent_fails() {
    for answered in [
        "",
        "HTTP/1.1 200 OK\r\ncontent-length: 100\r\n\r\nhalf an archive",
    ] {
        let directory = tempfile::tempdir().unwrap();
        let report = RunReport::open_in(directory.path(), RunKind::Apply).unwrap();
        let machine = LocalMachine {
            http_client: client_giving_up_after(Duration::from_millis(50)).unwrap(),
            ..a_machine_in(directory.path(), &report)
        };
        let url = a_server_going_silent_after(answered).await;

        let downloaded =
            tokio::time::timeout(Duration::from_secs(30), machine.download(&url, "rg.zip"))
                .await
                .expect("a silent server held the download");

        let failure = downloaded.unwrap_err();
        let gave_up = failure
            .downcast_ref::<reqwest::Error>()
            .is_some_and(reqwest::Error::is_timeout);
        assert!(gave_up, "{failure:#}");
    }
}

#[tokio::test]
async fn two_downloads_of_one_file_name_each_hold_their_own_content() {
    let directory = tempfile::tempdir().unwrap();
    let report = RunReport::open_in(directory.path(), RunKind::Apply).unwrap();
    let machine = a_machine_in(directory.path(), &report);
    let ripgrep = a_server_answering("ripgrep").await;
    let neovim = a_server_answering("neovim").await;

    let (ripgrep, neovim) = tokio::join!(
        machine.download(&ripgrep, "release.zip"),
        machine.download(&neovim, "release.zip")
    );

    let (ripgrep, neovim) = (ripgrep.unwrap(), neovim.unwrap());
    assert_eq!(fs::read_to_string(ripgrep.path()).unwrap(), "ripgrep");
    assert_eq!(fs::read_to_string(neovim.path()).unwrap(), "neovim");
}

#[test]
fn the_archive_of_a_released_binary_is_deleted_with_its_folder_once_it_is_installed() {
    let directory = tempfile::tempdir().unwrap();
    let report = RunReport::open_in(directory.path(), RunKind::Apply).unwrap();
    let machine = a_machine_in(directory.path(), &report);
    let binary = crate::currency::own_currency();
    let file = DownloadedFile::in_a_folder_of_its_own("release.zip").unwrap();
    let folder = file.path().parent().unwrap().to_path_buf();
    archive_holding(&folder, &[(&binary.entry.to_string(), b"the binary")]);

    let placement = machine
        .install_released_binary(Downloaded::fetched(binary, file))
        .unwrap();

    assert_eq!(placement, Placement::Placed);
    assert!(!folder.exists());
}

#[tokio::test]
async fn an_installer_is_kept_until_the_run_ends_and_then_deleted_with_its_folder() {
    let directory = tempfile::tempdir().unwrap();
    let report = RunReport::open_in(directory.path(), RunKind::Apply).unwrap();
    let machine = a_machine_in(directory.path(), &report);
    let file = DownloadedFile::in_a_folder_of_its_own("setup.exe").unwrap();
    let folder = file.path().parent().unwrap().to_path_buf();
    let installer_path = a_binary_at(&folder, "setup.exe", "no program at all");
    let installer = Installer {
        name: ApplicationName::from("Setup"),
        source: ApplicationSource::Uri {
            uri: Url::parse("https://example.invalid/setup.exe").unwrap(),
            installer_file_name: "setup.exe".to_owned(),
        },
        presence_check: PresenceCheck::CommandOnPath {
            command: "setup".to_owned(),
        },
    };

    let installed = machine
        .install_application(Downloaded::fetched(installer, file))
        .await;

    assert!(installed.is_err(), "{installed:?}");
    assert!(installer_path.exists());
    drop(machine);
    assert!(!folder.exists());
}

#[test]
fn a_running_launcher_holding_the_bytes_of_its_replacement_already_holds_the_replacement() {
    let directory = tempfile::tempdir().unwrap();
    let environment_copy = a_binary_at(directory.path(), "environment.exe", "a launcher");
    let running = a_binary_at(directory.path(), "serena.exe", "a launcher");

    assert!(holds_the_same_bytes(&environment_copy, &running).unwrap());
}

#[test]
fn a_running_launcher_differing_from_its_replacement_does_not_hold_it() {
    let directory = tempfile::tempdir().unwrap();
    let environment_copy = a_binary_at(directory.path(), "environment.exe", "launcher 1.7.0");
    let running = a_binary_at(directory.path(), "serena.exe", "launcher 1.5.3");

    assert!(!holds_the_same_bytes(&environment_copy, &running).unwrap());
}

#[test]
fn displacing_a_binary_frees_its_name_and_keeps_the_image_beside_it() {
    let directory = tempfile::tempdir().unwrap();
    let destination = a_binary_at(directory.path(), "claude-session.exe", "the old image");

    let superseded = displace(&destination).unwrap();

    assert!(!destination.exists(), "the name should be free to write");
    assert_eq!(fs::read_to_string(&superseded).unwrap(), "the old image");
}

#[test]
fn displacing_a_binary_reaps_the_image_an_earlier_run_left_under_that_exact_name() {
    let directory = tempfile::tempdir().unwrap();
    let destination = a_binary_at(directory.path(), "claude-session.exe", "the current image");
    a_binary_at(
        directory.path(),
        "claude-session.exe.superseded",
        "an image from an earlier run",
    );

    let superseded = displace(&destination).unwrap();

    assert_eq!(
        fs::read_to_string(&superseded).unwrap(),
        "the current image"
    );
}

fn an_image_that_cannot_be_deleted_at(path: &Path) {
    fs::create_dir(path).unwrap();
}

#[test]
fn displacing_a_binary_whose_earlier_image_cannot_be_deleted_keeps_both_under_names_of_their_own() {
    let directory = tempfile::tempdir().unwrap();
    let destination = a_binary_at(directory.path(), "claude-session.exe", "the current image");
    let earlier = superseded_name(&destination);
    an_image_that_cannot_be_deleted_at(&earlier);

    let superseded = displace(&destination).unwrap();

    assert_eq!(
        superseded,
        directory.path().join("claude-session.exe.2.superseded")
    );
    assert_eq!(
        fs::read_to_string(&superseded).unwrap(),
        "the current image"
    );
    assert!(earlier.exists());
}

#[test]
fn a_binary_that_cannot_be_moved_aside_is_named_with_the_reason_the_system_gave() {
    let directory = tempfile::tempdir().unwrap();
    let missing = directory.path().join("claude-session.exe");
    let system_said = fs::rename(&missing, directory.path().join("elsewhere"))
        .unwrap_err()
        .to_string();

    assert_eq!(
        displace(&missing).unwrap_err(),
        UnmovedProgram {
            path: missing,
            reason: system_said,
        }
    );
}

#[cfg(target_family = "windows")]
#[test]
fn every_program_of_a_member_that_cannot_be_moved_aside_is_named_and_the_others_are_placed() {
    use std::os::windows::fs::OpenOptionsExt;

    let built = tempfile::tempdir().unwrap();
    let installed = tempfile::tempdir().unwrap();
    let names = ["first.exe", "second.exe", "third.exe"];
    let binaries = names.map(|name| a_binary_at(built.path(), name, "the new build"));
    let destinations = names.map(|name| a_binary_at(installed.path(), name, "the old build"));
    let [first, second, third] = &destinations;
    let held_open = [first, third].map(|program| {
        fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(program)
            .unwrap()
    });

    let placement = placed_onto(installed.path(), &binaries).unwrap();

    drop(held_open);
    let Placement::Stopped(unmoved) = placement else {
        panic!("two programs were held open and none was reported");
    };
    assert_eq!(
        unmoved.paths().collect::<Vec<_>>(),
        [first.as_path(), third.as_path()]
    );
    assert_eq!(fs::read_to_string(second).unwrap(), "the new build");
}

#[test]
fn a_superseded_image_that_cannot_be_removed_is_logged_with_its_cause_and_the_rest_are_removed() {
    let directory = tempfile::tempdir().unwrap();
    let report = RunReport::open_in(&directory.path().join("logs"), RunKind::Apply).unwrap();
    let irremovable = a_directory_holding(directory.path(), "rg.exe.superseded", "in the way");
    let removable = a_binary_at(directory.path(), "fd.exe.superseded", "an old image");
    let refusal = fs::remove_file(&irremovable).unwrap_err().to_string();

    sweep(&[Ok(irremovable.clone()), Ok(removable.clone())], &report);

    let written = fs::read_to_string(report.log_path()).unwrap();
    assert!(
        written.lines().any(|line| {
            line.contains(&irremovable.display().to_string()) && line.contains(&refusal)
        }),
        "{written}"
    );
    assert!(!removable.exists());
}

#[test]
fn a_directory_that_does_not_exist_holds_no_entries_and_a_file_in_its_place_is_unreadable() {
    let directory = tempfile::tempdir().unwrap();
    let report = RunReport::open_in(&directory.path().join("logs"), RunKind::Apply).unwrap();
    let machine = a_machine_in(directory.path(), &report);
    let file = a_binary_at(directory.path(), "rg.exe", "not a directory");

    let absent = machine.directory_entries(&directory.path().join("absent"));
    let unreadable = machine.directory_entries(&file);

    assert_eq!(absent.unwrap(), Vec::<PathBuf>::new());
    assert_eq!(unreadable.unwrap_err().path, file);
}

#[test]
fn superseded_images_are_found_in_every_directory_the_program_can_displace_into() {
    let home_directory = tempfile::tempdir().unwrap();
    let cargo_home = tempfile::tempdir().unwrap();
    let cargo_directory = cargo_home.path().join("bin");
    let tool_directory = crate::tool_directory_within(home_directory.path());
    let tool_binaries_directory = tool_directory.join("bin");
    fs::create_dir_all(&tool_binaries_directory).unwrap();
    fs::create_dir_all(&cargo_directory).unwrap();
    a_binary_at(
        &tool_binaries_directory,
        "dotfiles_configurator.exe.superseded",
        "an old tool image",
    );
    a_binary_at(
        &cargo_directory,
        "claude-session.exe.superseded",
        "an old cargo image",
    );

    let report = RunReport::open_in(home_directory.path(), RunKind::Apply).unwrap();
    let machine = LocalMachine {
        tool_directory,
        cargo_home: cargo_home.path().to_path_buf(),
        ..a_machine_in(home_directory.path(), &report)
    };

    let images: Vec<PathBuf> = machine
        .superseded_images()
        .into_iter()
        .collect::<Result<_, _>>()
        .unwrap();

    assert!(
        images.contains(&cargo_directory.join("claude-session.exe.superseded")),
        "{images:?}"
    );
    assert!(
        images.contains(&tool_binaries_directory.join("dotfiles_configurator.exe.superseded")),
        "{images:?}"
    );
    assert_eq!(images.len(), 2, "{images:?}");
}

#[test]
fn a_directory_that_cannot_be_searched_for_superseded_images_is_named_beside_those_found() {
    let directory = tempfile::tempdir().unwrap();
    let report = RunReport::open_in(&directory.path().join("logs"), RunKind::Apply).unwrap();
    let cargo_home = directory.path().join("cargo");
    let tool_directory = directory.path().join("tool");
    let tool_binaries = tool_directory.join("bin");
    fs::create_dir_all(&cargo_home).unwrap();
    fs::create_dir_all(&tool_binaries).unwrap();
    let unsearchable = a_binary_at(&cargo_home, "bin", "not a directory");
    let image = a_binary_at(&tool_binaries, "rg.exe.superseded", "an old image");
    let machine = LocalMachine {
        tool_directory,
        cargo_home,
        ..a_machine_in(directory.path(), &report)
    };

    let images = machine.superseded_images();
    machine.sweep_superseded_images();

    let [Ok(found), Err(failure)] = images.as_slice() else {
        panic!("expected one image and one failure, got {images:?}");
    };
    assert_eq!((found, &failure.path), (&image, &unsearchable));
    let written = fs::read_to_string(report.log_path()).unwrap();
    assert!(written.contains(&failure.to_string()), "{written}");
    assert!(!image.exists());
}

#[test]
fn a_replacement_for_a_binary_nothing_runs_takes_its_name_and_moves_nothing_aside() {
    let directory = tempfile::tempdir().unwrap();
    let destination = a_binary_at(directory.path(), "rg.exe", "the old image");

    let placed = swapped_in(&destination, |incoming| {
        fs::write(incoming, "the new image")?;
        Ok(())
    })
    .unwrap();

    assert_eq!(
        (
            placed,
            fs::read_to_string(&destination).unwrap(),
            superseded_name(&destination).exists(),
            incoming_name(&destination).exists(),
        ),
        (Placement::Placed, "the new image".to_owned(), false, false)
    );
}

#[cfg(target_family = "windows")]
#[test]
fn a_replacement_is_written_whole_before_the_running_image_leaves_its_name() {
    let directory = tempfile::tempdir().unwrap();
    let destination = directory.path().join("waiting-fixture.exe");
    let mut running = a_program_running_from(&destination);
    let image = fs::read(&destination).unwrap();
    let mut named_while_writing = false;

    let placed = swapped_in(&destination, |incoming| {
        named_while_writing = destination.exists();
        fs::write(incoming, "the new image")?;
        Ok(())
    });
    let ended_early = running.try_wait().unwrap();
    running.kill().unwrap();
    running.wait().unwrap();

    assert_eq!(
        (
            placed.unwrap(),
            ended_early,
            named_while_writing,
            fs::read(&destination).unwrap(),
            fs::read(superseded_name(&destination)).unwrap() == image,
            incoming_name(&destination).exists(),
        ),
        (
            Placement::Placed,
            None,
            true,
            b"the new image".to_vec(),
            true,
            false,
        )
    );
}

#[test]
fn a_released_binary_whose_replacement_cannot_be_written_stays_installed_as_it_was() {
    let directory = tempfile::tempdir().unwrap();
    let report = RunReport::open_in(directory.path(), RunKind::Apply).unwrap();
    let machine = a_machine_in(directory.path(), &report);
    let binary = crate::currency::own_currency();
    let installed_path = binary.path_within(&machine.binaries_directory());
    fs::create_dir_all(machine.binaries_directory()).unwrap();
    fs::write(&installed_path, "the old image").unwrap();
    fs::create_dir(incoming_name(&installed_path)).unwrap();
    let file = DownloadedFile::in_a_folder_of_its_own("release.zip").unwrap();
    let folder = file.path().parent().unwrap().to_path_buf();
    archive_holding(&folder, &[(&binary.entry.to_string(), b"the new image")]);

    let installed = machine.install_released_binary(Downloaded::fetched(binary, file));

    assert_eq!(
        (
            installed.unwrap_err().to_string(),
            fs::read_to_string(&installed_path).unwrap(),
        ),
        (
            format!(
                "Could not write {}",
                incoming_name(&installed_path).display()
            ),
            "the old image".to_owned(),
        )
    );
}

#[test]
fn a_replacement_that_cannot_be_written_leaves_the_running_image_under_its_name() {
    let directory = tempfile::tempdir().unwrap();
    let destination = a_binary_at(directory.path(), "rg.exe", "the old image");

    let swapped = swapped_in(&destination, |incoming| {
        fs::write(incoming, "half an image")?;
        Err(anyhow!("the disk filled"))
    });

    assert_eq!(swapped.unwrap_err().to_string(), "the disk filled");
    assert_eq!(fs::read_to_string(&destination).unwrap(), "the old image");
    assert!(!superseded_name(&destination).exists());
    assert!(!incoming_name(&destination).exists());
}

#[test]
fn a_replacement_for_a_name_nothing_holds_yet_is_moved_straight_onto_it() {
    let directory = tempfile::tempdir().unwrap();
    let destination = directory.path().join("stop-gate.exe");

    let placed = swapped_in(&destination, |incoming| {
        fs::write(incoming, "the first image")?;
        Ok(())
    })
    .unwrap();

    assert_eq!(
        (
            placed,
            fs::read_to_string(&destination).unwrap(),
            superseded_name(&destination).exists(),
            incoming_name(&destination).exists(),
        ),
        (
            Placement::Placed,
            "the first image".to_owned(),
            false,
            false
        )
    );
}

#[test]
fn every_binary_a_member_built_into_staging_takes_its_name_where_cargo_installs() {
    let staging = tempfile::tempdir().unwrap();
    let installed = tempfile::tempdir().unwrap();
    a_binary_at(staging.path(), "session-census.exe", "the new census");
    a_binary_at(
        staging.path(),
        "tool-use-statistics.exe",
        "the new statistics",
    );
    a_binary_at(installed.path(), "session-census.exe", "the old census");

    let placed = placed_from(staging.path(), installed.path()).unwrap();

    assert_eq!(
        (
            placed,
            fs::read_to_string(installed.path().join("session-census.exe")).unwrap(),
            fs::read_to_string(installed.path().join("tool-use-statistics.exe")).unwrap(),
        ),
        (
            Placement::Placed,
            "the new census".to_owned(),
            "the new statistics".to_owned()
        )
    );
}

#[test]
fn a_binary_nothing_runs_leaves_no_image_behind_once_it_is_replaced() {
    let staging = tempfile::tempdir().unwrap();
    let installed = tempfile::tempdir().unwrap();
    a_binary_at(staging.path(), "session-census.exe", "the new census");
    let destination = a_binary_at(installed.path(), "session-census.exe", "the old census");

    placed_from(staging.path(), installed.path()).unwrap();

    assert!(!superseded_name(&destination).exists());
}

#[test]
fn a_member_whose_build_left_nothing_in_staging_is_refused_rather_than_called_installed() {
    let staging = tempfile::tempdir().unwrap();
    let installed = tempfile::tempdir().unwrap();

    let refusal = placed_from(staging.path(), installed.path()).unwrap_err();

    let NoBinaryBuilt { staging: empty } = refusal.downcast_ref().expect("no binary built");
    assert_eq!(empty, staging.path());
}

#[test]
fn a_binary_nothing_runs_is_removed_outright_rather_than_moved_aside() {
    let directory = tempfile::tempdir().unwrap();
    let binary = a_binary_at(directory.path(), "session-census.exe", "an image");

    let displaced = removed_or_displaced(&binary).unwrap();

    assert_eq!(
        (
            displaced,
            binary.exists(),
            superseded_name(&binary).exists()
        ),
        (None, false, false)
    );
}

#[test]
fn a_binary_already_gone_is_removed_without_complaint() {
    let directory = tempfile::tempdir().unwrap();

    let displaced = removed_or_displaced(&directory.path().join("session-census.exe")).unwrap();

    assert_eq!(displaced, None);
}

#[test]
fn a_binary_kept_aside_through_an_uninstall_is_back_under_its_name_with_its_bytes() {
    let directory = tempfile::tempdir().unwrap();
    let binary = a_binary_at(directory.path(), "stop-gate.exe", "the built image");
    let kept = kept_aside(std::slice::from_ref(&binary)).unwrap();

    fs::remove_file(&binary).unwrap();
    kept.put_back().unwrap();

    assert_eq!(
        (
            fs::read_to_string(&binary).unwrap(),
            incoming_name(&binary).exists()
        ),
        ("the built image".to_owned(), false)
    );
}

#[cfg(target_family = "windows")]
const ROLE_VARIABLE: &str = "RUNNING_BINARY_TEST_ROLE";
#[cfg(target_family = "windows")]
const WAITING: &str = "wait";
#[cfg(target_family = "windows")]
const READY: &str = "the fixture is waiting";

#[cfg(target_family = "windows")]
#[test]
fn a_fixture_that_waits_for_its_input_to_close_only_in_its_role() {
    if std::env::var(ROLE_VARIABLE).as_deref() == Ok(WAITING) {
        println!("\n{READY}");
        std::io::read_to_string(std::io::stdin()).unwrap();
    }
}

#[cfg(target_family = "windows")]
fn a_program_running_from(binary: &Path) -> std::process::Child {
    fs::copy(std::env::current_exe().unwrap(), binary).unwrap();
    let mut running = std::process::Command::new(binary)
        .env(ROLE_VARIABLE, WAITING)
        .args([
            "--exact",
            "--nocapture",
            "machine::local::tests::a_fixture_that_waits_for_its_input_to_close_only_in_its_role",
        ])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut printed =
        std::io::BufRead::lines(std::io::BufReader::new(running.stdout.take().unwrap()));
    assert!(printed.any(|line| line.unwrap() == READY));
    running
}

#[cfg(target_family = "windows")]
#[test]
fn a_running_binary_kept_aside_through_an_uninstall_is_back_under_its_name_with_its_bytes() {
    let directory = tempfile::tempdir().unwrap();
    let binary = directory.path().join("waiting-fixture.exe");
    let mut running = a_program_running_from(&binary);
    let image = fs::read(&binary).unwrap();
    let kept = kept_aside(std::slice::from_ref(&binary)).unwrap();

    let uninstalled = fs::remove_file(&binary);
    let put_back = kept.put_back();
    let ended_early = running.try_wait().unwrap();
    running.kill().unwrap();
    running.wait().unwrap();

    uninstalled.unwrap();
    put_back.unwrap();
    assert_eq!(
        (
            ended_early,
            fs::read(&binary).unwrap() == image,
            incoming_name(&binary).exists()
        ),
        (None, true, false)
    );
}

#[cfg(target_family = "windows")]
#[test]
fn a_running_binary_cannot_be_deleted_and_is_moved_aside_instead() {
    let directory = tempfile::tempdir().unwrap();
    let binary = directory.path().join("waiting-fixture.exe");
    let mut running = a_program_running_from(&binary);

    let displaced = removed_or_displaced(&binary);
    running.kill().unwrap();
    running.wait().unwrap();

    assert_eq!(
        (displaced.unwrap(), binary.exists()),
        (Some(superseded_name(&binary)), false)
    );
}

#[test]
fn a_recorded_binary_already_gone_is_stood_in_for_by_an_empty_file_the_uninstall_takes() {
    let directory = tempfile::tempdir().unwrap();
    let absent = directory.path().join("session-census.exe");
    let kept = kept_aside(std::slice::from_ref(&absent)).unwrap();
    let stood_in = fs::read(&absent).unwrap();

    fs::remove_file(&absent).unwrap();
    kept.put_back().unwrap();

    assert_eq!((stood_in, absent.exists()), (Vec::new(), false));
}

#[test]
fn an_uninstall_that_failed_leaves_the_binaries_and_nothing_it_wrote_beside_them() {
    let directory = tempfile::tempdir().unwrap();
    let binary = a_binary_at(directory.path(), "stop-gate.exe", "the built image");
    let absent = directory.path().join("session-census.exe");
    let kept = kept_aside(&[binary.clone(), absent.clone()]).unwrap();

    kept.restoring(anyhow!("cargo refused"));

    assert_eq!(
        (
            fs::read_to_string(&binary).unwrap(),
            incoming_name(&binary).exists(),
            absent.exists()
        ),
        ("the built image".to_owned(), false, false)
    );
}

#[test]
fn a_binary_that_cannot_be_put_back_is_named_beside_the_failed_uninstall_and_the_rest_return() {
    let directory = tempfile::tempdir().unwrap();
    let blocked = a_binary_at(directory.path(), "stop-gate.exe", "the built image");
    let free = a_binary_at(directory.path(), "session-census.exe", "another image");
    let kept = kept_aside(&[blocked.clone(), free.clone()]).unwrap();
    fs::remove_file(&blocked).unwrap();
    a_directory_holding(directory.path(), "stop-gate.exe", "in the way");

    let failure = kept.restoring(anyhow!("cargo refused"));

    let told: Vec<String> = failure.chain().map(ToString::to_string).collect();
    let [unrestored, uninstall] = told.as_slice() else {
        panic!("expected the blocked binary and the uninstall, got {told:?}");
    };
    assert!(
        unrestored.contains(&incoming_name(&blocked).display().to_string()),
        "{unrestored}"
    );
    assert_eq!(uninstall, "cargo refused");
    assert_eq!(fs::read_to_string(&free).unwrap(), "another image");
}

#[test]
fn restoring_puts_the_moved_image_back_under_the_name_it_had() {
    let directory = tempfile::tempdir().unwrap();
    let destination = a_binary_at(directory.path(), "claude-session.exe", "the old image");
    let superseded = displace(&destination).unwrap();

    restore(&superseded, &destination).unwrap();

    assert_eq!(fs::read_to_string(&destination).unwrap(), "the old image");
    assert!(!superseded.exists());
}

#[cfg(target_family = "windows")]
const A_SHELL_EVERY_MACHINE_HAS: Shell = Shell::CommandPrompt;
#[cfg(target_family = "unix")]
const A_SHELL_EVERY_MACHINE_HAS: Shell = Shell::Bash;

fn shell_invocation(shell: Shell, arguments: &[String]) -> (&'static str, Vec<String>) {
    let line = CommandLine::from(ShellCommand { shell, arguments });
    (line.program, line.arguments)
}

fn echoing_two_lines() -> (&'static str, Vec<String>) {
    shell_invocation(
        A_SHELL_EVERY_MACHINE_HAS,
        &[
            "echo".to_owned(),
            "first".to_owned(),
            "&&".to_owned(),
            "echo".to_owned(),
            "second".to_owned(),
        ],
    )
}

#[cfg(target_family = "windows")]
#[tokio::test]
async fn a_command_prompt_command_quoting_a_path_acts_on_that_path() {
    let directory = tempfile::tempdir().unwrap();
    let report = silent_report(directory.path());
    let quoted = directory.path().join("two words");
    let (program, making) = shell_invocation(
        Shell::CommandPrompt,
        &["mkdir".to_owned(), format!("\"{}\"", quoted.display())],
    );
    let (_, looking) = shell_invocation(
        Shell::CommandPrompt,
        &[format!("if exist \"{}\" echo found", quoted.display())],
    );

    let made = stream(
        Path::new(program),
        &making,
        &[],
        None,
        StandardOutput::Shown,
        &report,
    )
    .await
    .unwrap();
    let looked = capture(Path::new(program), &looking, &report).unwrap();

    assert_eq!(
        (
            made.exited.succeeded(),
            quoted.is_dir(),
            looked.standard_output.trim()
        ),
        (true, true, "found")
    );
}

#[cfg(target_family = "windows")]
#[test]
fn a_batch_file_on_the_search_path_is_launched_by_its_bare_name_with_its_argument_whole() {
    let directory = tempfile::tempdir().unwrap();
    let report = RunReport::open_in(directory.path(), RunKind::Apply).unwrap();
    a_binary_at(directory.path(), "echo-argument.bat", "@echo %~1\r\n");
    let argument = "coderabbit_findings@{git: {url: https://example.invalid/dotfiles.git, \
                    path: tools/coderabbit-findings, ref: main}}";

    let output = capture_with(
        Path::new("echo-argument"),
        &[argument.to_owned()],
        &[("PATH".to_owned(), directory.path().display().to_string())],
        &report,
    )
    .unwrap();

    assert_eq!(output.standard_output.trim(), argument);
}

fn cleared_for(program: &str) -> BTreeSet<String> {
    child(Path::new(program), &[], &[])
        .get_envs()
        .filter(|(_, value)| value.is_none())
        .map(|(name, _)| name.to_string_lossy().into_owned())
        .collect()
}

#[test]
fn no_child_inherits_what_points_git_at_the_repository_whose_hook_started_the_configurator() {
    let redirecting = BTreeSet::from(REDIRECTING_VARIABLES.map(str::to_owned));
    let injecting = BTreeSet::from(INJECTING_VARIABLES.map(str::to_owned));

    assert_eq!(cleared_for("cargo"), redirecting);
    assert_eq!(cleared_for("git"), &redirecting | &injecting);
}

fn silent_report(directory: &Path) -> RunReport {
    RunReport::open_showing(
        directory,
        RunKind::Apply,
        Screen::Lines(Box::new(std::io::sink())),
    )
    .unwrap()
}

#[tokio::test]
async fn every_line_a_changing_child_writes_reaches_the_log() {
    let directory = tempfile::tempdir().unwrap();
    let report = silent_report(directory.path());
    let (program, arguments) = echoing_two_lines();

    let output = stream(
        Path::new(&program),
        &arguments,
        &[],
        None,
        StandardOutput::Shown,
        &report,
    )
    .await
    .unwrap();

    let written = fs::read_to_string(report.log_path()).unwrap();
    assert!(output.exited.succeeded(), "{output:?}");
    assert!(
        written.contains("first") && written.contains("second"),
        "{written}"
    );
}

fn exiting_with(code: &str) -> (&'static str, Vec<String>) {
    shell_invocation(
        A_SHELL_EVERY_MACHINE_HAS,
        &["exit".to_owned(), code.to_owned()],
    )
}

fn reported_to(transcript: &Transcript, directory: &Path) -> RunReport {
    RunReport::open_showing(directory, RunKind::Apply, transcript.screen()).unwrap()
}

fn exits_logged_in(transcript: &Transcript) -> Vec<(PathBuf, Exited)> {
    transcript
        .everything_logged()
        .into_iter()
        .filter_map(|reported| match reported {
            Reported::Exited {
                program, exited, ..
            } => Some((program, exited)),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn a_streamed_child_has_the_code_it_exited_with_written_to_the_log() {
    let directory = tempfile::tempdir().unwrap();
    for code in [0, 3] {
        let transcript = Transcript::default();
        let (program, arguments) = exiting_with(&code.to_string());

        stream(
            Path::new(&program),
            &arguments,
            &[],
            None,
            StandardOutput::Shown,
            &reported_to(&transcript, directory.path()),
        )
        .await
        .unwrap();

        assert_eq!(
            exits_logged_in(&transcript),
            [(PathBuf::from(program), Exited::Code(code))]
        );
    }
}

#[test]
fn a_captured_child_has_the_code_it_exited_with_written_to_the_log() {
    let directory = tempfile::tempdir().unwrap();
    for code in [0, 3] {
        let transcript = Transcript::default();
        let (program, arguments) = exiting_with(&code.to_string());

        capture(
            Path::new(&program),
            &arguments,
            &reported_to(&transcript, directory.path()),
        )
        .unwrap();

        assert_eq!(
            exits_logged_in(&transcript),
            [(PathBuf::from(program), Exited::Code(code))]
        );
    }
}

fn lingering_for_five_seconds() -> (&'static str, Vec<String>) {
    let waiting: &[&str] = match A_SHELL_EVERY_MACHINE_HAS {
        Shell::CommandPrompt => &["ping", "-n", "6", "127.0.0.1"],
        Shell::Bash | Shell::PowerShell | Shell::Wsl => &["sleep", "5"],
    };
    shell_invocation(
        A_SHELL_EVERY_MACHINE_HAS,
        &waiting
            .iter()
            .map(|word| (*word).to_owned())
            .collect::<Vec<_>>(),
    )
}

proptest! {
    #[test]
    fn a_program_is_out_of_time_from_its_deadline_on_and_never_before(
        deadline in (1_u64..=10_000).prop_map(Duration::from_millis),
        early in (1_u64..=10_000).prop_map(Duration::from_millis),
        late in (0_u64..=10_000).prop_map(Duration::from_millis),
    ) {
        let before = deadline.saturating_sub(early);

        prop_assert_eq!(
            Awaited::<Exited>::after(before, deadline, None),
            Awaited::StillRunning
        );
        prop_assert_eq!(
            Awaited::<Exited>::after(deadline + late, deadline, None),
            Awaited::OutOfTime
        );
    }
}

#[test]
fn a_program_running_to_its_deadline_is_out_of_time_at_it_and_not_just_short_of_it() {
    let just_short = VERSION_REPORT_DEADLINE - Duration::from_nanos(1);

    assert_eq!(
        [just_short, VERSION_REPORT_DEADLINE].map(|elapsed| Awaited::<Exited>::after(
            elapsed,
            VERSION_REPORT_DEADLINE,
            None
        )),
        [Awaited::StillRunning, Awaited::OutOfTime]
    );
}

#[test]
fn a_program_found_ended_after_its_deadline_has_ended_rather_than_run_out_of_time() {
    assert_eq!(
        Awaited::after(
            VERSION_REPORT_DEADLINE * 2,
            VERSION_REPORT_DEADLINE,
            Some(Exited::Code(0))
        ),
        Awaited::Ended(Exited::Code(0))
    );
}

#[test]
fn a_version_report_still_running_at_its_deadline_is_stopped_as_unfinished() {
    let directory = tempfile::tempdir().unwrap();
    let report = RunReport::open_in(directory.path(), RunKind::Plan).unwrap();
    let (program, arguments) = lingering_for_five_seconds();
    let (clock, time) = FakeClock::at(DateTime::UNIX_EPOCH);

    let reported = time.run_advancing(VERSION_REPORT_DEADLINE, || {
        capture_within(
            Path::new(&program),
            &arguments,
            VERSION_REPORT_DEADLINE,
            &clock,
            &report,
        )
    });

    assert!(
        matches!(reported, Err(VersionReportFailure::Unfinished { .. })),
        "{reported:?}"
    );
}

struct BreakingOff;

impl Read for BreakingOff {
    fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
        Err(std::io::Error::from(std::io::ErrorKind::BrokenPipe))
    }
}

#[test]
fn version_output_that_breaks_off_is_a_failure_rather_than_what_was_read_before_it() {
    let directory = tempfile::tempdir().unwrap();
    let report = RunReport::open_in(directory.path(), RunKind::Plan).unwrap();
    let asked = Path::new("stop-gate");
    let printed = Read::chain(b"stop-gate 2ae2ffff".as_slice(), BreakingOff);

    let read = read_aside(drained_aside(Some(printed)), asked, &report);

    let Err(VersionReportFailure::OutputUnread { program, error }) = &read else {
        panic!("expected the output to be unread, got {read:?}");
    };
    assert_eq!(
        (program.as_path(), error.kind()),
        (asked, std::io::ErrorKind::BrokenPipe)
    );
    let written = fs::read_to_string(report.log_path()).unwrap();
    assert!(written.contains(&error.to_string()), "{written}");
}

#[test]
fn a_program_refusing_the_version_request_is_refused_holding_its_exit_and_its_words() {
    let directory = tempfile::tempdir().unwrap();
    let report = RunReport::open_in(directory.path(), RunKind::Plan).unwrap();
    let printing = "stop-gate 2ae2ffffb580fd56b040fe7df2f2e6ad1e44c41c";
    let (program, arguments) = match A_SHELL_EVERY_MACHINE_HAS {
        Shell::CommandPrompt => (
            "cmd",
            vec![
                "/C".to_owned(),
                format!("echo {printing}& echo error: unexpected argument>&2& exit 2"),
            ],
        ),
        Shell::Bash | Shell::PowerShell | Shell::Wsl => (
            "bash",
            vec![
                "-c".to_owned(),
                format!("echo {printing}; echo error: unexpected argument >&2; exit 2"),
            ],
        ),
    };

    let refused = capture_within(
        Path::new(program),
        &arguments,
        VERSION_REPORT_DEADLINE,
        &SystemClock,
        &report,
    )
    .unwrap_err();

    let VersionReportFailure::Refused(failure) = &refused else {
        panic!("{refused:?}");
    };
    assert_eq!(failure.exited, Exited::Code(2));
    assert_eq!(failure.standard_error.trim(), "error: unexpected argument");
}

#[test]
fn a_version_report_finished_before_its_deadline_hands_back_what_it_printed() {
    let directory = tempfile::tempdir().unwrap();
    let report = RunReport::open_in(directory.path(), RunKind::Plan).unwrap();
    let (program, arguments) = echoing_two_lines();

    let output = capture_within(
        Path::new(&program),
        &arguments,
        VERSION_REPORT_DEADLINE,
        &SystemClock,
        &report,
    )
    .unwrap();

    assert!(
        output.standard_output.contains("first") && output.standard_output.contains("second"),
        "{output:?}"
    );
}

#[test]
fn a_version_report_has_the_code_it_exited_with_written_to_the_log() {
    let directory = tempfile::tempdir().unwrap();
    let transcript = Transcript::default();
    let (program, arguments) = exiting_with("3");

    capture_within(
        Path::new(&program),
        &arguments,
        VERSION_REPORT_DEADLINE,
        &SystemClock,
        &reported_to(&transcript, directory.path()),
    )
    .unwrap_err();

    assert_eq!(
        exits_logged_in(&transcript),
        [(PathBuf::from(program), Exited::Code(3))]
    );
}

fn exit_refused_with(refusal: &anyhow::Error) -> Exited {
    refusal
        .downcast_ref::<CommandFailed>()
        .expect("a command that failed")
        .output
        .exited
}

#[tokio::test]
async fn the_refusal_of_a_streamed_child_holds_the_code_it_exited_with() {
    let directory = tempfile::tempdir().unwrap();
    let report = silent_report(directory.path());
    let (program, arguments) = exiting_with("3");

    let output = stream(
        Path::new(&program),
        &arguments,
        &[],
        None,
        StandardOutput::Shown,
        &report,
    )
    .await
    .unwrap();

    let refusal = output.failure_of(&CommandLine::of(Tool::Cargo.program(), arguments));
    assert_eq!(exit_refused_with(&refusal), Exited::Code(3));
}

#[test]
fn the_refusal_of_a_captured_child_holds_the_code_it_exited_with() {
    let directory = tempfile::tempdir().unwrap();
    let report = RunReport::open_in(directory.path(), RunKind::Plan).unwrap();
    let (program, arguments) = exiting_with("3");

    let output = capture(Path::new(&program), &arguments, &report).unwrap();

    let refusal = output.failure_of(&CommandLine::of(Tool::Git.program(), arguments));
    assert_eq!(exit_refused_with(&refusal), Exited::Code(3));
}

#[tokio::test]
async fn every_line_a_child_writes_while_converging_an_entry_reaches_the_log_prefixed_with_it() {
    let directory = tempfile::tempdir().unwrap();
    let report = silent_report(directory.path());
    let (program, arguments) = echoing_two_lines();
    let stop_gate = Entry::new(
        Lane::Cargo,
        &Resource::Package(Package::Cargo(CargoPackage {
            crate_name: PackageName::try_from("stop-gate").expect("a package name"),
            source: CargoSource::Registry {
                version: configuration::PackageCurrency::Latest,
            },
        })),
    );

    report
        .converging(&stop_gate, async {
            stream(
                Path::new(&program),
                &arguments,
                &[],
                None,
                StandardOutput::Shown,
                &report,
            )
            .await
            .unwrap()
        })
        .await;

    let written = fs::read_to_string(report.log_path()).unwrap();
    assert!(
        written.contains("[cargo] stop-gate: first")
            && written.contains("[cargo] stop-gate: second"),
        "{written}"
    );
}

#[tokio::test]
async fn a_streamed_child_still_hands_back_its_output_for_a_failure_message_to_quote() {
    let directory = tempfile::tempdir().unwrap();
    let report = silent_report(directory.path());
    let (program, arguments) = echoing_two_lines();

    let output = stream(
        Path::new(&program),
        &arguments,
        &[],
        None,
        StandardOutput::Shown,
        &report,
    )
    .await
    .unwrap();

    assert!(output.standard_output.contains("first"), "{output:?}");
    assert!(output.standard_output.contains("second"), "{output:?}");
}

#[test]
fn the_log_names_the_invocation_a_captured_read_ran() {
    let directory = tempfile::tempdir().unwrap();
    let report = RunReport::open_in(directory.path(), RunKind::Plan).unwrap();
    let (program, arguments) = echoing_two_lines();

    capture(Path::new(&program), &arguments, &report).unwrap();

    let written = fs::read_to_string(report.log_path()).unwrap();
    assert!(written.contains(program), "{written}");
}

#[test]
fn output_a_program_redirected_as_utf16_is_matchable_once_its_nuls_are_stripped() {
    let redirected: Vec<u8> = "Ubuntu (Default)"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();

    assert!(decode_output(&redirected).contains("Ubuntu (Default)"));
}

#[test]
fn output_from_a_program_that_does_not_redirect_as_utf16_is_left_alone() {
    assert_eq!(decode_output(b"committed v1.1.11:"), "committed v1.1.11:");
}

fn archive_holding(directory: &Path, entries: &[(&str, &[u8])]) -> PathBuf {
    let archive_path = directory.join("release.zip");
    let mut writer = zip::ZipWriter::new(fs::File::create(&archive_path).unwrap());
    for (name, contents) in entries {
        writer
            .start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        std::io::Write::write_all(&mut writer, contents).unwrap();
    }
    writer.finish().unwrap();
    archive_path
}

fn entry(path: &str) -> ArchiveEntry {
    ArchiveEntry::try_from(path.to_owned()).unwrap()
}

#[test]
fn the_entry_read_out_of_an_archive_is_the_one_the_configuration_named() {
    let directory = tempfile::tempdir().unwrap();
    let archive_path = archive_holding(
        directory.path(),
        &[("notes.txt", b"read me"), ("bin/rg.exe", b"the binary")],
    );

    let contents = read_archive_entry(&archive_path, &entry("bin/rg.exe")).unwrap();

    assert_eq!(contents, b"the binary");
}

#[test]
fn an_archive_holding_no_such_entry_is_refused_by_naming_what_it_does_hold() {
    let directory = tempfile::tempdir().unwrap();
    let archive_path = archive_holding(directory.path(), &[("rg.exe", b"the binary")]);

    let refusal = read_archive_entry(&archive_path, &entry("bin/rg.exe")).unwrap_err();

    let NoSuchEntry { held, .. } = refusal.downcast_ref().expect("no such entry");
    assert_eq!(held, &["rg.exe"]);
}

#[test]
fn a_binary_written_where_none_is_installed_needs_no_displacement() {
    let directory = tempfile::tempdir().unwrap();
    let destination = directory.path().join("rg.exe");

    place_executable(&destination, b"the new copy").unwrap();

    assert_eq!(fs::read(&destination).unwrap(), b"the new copy");
    assert!(!directory.path().join("rg.exe.superseded").exists());
}

fn failing_with(os_error: i32) -> Result<()> {
    Err(std::io::Error::from_raw_os_error(os_error))
        .context("Could not link .gitconfig to dotfiles/gitconfig")
}

fn linking_gitconfig() -> Result<ElevatedWork> {
    Ok(ElevatedWork::Link {
        link_path: PathBuf::from(".gitconfig"),
        target_path: PathBuf::from("dotfiles/gitconfig"),
    })
}

#[test]
fn work_that_failed_with_its_own_refusal_is_stopped_by_that_refusal() {
    let placement = placed_or_refused(failing_with(1314), linking_gitconfig).unwrap();

    assert_eq!(
        placement,
        Placement::Stopped(
            PrivilegeRefusal::of(linking_gitconfig().unwrap(), OsError(1314)).unwrap()
        )
    );
}

#[test]
fn work_that_failed_for_any_other_reason_keeps_that_failure() {
    let failure = placed_or_refused(failing_with(740), linking_gitconfig).unwrap_err();

    assert_eq!(
        failure
            .downcast_ref::<std::io::Error>()
            .and_then(std::io::Error::raw_os_error),
        Some(740)
    );
}

#[test]
fn work_that_cannot_be_described_after_failing_keeps_the_failure_it_met() {
    let failure = placed_or_refused(failing_with(740), || bail!("Could not read SteamSetup.exe"))
        .unwrap_err();

    assert_eq!(
        failure
            .downcast_ref::<std::io::Error>()
            .and_then(std::io::Error::raw_os_error),
        Some(740)
    );
}

#[cfg(target_family = "windows")]
const AN_ECHO_OF_CARGO_TARGET_DIR: &str = "echo %CARGO_TARGET_DIR%";
#[cfg(target_family = "unix")]
const AN_ECHO_OF_CARGO_TARGET_DIR: &str = "echo $CARGO_TARGET_DIR";

#[tokio::test]
async fn the_environment_a_changing_invocation_asks_for_reaches_the_child_that_runs_it() {
    let directory = tempfile::tempdir().unwrap();
    let report = silent_report(directory.path());
    let (program, arguments) = shell_invocation(
        A_SHELL_EVERY_MACHINE_HAS,
        &[AN_ECHO_OF_CARGO_TARGET_DIR.to_owned()],
    );
    let asked = "the-build-cache-of-a-revision";

    let output = stream(
        Path::new(&program),
        &arguments,
        &[("CARGO_TARGET_DIR".to_owned(), asked.to_owned())],
        None,
        StandardOutput::Shown,
        &report,
    )
    .await
    .unwrap();

    assert!(output.exited.succeeded(), "{output:?}");
    assert!(output.standard_output.contains(asked), "{output:?}");
}

#[tokio::test]
async fn output_the_caller_reads_is_handed_back_whole_and_kept_out_of_the_log() {
    let directory = tempfile::tempdir().unwrap();
    let report = silent_report(directory.path());
    let asked = "the-build-cache-of-a-revision";
    let (program, arguments) = shell_invocation(
        A_SHELL_EVERY_MACHINE_HAS,
        &[AN_ECHO_OF_CARGO_TARGET_DIR.to_owned()],
    );

    let output = stream(
        Path::new(&program),
        &arguments,
        &[("CARGO_TARGET_DIR".to_owned(), asked.to_owned())],
        None,
        StandardOutput::ReadByTheCaller,
        &report,
    )
    .await
    .unwrap();

    let written = fs::read_to_string(report.log_path()).unwrap();
    assert_eq!(
        (output.standard_output.trim(), written.contains(asked)),
        (asked, false)
    );
}

fn build_cache_holding(revisions: &[&str]) -> tempfile::TempDir {
    let build_cache = tempfile::tempdir().unwrap();
    for revision in revisions {
        fs::create_dir_all(build_cache.path().join(revision).join("release")).unwrap();
    }

    build_cache
}

fn reaped_from(build_cache: &Path, keeping: &BTreeSet<PathBuf>) -> BTreeMap<PathBuf, bool> {
    builds_reaped(build_cache, keeping)
        .unwrap()
        .into_iter()
        .map(|(path, removed)| (path, removed.is_ok()))
        .collect()
}

#[test]
fn building_a_revision_reaps_the_builds_of_every_other_revision() {
    let build_cache = build_cache_holding(&["older", "oldest", "current"]);
    let keeping = build_cache.path().join("current");

    let reaped = reaped_from(build_cache.path(), &BTreeSet::from([keeping.clone()]));

    assert_eq!(reaped.len(), 2);
    assert!(keeping.exists());
    assert!(!build_cache.path().join("older").exists());
    assert!(!build_cache.path().join("oldest").exists());
}

#[test]
fn building_two_revisions_at_once_keeps_the_builds_of_both() {
    let build_cache = build_cache_holding(&["older", "dotfiles", "configurator"]);
    let keeping = BTreeSet::from([
        build_cache.path().join("dotfiles"),
        build_cache.path().join("configurator"),
    ]);

    let reaped = reaped_from(build_cache.path(), &keeping);

    assert_eq!(
        reaped,
        BTreeMap::from([(build_cache.path().join("older"), true)])
    );
    assert!(keeping.iter().all(|kept| kept.exists()));
}

#[test]
fn building_the_only_revision_a_build_cache_holds_reaps_nothing() {
    let build_cache = build_cache_holding(&["current"]);
    let keeping = build_cache.path().join("current");

    let reaped = reaped_from(build_cache.path(), &BTreeSet::from([keeping.clone()]));

    assert_eq!(reaped, BTreeMap::new());
    assert!(keeping.exists());
}

#[test]
fn building_against_a_build_cache_that_does_not_exist_yet_reaps_nothing() {
    let absent = tempfile::tempdir().unwrap().path().join("build-cache");

    let reaped = reaped_from(&absent, &BTreeSet::from([absent.join("current")]));

    assert_eq!(reaped, BTreeMap::new());
}

#[test]
fn a_build_directory_that_cannot_be_reaped_is_reported_beside_the_ones_that_were() {
    let build_cache = build_cache_holding(&["older"]);
    let unreapable = a_binary_at(build_cache.path(), "unreapable", "a file is no directory");

    let reaped = reaped_from(build_cache.path(), &BTreeSet::new());

    assert_eq!(
        reaped,
        BTreeMap::from([
            (build_cache.path().join("older"), true),
            (unreapable, false),
        ])
    );
}

#[test]
fn a_build_cache_that_cannot_be_read_is_an_error_rather_than_an_empty_one() {
    let directory = tempfile::tempdir().unwrap();
    let unreadable = a_binary_at(directory.path(), "build-cache", "a file is no directory");

    let refusal = builds_reaped(&unreadable, &BTreeSet::new()).unwrap_err();

    assert_eq!(refusal.kind(), std::io::ErrorKind::NotADirectory);
}

fn tarball_holding(directory: &Path, entries: &[(&str, &[u8])]) -> PathBuf {
    let archive_path = directory.join("gh_2.89.0_linux_amd64.tar.gz");
    let encoder = flate2::write::GzEncoder::new(
        fs::File::create(&archive_path).unwrap(),
        flate2::Compression::default(),
    );
    let mut builder = tar::Builder::new(encoder);
    for (name, contents) in entries {
        let mut header = tar::Header::new_gnu();
        header.set_size(contents.len() as u64);
        header.set_mode(0o755);
        header.set_cksum();
        builder.append_data(&mut header, name, *contents).unwrap();
    }
    builder.into_inner().unwrap().finish().unwrap();
    archive_path
}

#[test]
fn gh_is_read_out_of_the_bin_directory_of_its_release_tarball() {
    let directory = tempfile::tempdir().unwrap();
    let archive_path = tarball_holding(
        directory.path(),
        &[
            ("gh_2.89.0_linux_amd64/LICENSE", b"license"),
            ("gh_2.89.0_linux_amd64/bin/gh", b"the gh binary"),
        ],
    );

    assert_eq!(gh_out_of(&archive_path).unwrap(), b"the gh binary");
}

#[test]
fn gh_is_read_out_of_the_bin_directory_of_its_release_zip() {
    let directory = tempfile::tempdir().unwrap();
    let archive_path = archive_holding(
        directory.path(),
        &[("LICENSE", b"license"), ("bin/gh.exe", b"the gh binary")],
    );

    assert_eq!(gh_out_of(&archive_path).unwrap(), b"the gh binary");
}

#[test]
fn a_gh_whose_writing_is_cut_off_leaves_nothing_at_its_path() {
    let directory = tempfile::tempdir().unwrap();
    let gh = directory.path().join("gh");

    let placed = placed_whole(&gh, |incoming| {
        fs::write(incoming, b"the first half")?;
        Err(anyhow!("the write was cut off"))
    });

    assert!(placed.is_err());
    assert!(gh.symlink_metadata().is_err());
}

#[test]
fn a_gh_written_whole_is_in_place_under_its_name() {
    let directory = tempfile::tempdir().unwrap();
    let gh = directory.path().join("gh");

    placed_whole(&gh, |incoming| place_executable(incoming, b"the gh binary")).unwrap();

    assert_eq!(fs::read(&gh).unwrap(), b"the gh binary");
}

#[test]
fn a_release_archive_without_gh_in_a_bin_directory_is_refused() {
    let directory = tempfile::tempdir().unwrap();
    let archive_path = tarball_holding(directory.path(), &[("gh_2.89.0/gh", b"misplaced")]);

    assert!(gh_out_of(&archive_path).is_err());
}

#[test]
fn a_gh_the_configurator_starts_runs_without_its_own_configuration_directory() {
    let gh = gh_at(&crate::prerequisite::gh_within(Path::new("home")));

    let cleared: Vec<&std::ffi::OsStr> = gh.cleared().collect();

    assert_eq!(cleared, vec![std::ffi::OsStr::new("GH_CONFIG_DIR")]);
}

fn a_client() -> Result<Arc<octocrab::Octocrab>, String> {
    octocrab::Octocrab::builder()
        .build()
        .map(Arc::new)
        .map_err(|failure| failure.to_string())
}

#[tokio::test]
async fn an_account_reads_github_through_one_client() {
    let alice = estates::Account::try_from("Alice").unwrap();
    let clients = ReadingClients::default();

    let first = clients.kept_or(&alice, a_client).unwrap();
    let second = clients.kept_or(&alice, a_client).unwrap();

    assert!(Arc::ptr_eq(&first, &second));
}

#[tokio::test]
async fn an_account_signed_in_again_reads_github_through_a_new_client() {
    let alice = estates::Account::try_from("Alice").unwrap();
    let clients = ReadingClients::default();

    let before = clients.kept_or(&alice, a_client).unwrap();
    clients.forget(&alice);
    let after = clients.kept_or(&alice, a_client).unwrap();

    assert!(!Arc::ptr_eq(&before, &after));
}

const HELD_BINARY: &[u8] =
    b"the gh binary, long enough to be worth compressing, compressing, compressing";

#[derive(Debug, Clone)]
enum ArchiveDamage {
    CutOff(proptest::sample::Index),
    Flipped(proptest::sample::Index, u8),
}

impl ArchiveDamage {
    fn done_to(&self, archive_path: &Path) {
        let mut bytes = fs::read(archive_path).unwrap();
        match self {
            Self::CutOff(at) => bytes.truncate(at.index(bytes.len())),
            Self::Flipped(at, bits) => {
                let at = at.index(bytes.len());
                bytes[at] ^= bits;
            }
        }
        fs::write(archive_path, bytes).unwrap();
    }
}

fn archive_damage() -> impl proptest::strategy::Strategy<Value = ArchiveDamage> {
    use proptest::prelude::*;
    prop_oneof![
        any::<prop::sample::Index>().prop_map(ArchiveDamage::CutOff),
        (any::<prop::sample::Index>(), 1..=u8::MAX)
            .prop_map(|(at, bits)| ArchiveDamage::Flipped(at, bits)),
    ]
}

proptest::proptest! {
    #[test]
    fn a_damaged_gh_tarball_never_yields_another_binary(damage in archive_damage()) {
        let directory = tempfile::tempdir().unwrap();
        let archive_path = tarball_holding(directory.path(), &[("gh/bin/gh", HELD_BINARY)]);
        damage.done_to(&archive_path);

        if let Ok(contents) = gh_out_of(&archive_path) {
            proptest::prop_assert_eq!(contents, HELD_BINARY);
        }
    }

    #[test]
    fn a_damaged_release_archive_never_yields_another_binary(damage in archive_damage()) {
        let directory = tempfile::tempdir().unwrap();
        let archive_path = archive_holding(directory.path(), &[("tool.exe", HELD_BINARY)]);
        damage.done_to(&archive_path);

        if let Ok(contents) = read_archive_entry(&archive_path, &entry("tool.exe")) {
            proptest::prop_assert_eq!(contents, HELD_BINARY);
        }
    }
}
