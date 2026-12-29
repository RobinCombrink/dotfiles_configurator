use super::*;

fn named(clone_directory: &str) -> CloneName {
    CloneName::of(Path::new(clone_directory)).expect("a clone directory with a name")
}

#[test]
fn every_declared_repository_keeps_its_pair_beside_the_revisions_being_built() {
    let kept = KeptBuilds {
        revisions: BTreeSet::from([Revision::from("2ae2ffff")]),
        declared: BTreeSet::from([named("clones/Alice/dotfiles"), named("clones/Alice/tools")]),
    };

    assert_eq!(
        kept.directories_in(Path::new("build-cache")),
        [
            "2ae2ffff",
            "dotfiles",
            "dotfiles-source",
            "tools",
            "tools-source",
        ]
        .into_iter()
        .map(|name| Path::new("build-cache").join(name))
        .collect()
    );
}

#[test]
fn a_dot_in_a_repositorys_name_stays_in_both_of_its_directories() {
    let name = named("clones/Alice/alice.github.io");

    assert_eq!(
        (
            name.build_directory_in(Path::new("build-cache")),
            name.source_directory_in(Path::new("build-cache")),
        ),
        (
            Path::new("build-cache").join("alice.github.io"),
            Path::new("build-cache").join("alice.github.io-source"),
        )
    );
}
