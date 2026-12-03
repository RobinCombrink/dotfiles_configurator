use std::convert::Infallible;
use std::env::VarError;
use std::fmt;

use rand::rngs::StdRng;
use rand::{Rng, RngExt, SeedableRng, TryRng};

pub use rand;

const SEED_VARIABLE: &str = "TEST_SEED";

const LIBTEST_MAIN_THREAD: &str = "main";

const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(transparent)]
struct Seed(u64);

pub struct Seeding {
    seed: Seed,
    draws: StdRng,
}

pub enum Refusal {
    Unexplained,
    Explained(String),
}

pub trait Candidate<T> {
    fn into_accepted(self) -> Result<T, Refusal>;
}

impl<T, E: fmt::Debug> Candidate<T> for Result<T, E> {
    fn into_accepted(self) -> Result<T, Refusal> {
        self.map_err(|error| Refusal::Explained(format!("{error:?}")))
    }
}

impl<T> Candidate<T> for Option<T> {
    fn into_accepted(self) -> Result<T, Refusal> {
        self.ok_or(Refusal::Unexplained)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunSeed(Seed);

#[macro_export]
macro_rules! seeding {
    () => {
        $crate::Seeding::for_test(env!("CARGO_PKG_NAME"))
    };
}

#[macro_export]
macro_rules! run_seed {
    () => {
        $crate::RunSeed::for_run(env!("CARGO_PKG_NAME"), env!("CARGO_CRATE_NAME"))
    };
}

impl Seed {
    fn from_variable(variable: Result<String, VarError>) -> Self {
        match variable {
            Ok(written) => match written.parse() {
                Ok(seed) => Self(seed),
                Err(_) => panic!("{SEED_VARIABLE} is `{written}`, which is not a u64 seed"),
            },
            Err(VarError::NotPresent) => Self(rand::random()),
            Err(VarError::NotUnicode(written)) => {
                panic!("{SEED_VARIABLE} is {written:?}, which is not a u64 seed")
            }
        }
    }

    fn from_environment() -> Self {
        Self::from_variable(std::env::var(SEED_VARIABLE))
    }

    fn for_scenario(self, scenario: &str) -> Self {
        Self(fnv_1a(
            self.0.to_le_bytes().iter().chain(scenario.as_bytes()),
        ))
    }
}

fn fnv_1a<'bytes>(bytes: impl IntoIterator<Item = &'bytes u8>) -> u64 {
    bytes.into_iter().fold(FNV_OFFSET_BASIS, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(FNV_PRIME)
    })
}

fn run_rerun_line(seed: Seed, package: &str, target: &str) -> String {
    format!("{SEED_VARIABLE}={seed} cargo test -p {package} --test {target}")
}

impl RunSeed {
    pub fn for_run(package: &str, target: &str) -> Self {
        let seed = Seed::from_environment();
        println!("{}", run_rerun_line(seed, package, target));
        Self(seed)
    }

    pub fn for_scenario(self, scenario: &str) -> Seeding {
        Seeding::from_seed(self.0.for_scenario(scenario))
    }
}

impl fmt::Display for Seed {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

fn test_rerun_line(seed: Seed, package: &str, test: Option<&str>) -> String {
    match test {
        Some(test) => format!("{SEED_VARIABLE}={seed} cargo test -p {package} {test}"),
        None => format!("{SEED_VARIABLE}={seed} cargo test -p {package}"),
    }
}

fn libtest_test_name(thread_name: Option<&str>) -> Option<&str> {
    thread_name.filter(|name| *name != LIBTEST_MAIN_THREAD)
}

impl Seeding {
    pub fn for_test(package: &str) -> Self {
        let seed = Seed::from_environment();
        let thread = std::thread::current();
        println!(
            "{}",
            test_rerun_line(seed, package, libtest_test_name(thread.name()))
        );
        Self::from_seed(seed)
    }

    fn from_seed(seed: Seed) -> Self {
        Self {
            seed,
            draws: StdRng::seed_from_u64(seed.0),
        }
    }

    #[track_caller]
    pub fn accepted<T>(&self, candidate: impl Candidate<T>) -> T {
        match candidate.into_accepted() {
            Ok(accepted) => accepted,
            Err(Refusal::Unexplained) => {
                panic!("seed {} drew a value its constructor refused", self.seed)
            }
            Err(Refusal::Explained(error)) => panic!(
                "seed {} drew a value its constructor refused: {error}",
                self.seed
            ),
        }
    }
}

pub fn a_file_name(seeding: &mut Seeding) -> String {
    let length = seeding.random_range(5..=12);
    letters(seeding, length)
}

pub fn letters(seeding: &mut Seeding, length: usize) -> String {
    (0..length)
        .map(|_| char::from(seeding.random_range(b'a'..=b'z')))
        .collect()
}

impl fmt::Debug for Seeding {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Seeding")
            .field("seed", &self.seed.0)
            .finish_non_exhaustive()
    }
}

impl TryRng for Seeding {
    type Error = Infallible;

    fn try_next_u32(&mut self) -> Result<u32, Infallible> {
        Ok(self.draws.next_u32())
    }

    fn try_next_u64(&mut self) -> Result<u64, Infallible> {
        Ok(self.draws.next_u64())
    }

    fn try_fill_bytes(&mut self, destination: &mut [u8]) -> Result<(), Infallible> {
        self.draws.fill_bytes(destination);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
