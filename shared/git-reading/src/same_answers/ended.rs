use std::ffi::OsString;
use std::io::{self, Write};
use std::path::Path;

use super::{Comparison, NotCompared, compared};

const AGREED: u8 = 0;
const DIFFERED: u8 = 1;
const NOT_COMPARED: u8 = 2;

#[derive(Debug)]
pub enum Ended {
    Compared(Comparison),
    NotCompared(NotCompared),
    Misused,
}

impl Ended {
    pub fn after(arguments: impl IntoIterator<Item = OsString>) -> Self {
        let mut arguments = arguments.into_iter();
        let (Some(repository), None) = (arguments.next(), arguments.next()) else {
            return Ended::Misused;
        };
        match compared(Path::new(&repository)) {
            Ok(comparison) => Ended::Compared(comparison),
            Err(error) => Ended::NotCompared(error),
        }
    }

    pub fn told(&self, output: &mut impl Write, complaints: &mut impl Write) -> io::Result<u8> {
        match self {
            Ended::Compared(comparison) => {
                write!(output, "{comparison}")?;
                Ok(if comparison.agreed() {
                    AGREED
                } else {
                    DIFFERED
                })
            }
            Ended::NotCompared(error) => {
                writeln!(complaints, "nothing was compared: {error}")?;
                Ok(NOT_COMPARED)
            }
            Ended::Misused => {
                writeln!(complaints, "usage: same-answers <repository>")?;
                Ok(NOT_COMPARED)
            }
        }
    }
}

#[cfg(test)]
mod tests;
