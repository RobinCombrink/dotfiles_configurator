use {
    anyhow::{Context, Result},
    serde::{Deserialize, Serialize},
    sha2::{Digest, Sha256},
    std::{
        fmt::{self, Display},
        io::{self, Read},
        path::PathBuf,
    },
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ElevatedWork {
    Link {
        link_path: PathBuf,
        target_path: PathBuf,
    },
    Installer {
        installer_path: PathBuf,
        digest: ContentDigest,
    },
    #[cfg(target_family = "windows")]
    MachineSearchPathFront { directory: PathBuf },
}

impl Display for ElevatedWork {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ElevatedWork::Link {
                link_path,
                target_path,
            } => write!(
                formatter,
                "link {} to {}",
                link_path.display(),
                target_path.display()
            ),
            ElevatedWork::Installer { installer_path, .. } => {
                write!(formatter, "run {}", installer_path.display())
            }
            #[cfg(target_family = "windows")]
            ElevatedWork::MachineSearchPathFront { directory } => write!(
                formatter,
                "put {} first on the Machine PATH",
                directory.display()
            ),
        }
    }
}

const PRIVILEGE_NOT_HELD: OsError = OsError(1314);
const ELEVATION_REQUIRED: OsError = OsError(740);
#[cfg(target_family = "windows")]
const ACCESS_DENIED: OsError = OsError(5);

impl ElevatedWork {
    // ADR 0042
    fn error_wanting_elevation(&self) -> OsError {
        match self {
            ElevatedWork::Link { .. } => PRIVILEGE_NOT_HELD,
            ElevatedWork::Installer { .. } => ELEVATION_REQUIRED,
            #[cfg(target_family = "windows")]
            ElevatedWork::MachineSearchPathFront { .. } => ACCESS_DENIED,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContentDigest([u8; 32]);

impl ContentDigest {
    pub fn of(mut contents: impl Read) -> io::Result<Self> {
        let mut hasher = Sha256::new();
        let mut buffer = vec![0; 64 * 1024];
        loop {
            match contents.read(&mut buffer) {
                Ok(0) => return Ok(Self(hasher.finalize().into())),
                Ok(read) => hasher.update(&buffer[..read]),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => return Err(error),
            }
        }
    }
}

impl Display for ContentDigest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("SHA-256 ")?;
        self.0
            .iter()
            .try_for_each(|byte| write!(formatter, "{byte:02x}"))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OsError(pub i32);

impl Display for OsError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        Display::fmt(&io::Error::from_raw_os_error(self.0), formatter)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrivilegeRefusal(ElevatedWork);

impl PrivilegeRefusal {
    pub fn of(work: ElevatedWork, met: OsError) -> Option<Self> {
        (work.error_wanting_elevation() == met).then_some(Self(work))
    }

    pub fn work(&self) -> &ElevatedWork {
        &self.0
    }

    pub fn into_work(self) -> ElevatedWork {
        self.0
    }

    pub fn os_error(&self) -> OsError {
        self.0.error_wanting_elevation()
    }
}

impl Display for PrivilegeRefusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Could not {}: {}", self.work(), self.os_error())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ElevatedBatch<Carried> {
    pub entries: Vec<Batched<Carried>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Batched<Carried> {
    pub work: ElevatedWork,
    pub carried: Carried,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ElevatedOutcome {
    Converged,
    Failed { reason: String },
}

impl Display for ElevatedOutcome {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ElevatedOutcome::Converged => formatter.write_str("converged"),
            ElevatedOutcome::Failed { reason } => write!(formatter, "failed: {reason}"),
        }
    }
}

impl<Asker: Copy> ElevatedBatch<Asker> {
    pub fn without_askers(&self) -> ElevatedBatch<()> {
        ElevatedBatch {
            entries: self
                .entries
                .iter()
                .map(|asked| Batched {
                    work: asked.work.clone(),
                    carried: (),
                })
                .collect(),
        }
    }

    // ADR 0042
    pub fn answered_by(
        &self,
        settled: ElevatedBatch<ElevatedOutcome>,
    ) -> Result<Vec<Answered<Asker>>> {
        let mut unclaimed = settled.entries;
        self.entries
            .iter()
            .map(|asked| {
                let answer = unclaimed
                    .iter()
                    .position(|settled| settled.work == asked.work)
                    .with_context(|| {
                        format!("The elevated batch did not settle: {}", asked.work)
                    })?;
                Ok(Answered {
                    asker: asked.carried,
                    outcome: unclaimed.remove(answer).carried,
                })
            })
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answered<Asker> {
    pub asker: Asker,
    pub outcome: ElevatedOutcome,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Elevation<Asker> {
    Performed(Vec<Answered<Asker>>),
    Declined,
}

#[cfg(test)]
mod tests;
