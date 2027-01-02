use {
    crate::{
        declarations::{Reporting, declaring, enacted, named_repository},
        fake_machine::FakeMachine,
    },
    configuration::{
        Application, ApplicationName, ApplicationSource, AssetPattern, Installer, PresenceCheck,
        Resource, Version,
    },
    dotfiles_configurator::{
        machine::{
            InstallerDownload,
            release_reading::{ReleaseAsset, ReleaseReading},
        },
        reporting::RunKind,
    },
    url::Url,
};

fn url(address: &str) -> Url {
    Url::parse(address).expect("a url")
}

async fn downloaded_for(
    source: ApplicationSource,
    machine: &FakeMachine,
) -> Vec<InstallerDownload> {
    let declared = Resource::Application(Application::Installer(Installer {
        name: ApplicationName::from("Neovim"),
        source,
        presence_check: PresenceCheck::CommandOnPath {
            command: "Neovim".to_owned(),
        },
    }));
    let reporting = Reporting::opening(RunKind::Apply);

    enacted(&declaring(vec![declared], Vec::new()), machine, &reporting).await;
    machine.installers_downloaded()
}

#[tokio::test]
async fn an_installer_declared_by_its_url_is_downloaded_from_it_under_the_name_declared() {
    let declared = ApplicationSource::Uri {
        uri: url("https://example.invalid/latest"),
        installer_file_name: "neovim-setup.exe".to_owned(),
    };

    assert_eq!(
        downloaded_for(declared, &FakeMachine::default()).await,
        vec![InstallerDownload {
            url: url("https://example.invalid/latest"),
            file_name: "neovim-setup.exe".to_owned(),
        }]
    );
}

#[tokio::test]
async fn an_installer_declared_by_its_release_is_the_asset_the_declaration_picks_out() {
    let machine = FakeMachine::default();
    let repository = named_repository("Alice/neovim");
    let asset = |name: &str| ReleaseAsset {
        name: name.to_owned(),
        download_url: url(&format!("https://example.invalid/{name}")),
    };
    machine.publish_release(
        repository.clone(),
        ReleaseReading {
            version: Version::try_from("v0.11.0").expect("a version"),
            assets: vec![asset("neovim.tar.gz"), asset("neovim.msi")],
        },
    );
    let declared = ApplicationSource::GitHubRelease {
        owner: repository.owner,
        repository: repository.repository,
        asset: AssetPattern::EndsWith(".msi".to_owned()),
    };

    assert_eq!(
        downloaded_for(declared, &machine).await,
        vec![InstallerDownload {
            url: url("https://example.invalid/neovim.msi"),
            file_name: "neovim.msi".to_owned(),
        }]
    );
}
