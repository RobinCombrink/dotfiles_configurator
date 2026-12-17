use child_answer::ask;
use child_answer::git_environment::unredirected;
use seeding::Seeding;
use seeding::rand::RngExt;
use seeding::rand::seq::IndexedRandom;

use crate::EDITION;
use crate::oracle::Difference;
use crate::seeders::{Fixture, package_with};

const CASES: usize = 96;

const NAMES: [&str; 4] = ["x", "y", "gate", ".hidden"];

struct Family {
    table: &'static str,
    automatic: &'static str,
    directory: &'static str,
    content: &'static str,
}

const FAMILIES: [Family; 4] = [
    Family {
        table: "bin",
        automatic: "autobins",
        directory: "src/bin",
        content: "fn main() {}",
    },
    Family {
        table: "example",
        automatic: "autoexamples",
        directory: "examples",
        content: "fn main() {}",
    },
    Family {
        table: "test",
        automatic: "autotests",
        directory: "tests",
        content: "",
    },
    Family {
        table: "bench",
        automatic: "autobenches",
        directory: "benches",
        content: "",
    },
];

struct Drawn {
    files: Vec<(String, String)>,
    keys: String,
    tables: String,
}

impl Drawn {
    fn holding(&mut self, path: String, content: &str) {
        self.files.push((path, content.to_owned()));
    }
}

fn an_automatic_key(seeding: &mut Seeding, key: &str) -> String {
    match seeding.random_range(0..3) {
        0 => String::new(),
        1 => format!("{key} = true\n"),
        _ => format!("{key} = false\n"),
    }
}

fn a_library(seeding: &mut Seeding, drawn: &mut Drawn) {
    drawn.keys.push_str(&an_automatic_key(seeding, "autolib"));
    if seeding.random_bool(0.6) {
        return;
    }
    if seeding.random_bool(0.95) {
        drawn.holding("src/lib.rs".to_owned(), "");
    }
    let declared = match seeding.random_range(0..6) {
        0 => return,
        1 => String::new(),
        2 => "proc-macro = true\n".to_owned(),
        5 => "proc-macro = false\ncrate-type = [\"cdylib\", \"rlib\"]\n".to_owned(),
        3 => format!(
            "crate-type = [\"{}\"]\n",
            *["rlib", "lib", "cdylib"]
                .choose(seeding)
                .expect("a crate type")
        ),
        _ => {
            drawn.holding("src/core.rs".to_owned(), "");
            "path = \"src/core.rs\"\n".to_owned()
        }
    };
    drawn.tables.push_str(&format!("\n[lib]\n{declared}"));
}

fn a_build_script(seeding: &mut Seeding, drawn: &mut Drawn) {
    if seeding.random_bool(0.5) {
        drawn.holding("build.rs".to_owned(), "fn main() {}");
    }
    match seeding.random_range(0..4) {
        0 => {}
        1 => drawn.keys.push_str("build = false\n"),
        2 => {
            drawn.holding("build.rs".to_owned(), "fn main() {}");
            drawn.keys.push_str("build = \"build.rs\"\n");
        }
        _ => {
            drawn.holding("tools/generate.rs".to_owned(), "fn main() {}");
            drawn.keys.push_str("build = \"tools/generate.rs\"\n");
        }
    }
}

fn a_family(seeding: &mut Seeding, drawn: &mut Drawn, family: &Family) {
    drawn
        .keys
        .push_str(&an_automatic_key(seeding, family.automatic));
    if family.table == "bin" && seeding.random_bool(0.6) {
        drawn.holding("src/main.rs".to_owned(), family.content);
    }
    let mut found = Vec::new();
    for name in NAMES {
        if seeding.random_bool(0.2) {
            drawn.holding(format!("{}/{name}.rs", family.directory), family.content);
            found.push(name);
        }
        if seeding.random_bool(0.05) {
            drawn.holding(
                format!("{}/{name}/main.rs", family.directory),
                family.content,
            );
            found.push(name);
        }
    }
    let declared = match seeding.random_range(0..10) {
        0..6 => 0,
        6..9 => 1,
        _ => 2,
    };
    for _ in 0..declared {
        let name = match found.is_empty() || seeding.random_bool(0.1) {
            true => *["x", "y", "z", "gate"].choose(seeding).expect("a name"),
            false => *found.choose(seeding).expect("a name"),
        };
        let path = match seeding.random_bool(0.5) {
            true => String::new(),
            false => {
                let path = format!("{}/declared_{name}.rs", family.directory);
                drawn.holding(path.clone(), family.content);
                format!("path = \"{path}\"\n")
            }
        };
        drawn.tables.push_str(&format!(
            "\n[[{}]]\nname = \"{name}\"\n{path}",
            family.table
        ));
    }
}

fn a_package(seeding: &mut Seeding, name: &str, dependencies: &str) -> Drawn {
    let mut drawn = Drawn {
        files: Vec::new(),
        keys: String::new(),
        tables: dependencies.to_owned(),
    };
    a_library(seeding, &mut drawn);
    a_build_script(seeding, &mut drawn);
    for family in &FAMILIES {
        a_family(seeding, &mut drawn, family);
    }
    drawn.holding(
        "Cargo.toml".to_owned(),
        &package_with(seeding, name, &format!("{}{}", drawn.keys, drawn.tables)),
    );
    drawn
}

fn an_outside_workspace_of_another_edition(fixture: Fixture) -> Fixture {
    fixture
        .package(
            "vendor",
            &format!(
                "[package]\nname = \"vendor\"\nedition = \"2021\"\n\n[workspace]\nmembers = [\"inner\"]\n\n[workspace.package]\nedition = \"{EDITION}\"\n"
            ),
        )
        .package(
            "vendor/inner",
            "[package]\nname = \"inner\"\nedition.workspace = true\n",
        )
}

fn a_workspace(seeding: &mut Seeding) -> Fixture {
    let placed = |directory: &str, drawn: Drawn, fixture: Fixture| {
        drawn
            .files
            .iter()
            .fold(fixture, |fixture, (path, content)| {
                fixture.holding(&format!("{directory}{path}"), content)
            })
    };
    let (fixture, reached) = match seeding.random_bool(0.3) {
        true => (
            an_outside_workspace_of_another_edition(Fixture::new()),
            Some("vendor/inner"),
        ),
        false => (Fixture::new(), None),
    };
    let depending = |climb: &str| match reached {
        Some(reached) => format!("\n[dependencies]\ninner = {{ path = \"{climb}{reached}\" }}\n"),
        None => String::new(),
    };
    match seeding.random_bool(0.5) {
        true => placed("", a_package(seeding, "gate", &depending("")), fixture),
        false => {
            let resolver = match seeding.random_range(0..4) {
                0 => String::new(),
                stated => format!("resolver = \"{stated}\"\n"),
            };
            let fixture = fixture.holding(
                "Cargo.toml",
                &format!(
                    "[workspace]\nmembers = [\"crates/*\"]\nexclude = [\"vendor\"]\n{resolver}"
                ),
            );
            let gate = a_package(seeding, "gate", &depending("../../"));
            let fixture = placed("crates/gate/", gate, fixture);
            placed("crates/keeper/", a_package(seeding, "keeper", ""), fixture)
        }
    }
}

fn a_build_refuses(fixture: &Fixture) -> bool {
    let mut checking = unredirected("cargo");
    checking
        .args([
            "check",
            "--workspace",
            "--all-targets",
            "--offline",
            "--quiet",
        ])
        .current_dir(fixture.path());
    !ask(&mut checking).expect("cargo runs").succeeded()
}

fn manifests_of(fixture: &Fixture) -> String {
    [
        "Cargo.toml",
        "crates/gate/Cargo.toml",
        "crates/keeper/Cargo.toml",
        "vendor/Cargo.toml",
    ]
    .iter()
    .filter_map(
        |path| match std::fs::read_to_string(fixture.path().join(path)) {
            Ok(manifest) => Some(format!("{path}:\n{manifest}")),
            Err(_) => None,
        },
    )
    .collect::<Vec<_>>()
    .join("\n---\n")
}

#[test]
fn every_generated_workspace_loads_as_cargo_reads_it_or_is_refused_as_cargo_refuses_it() {
    let mut seeding = seeding::seeding!();
    for case in 0..CASES {
        let fixture = a_workspace(&mut seeding);

        let differences: Vec<Difference> = fixture
            .differences_from_cargo_at("")
            .into_iter()
            .filter(|difference| {
                !matches!(difference, Difference::RefusedOnlyByModel(_))
                    || !a_build_refuses(&fixture)
            })
            .collect();

        assert_eq!(
            differences,
            [],
            "case {case} of {seeding:?}:\n{}",
            manifests_of(&fixture)
        );
    }
}
