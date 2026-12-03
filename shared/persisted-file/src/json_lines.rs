use std::fmt;
use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read as _, Seek, SeekFrom, Write};
use std::path::Path;

use serde::Serialize;

use crate::present;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decoded<T> {
    Record(T),
    WrittenByAnotherVersion(u32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line<T> {
    Record(T),
    PastPadding(T),
    Unreadable(Unreadable),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unreadable {
    pub number: u64,
    pub cause: Cause,
}

impl fmt::Display for Unreadable {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "line {}: {}", self.number, self.cause)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cause {
    NotText(std::str::Utf8Error),
    Undecodable(String),
}

impl fmt::Display for Cause {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Cause::NotText(error) => write!(out, "not UTF-8 text ({error})"),
            Cause::Undecodable(cause) => out.write_str(cause),
        }
    }
}

#[derive(Debug)]
pub enum Refused {
    Unread(io::Error),
    WrittenByAnotherVersion { number: u64, version: u32 },
}

impl fmt::Display for Refused {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refused::Unread(cause) => write!(out, "{cause}"),
            Refused::WrittenByAnotherVersion { number, version } => write!(
                out,
                "line {number} was written in format version {version}, which this build does \
                 not know how to read"
            ),
        }
    }
}

impl From<Refused> for io::Error {
    fn from(refused: Refused) -> Self {
        match refused {
            Refused::Unread(cause) => cause,
            Refused::WrittenByAnotherVersion { .. } => {
                io::Error::new(io::ErrorKind::InvalidData, refused)
            }
        }
    }
}

impl std::error::Error for Refused {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Refused::Unread(cause) => Some(cause),
            Refused::WrittenByAnotherVersion { .. } => None,
        }
    }
}

/// ```
/// use persisted_file::json_lines::{self, Decoded, Line};
///
/// let directory = tempfile::tempdir().expect("a temporary directory");
/// let log = directory.path().join("log.jsonl");
/// std::fs::write(&log, "1\nnot a number\n\0\0 3\n").expect("the log is written");
///
/// let lines: Vec<Line<u32>> = json_lines::lines(&log, |_, text| {
///     text.parse().map(Decoded::Record)
/// })
/// .expect("the log opens")
/// .expect("the log is there")
/// .collect::<Result<_, _>>()
/// .expect("no line refuses the read");
///
/// assert!(matches!(
///     lines.as_slice(),
///     [Line::Record(1), Line::Unreadable(unreadable), Line::PastPadding(3)]
///         if unreadable.number == 2
/// ));
/// ```
pub fn lines<T, E, D>(
    path: &Path,
    decode: D,
) -> io::Result<Option<impl Iterator<Item = Result<Line<T>, Refused>>>>
where
    D: FnMut(u64, &str) -> Result<Decoded<T>, E>,
    E: fmt::Display,
{
    let Some(file) = present(File::open(path))? else {
        return Ok(None);
    };
    Ok(Some(lines_of(BufReader::new(file), decode)))
}

fn lines_of<T, E, D>(
    source: impl BufRead,
    mut decode: D,
) -> impl Iterator<Item = Result<Line<T>, Refused>>
where
    D: FnMut(u64, &str) -> Result<Decoded<T>, E>,
    E: fmt::Display,
{
    source
        .split(b'\n')
        .zip(1..)
        .filter_map(move |(raw, number)| match raw {
            Ok(raw) => line_of(number, raw, &mut decode),
            Err(unread) => Some(Err(Refused::Unread(unread))),
        })
}

fn line_of<T, E: fmt::Display>(
    number: u64,
    raw: Vec<u8>,
    decode: &mut impl FnMut(u64, &str) -> Result<Decoded<T>, E>,
) -> Option<Result<Line<T>, Refused>> {
    let text = match String::from_utf8(raw) {
        Ok(text) => text,
        Err(not_text) => {
            return Some(Ok(Line::Unreadable(Unreadable {
                number,
                cause: Cause::NotText(not_text.utf8_error()),
            })));
        }
    };
    let trimmed = text.trim_end();
    let unpadded = trimmed
        .trim_start_matches(|character: char| character == '\0' || character.is_whitespace());
    if unpadded.is_empty() {
        return None;
    }
    let past_padding = trimmed[..trimmed.len() - unpadded.len()].contains('\0');
    Some(match decode(number, unpadded) {
        Ok(Decoded::Record(record)) if past_padding => Ok(Line::PastPadding(record)),
        Ok(Decoded::Record(record)) => Ok(Line::Record(record)),
        Ok(Decoded::WrittenByAnotherVersion(version)) => {
            Err(Refused::WrittenByAnotherVersion { number, version })
        }
        Err(cause) => Ok(Line::Unreadable(Unreadable {
            number,
            cause: Cause::Undecodable(cause.to_string()),
        })),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Read<T> {
    pub records: Vec<T>,
    pub unreadable: Vec<Unreadable>,
}

impl<T> Default for Read<T> {
    fn default() -> Self {
        Self {
            records: Vec::new(),
            unreadable: Vec::new(),
        }
    }
}

/// ```
/// use persisted_file::json_lines::{self, Decoded};
///
/// let directory = tempfile::tempdir().expect("a temporary directory");
/// let log = directory.path().join("log.jsonl");
///
/// let never_written = json_lines::read(&log, |_, text| text.parse::<u32>().map(Decoded::Record));
/// assert!(matches!(never_written, Ok(None)));
///
/// std::fs::write(&log, "1\ntorn\n2\n").expect("the log is written");
/// let read = json_lines::read(&log, |_, text| text.parse::<u32>().map(Decoded::Record))
///     .expect("no line refuses the read")
///     .expect("the log is there");
///
/// assert_eq!(read.records, [1, 2]);
/// assert_eq!(read.unreadable[0].number, 2);
/// ```
pub fn read<T, E, D>(path: &Path, decode: D) -> Result<Option<Read<T>>, Refused>
where
    D: FnMut(u64, &str) -> Result<Decoded<T>, E>,
    E: fmt::Display,
{
    let Some(lines) = lines(path, decode).map_err(Refused::Unread)? else {
        return Ok(None);
    };
    Read::folded(lines).map(Some)
}

impl<T> Read<T> {
    fn folded(mut lines: impl Iterator<Item = Result<Line<T>, Refused>>) -> Result<Self, Refused> {
        lines.try_fold(Self::default(), |mut read, line| {
            match line? {
                Line::Record(record) | Line::PastPadding(record) => read.records.push(record),
                Line::Unreadable(unreadable) => read.unreadable.push(unreadable),
            }
            Ok(read)
        })
    }
}

#[derive(Debug)]
pub enum AppendRefused {
    Unserializable(serde_json::Error),
    Unwritten(io::Error),
}

impl fmt::Display for AppendRefused {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AppendRefused::Unserializable(cause) => write!(out, "{cause}"),
            AppendRefused::Unwritten(cause) => write!(out, "{cause}"),
        }
    }
}

impl std::error::Error for AppendRefused {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            AppendRefused::Unserializable(cause) => Some(cause),
            AppendRefused::Unwritten(cause) => Some(cause),
        }
    }
}

impl From<AppendRefused> for io::Error {
    fn from(refused: AppendRefused) -> Self {
        match refused {
            AppendRefused::Unserializable(cause) => io::Error::other(cause),
            AppendRefused::Unwritten(cause) => cause,
        }
    }
}

/// ```
/// use persisted_file::json_lines;
///
/// let directory = tempfile::tempdir().expect("a temporary directory");
/// let log = directory.path().join("logs").join("log.jsonl");
///
/// json_lines::append(&log, &[1, 2]).expect("the records are appended");
/// json_lines::append(&log, &[3]).expect("the record is appended");
///
/// assert_eq!(std::fs::read_to_string(&log).expect("the log"), "1\n2\n3\n");
/// ```
pub fn append<R: Serialize>(path: &Path, records: &[R]) -> Result<(), AppendRefused> {
    let Some(written) = rendered(records).map_err(AppendRefused::Unserializable)? else {
        return Ok(());
    };
    appended(path, written).map_err(AppendRefused::Unwritten)
}

fn rendered<R: Serialize>(records: &[R]) -> serde_json::Result<Option<String>> {
    if records.is_empty() {
        return Ok(None);
    }
    let mut written = String::new();
    for record in records {
        written.push_str(&serde_json::to_string(record)?);
        written.push('\n');
    }
    Ok(Some(written))
}

fn appended(path: &Path, mut written: String) -> io::Result<()> {
    if let Some(directory) = path.parent() {
        std::fs::create_dir_all(directory)?;
    }
    let mut file = OpenOptions::new()
        .create(true)
        .read(true)
        .append(true)
        .open(path)?;
    if ends_unterminated(last_byte(&mut file)?) {
        written.insert(0, '\n');
    }
    file.write_all(written.as_bytes())
}

fn last_byte(file: &mut File) -> io::Result<Option<u8>> {
    if file.metadata()?.len() == 0 {
        return Ok(None);
    }
    file.seek(SeekFrom::End(-1))?;
    let mut last = [0_u8];
    file.read_exact(&mut last)?;
    Ok(Some(last[0]))
}

fn ends_unterminated(last: Option<u8>) -> bool {
    last.is_some_and(|last| last != b'\n')
}

#[cfg(test)]
mod tests;
