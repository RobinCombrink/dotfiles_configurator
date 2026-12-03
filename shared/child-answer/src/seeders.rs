use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Output};

use seeding::rand::RngExt;
use seeding::rand::seq::IndexedRandom;
use seeding::{Seeding, a_file_name};

use crate::Answered;

const HEXADECIMAL_DIGITS: &[u8; 16] = b"0123456789abcdef";
const WHITESPACE: [char; 4] = [' ', '\t', '\n', '\r'];

#[cfg(windows)]
const FILESYSTEM_ROOT: &str = r"C:\";
#[cfg(not(windows))]
const FILESYSTEM_ROOT: &str = "/";

pub fn word(seeding: &mut Seeding) -> String {
    let length = seeding.random_range(1..=12);
    (0..length)
        .map(|_| char::from(seeding.random_range(b'a'..=b'z')))
        .collect()
}

pub fn distinct_directories(seeding: &mut Seeding, count: usize) -> Vec<PathBuf> {
    let depth = seeding.random_range(1..=4);
    let parent = (0..depth).fold(PathBuf::from(FILESYSTEM_ROOT), |directory, _| {
        directory.join(a_file_name(seeding))
    });
    (0..count)
        .map(|index| parent.join(format!("{}{index}", a_file_name(seeding))))
        .collect()
}

pub fn extensions(seeding: &mut Seeding, count: usize) -> Vec<OsString> {
    (0..count)
        .map(|index| OsString::from(format!(".{}{index}", word(seeding))))
        .collect()
}

pub fn program(directory: &Path, name: &str, extension: &OsString) -> PathBuf {
    let mut file_name = OsString::from(name);
    file_name.push(extension);
    directory.join(file_name)
}

pub fn files(present: Vec<PathBuf>) -> impl Fn(&Path) -> bool {
    move |asked: &Path| present.iter().any(|file| file == asked)
}

pub fn whitespace(seeding: &mut Seeding) -> String {
    let length = seeding.random_range(1..=6);
    (0..length)
        .map(|_| {
            *WHITESPACE
                .choose(seeding)
                .expect("whitespace to choose from")
        })
        .collect()
}

pub fn invocation(seeding: &mut Seeding) -> Vec<String> {
    let length = seeding.random_range(2..=5);
    (0..length).map(|_| word(seeding)).collect()
}

pub fn non_zero_exit_code(seeding: &mut Seeding) -> i32 {
    seeding.random_range(1..=125)
}

pub fn commit_spelling(seeding: &mut Seeding) -> String {
    (0..40)
        .map(|_| {
            char::from(
                *HEXADECIMAL_DIGITS
                    .choose(seeding)
                    .expect("a digit to choose from"),
            )
        })
        .collect()
}

#[cfg(windows)]
fn exited_with(code: i32) -> ExitStatus {
    use std::os::windows::process::ExitStatusExt;
    ExitStatus::from_raw(code.cast_unsigned())
}

#[cfg(unix)]
fn exited_with(code: i32) -> ExitStatus {
    use std::os::unix::process::ExitStatusExt;
    ExitStatus::from_raw(code << 8)
}

pub fn answered(invocation: &[String], code: i32, said: &[u8], complained: &[u8]) -> Answered {
    let (program, arguments) = invocation
        .split_first()
        .expect("an invocation names its program");
    let mut asked = crate::git_environment::unredirected(program);
    asked.args(arguments);
    Answered::from_output(
        &asked,
        Output {
            stdout: said.to_vec(),
            stderr: complained.to_vec(),
            status: exited_with(code),
        },
    )
}
