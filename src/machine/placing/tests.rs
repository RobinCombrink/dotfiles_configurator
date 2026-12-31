use {
    super::*,
    crate::machine::{Exited, superseded_name},
    anyhow::bail,
    configuration::{CargoPackage, CargoSource, PackageCurrency, PackageName},
    std::{cell::RefCell, collections::BTreeMap},
};

const OLD_BUILD: &str = "the old build";
const NEW_BUILD: &str = "the new build";

fn said(exited: Exited, standard_error: &str) -> CommandOutput {
    CommandOutput {
        exited,
        standard_output: String::new(),
        standard_error: standard_error.to_owned(),
    }
}

fn succeeded() -> CommandOutput {
    said(Exited::Code(0), "")
}

fn installing_a_crate() -> CargoInstall {
    CargoInstall {
        package: CargoPackage {
            crate_name: PackageName::try_from("toolbox").expect("a package name"),
            source: CargoSource::Registry {
                version: PackageCurrency::Latest,
            },
        },
    }
}

#[derive(Debug, Default)]
struct Images {
    contents: RefCell<BTreeMap<PathBuf, String>>,
    immovable: Vec<PathBuf>,
    unrestorable: Vec<PathBuf>,
}

impl Images {
    fn installed(programs: &[&Path]) -> Self {
        Self {
            contents: RefCell::new(
                programs
                    .iter()
                    .map(|program| (program.to_path_buf(), OLD_BUILD.to_owned()))
                    .collect(),
            ),
            ..Self::default()
        }
    }

    fn moved(&self, from: &Path, to: &Path) -> Result<()> {
        let mut contents = self.contents.borrow_mut();
        let Some(image) = contents.remove(from) else {
            bail!("nothing is at {}", from.display());
        };
        contents.insert(to.to_path_buf(), image);
        Ok(())
    }

    fn at(&self, program: &Path) -> Option<String> {
        self.contents.borrow().get(program).cloned()
    }

    fn cargo_replacing(&self, programs: &[&Path], running: &[&Path]) -> CommandOutput {
        let first_refused = programs
            .iter()
            .find(|program| running.contains(program) && self.at(program).is_some());
        if let Some(refused) = first_refused {
            return said(
                Exited::Code(101),
                &format!(
                    "error: failed to move `staging.exe` to `{}`\n\n\
                     Caused by:\n  Access is denied. (os error 5)\n",
                    refused.display()
                ),
            );
        }
        for program in programs {
            self.contents
                .borrow_mut()
                .insert(program.to_path_buf(), NEW_BUILD.to_owned());
        }
        succeeded()
    }
}

impl RunningImages for Images {
    fn displace(&self, destination: &Path) -> Result<PathBuf, UnmovedProgram> {
        if self.immovable.iter().any(|image| image == destination) {
            return Err(held_open(destination));
        }
        let superseded = superseded_name(destination);
        self.moved(destination, &superseded)
            .map(|()| superseded)
            .map_err(|failure| UnmovedProgram {
                path: destination.to_path_buf(),
                reason: failure.to_string(),
            })
    }

    fn restore(&self, superseded: &Path, destination: &Path) -> Result<()> {
        if self.unrestorable.iter().any(|image| image == destination) {
            bail!("{} cannot be put back", destination.display());
        }
        self.moved(superseded, destination)
    }
}

fn held_open(program: &Path) -> UnmovedProgram {
    UnmovedProgram {
        path: program.to_path_buf(),
        reason: "another program holds it open".to_owned(),
    }
}

fn first() -> &'static Path {
    Path::new("first.exe")
}

fn second() -> &'static Path {
    Path::new("second.exe")
}

fn third() -> &'static Path {
    Path::new("third.exe")
}

fn contents_of_all(images: &Images) -> [Option<String>; 3] {
    [first(), second(), third()].map(|program| images.at(program))
}

fn all_holding(contents: &str) -> [Option<String>; 3] {
    [(); 3].map(|()| Some(contents.to_owned()))
}

#[tokio::test]
async fn a_crate_is_installed_over_every_one_of_its_programs_that_is_running() {
    let programs = [first(), second(), third()];
    let images = Images::installed(&programs);

    let placement = installing_a_crate()
        .placement_over(&images, async || {
            Ok(images.cargo_replacing(&programs, &[first(), third()]))
        })
        .await
        .unwrap();

    assert_eq!(placement, Placement::Placed);
    assert_eq!(contents_of_all(&images), all_holding(NEW_BUILD));
}

#[tokio::test]
async fn every_program_moved_aside_is_put_back_when_the_crate_then_fails_to_install() {
    let programs = [first(), second(), third()];
    let running = [first(), third()];
    let images = Images::installed(&programs);

    let installed = installing_a_crate()
        .placement_over(&images, async || {
            match running.iter().any(|program| images.at(program).is_some()) {
                true => Ok(images.cargo_replacing(&programs, &running)),
                false => Ok(said(
                    Exited::Code(101),
                    "error: could not compile `toolbox`",
                )),
            }
        })
        .await;

    let refusal = format!(
        "{:#}",
        installed.expect_err("cargo never installed the crate")
    );
    assert!(refusal.contains("could not compile"), "{refusal}");
    assert_eq!(contents_of_all(&images), all_holding(OLD_BUILD));
}

#[tokio::test]
async fn a_program_moved_aside_is_put_back_when_cargo_can_no_longer_be_started() {
    let programs = [first(), second(), third()];
    let images = Images::installed(&programs);

    let installed = installing_a_crate()
        .placement_over(&images, async || match images.at(first()) {
            Some(_) => Ok(images.cargo_replacing(&programs, &[first()])),
            None => bail!("cargo is gone"),
        })
        .await;

    assert_eq!(installed.unwrap_err().to_string(), "cargo is gone");
    assert_eq!(contents_of_all(&images), all_holding(OLD_BUILD));
}

#[tokio::test]
async fn a_program_moved_aside_is_put_back_when_another_cannot_be_moved() {
    let programs = [first(), second(), third()];
    let images = Images {
        immovable: vec![third().to_path_buf()],
        ..Images::installed(&programs)
    };

    let placement = installing_a_crate()
        .placement_over(&images, async || {
            Ok(images.cargo_replacing(&programs, &[first(), third()]))
        })
        .await
        .unwrap();

    assert_eq!(placement, Placement::Stopped(held_open(third())));
    assert_eq!(contents_of_all(&images), all_holding(OLD_BUILD));
}

#[tokio::test]
async fn a_program_that_cannot_be_put_back_is_named_beside_the_failure_that_called_for_it() {
    let programs = [first(), second(), third()];
    let images = Images {
        unrestorable: vec![first().to_path_buf()],
        ..Images::installed(&programs)
    };

    let installed = installing_a_crate()
        .placement_over(&images, async || match images.at(first()) {
            Some(_) => Ok(images.cargo_replacing(&programs, &[first()])),
            None => bail!("cargo is gone"),
        })
        .await;

    let told: Vec<String> = installed
        .unwrap_err()
        .chain()
        .map(ToString::to_string)
        .collect();
    assert_eq!(told, ["first.exe cannot be put back", "cargo is gone"]);
}
