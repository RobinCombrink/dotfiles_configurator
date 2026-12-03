use std::process::{ExitStatus, Output};

use child_answer::Answered;
use child_answer::git_environment::git_command;
use git_names::Commit;
use seeding::Seeding;
use seeding::rand::RngExt;

pub fn word(seeding: &mut Seeding) -> String {
    let length = seeding.random_range(1..=12);
    (0..length)
        .map(|_| char::from(seeding.random_range(b'a'..=b'z')))
        .collect()
}

pub fn commit(seeding: &mut Seeding) -> Commit {
    let spelled: String = (0..40)
        .map(|_| char::from_digit(seeding.random_range(0..16), 16).expect("a hex digit"))
        .collect();
    seeding.accepted(Commit::try_from(spelled))
}

pub fn git_answering(said: &[u8]) -> Answered {
    let mut asked = git_command();
    asked.args(["log", "-1", "--format=%H"]);
    Answered::from_output(
        &asked,
        Output {
            status: ExitStatus::default(),
            stdout: said.to_vec(),
            stderr: Vec::new(),
        },
    )
}
