use {
    crate::machine::ReadInvocation,
    configuration::FlutterVersion,
    serde::Deserialize,
    std::{
        error::Error,
        fmt::{Display, Formatter},
        path::PathBuf,
        sync::Arc,
    },
};

#[derive(Debug, Clone)]
pub struct FvmReadFailure {
    pub invocation: ReadInvocation,
    pub error: Arc<serde_json::Error>,
}

impl Display for FvmReadFailure {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "the answer of `{} {}` could not be decoded: {}",
            self.invocation.tool(),
            self.invocation.arguments().join(" "),
            self.error
        )
    }
}

impl Error for FvmReadFailure {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(self.error.as_ref())
    }
}

#[derive(Debug, Deserialize)]
struct ReleasesAnswer {
    channels: ReleaseChannels,
}

#[derive(Debug, Deserialize)]
struct ReleaseChannels {
    stable: ChannelRelease,
}

#[derive(Debug, Deserialize)]
struct ChannelRelease {
    version: FlutterVersion,
}

pub fn newest_stable_release(answer: &str) -> Result<FlutterVersion, serde_json::Error> {
    serde_json::from_str(answer).map(|ReleasesAnswer { channels }| channels.stable.version)
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FvmInstallation {
    pub name: String,
    pub directory: PathBuf,
    pub flutter_sdk_version: Option<String>,
    #[serde(rename = "isSetup")]
    pub is_set_up: bool,
}

impl FvmInstallation {
    fn is_of(&self, version: &FlutterVersion) -> bool {
        self.name == version.to_string()
    }
}

impl Display for FvmInstallation {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match &self.flutter_sdk_version {
            Some(held) if *held != self.name => write!(formatter, "{} ({held})", self.name),
            Some(_) | None => formatter.write_str(&self.name),
        }
    }
}

#[derive(Debug, Deserialize)]
struct VersionsAnswer {
    versions: Vec<FvmInstallation>,
}

pub fn installed_versions(answer: &str) -> Result<Vec<FvmInstallation>, serde_json::Error> {
    serde_json::from_str(answer).map(|VersionsAnswer { versions }| versions)
}

#[derive(Debug, Deserialize)]
struct ContextAnswer {
    context: FvmContext,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FvmContext {
    global_cache_link: PathBuf,
}

pub fn default_link(answer: &str) -> Result<PathBuf, serde_json::Error> {
    serde_json::from_str(answer).map(|ContextAnswer { context }| context.global_cache_link)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FlutterInUse {
    Nothing,
    Installation(FvmInstallation),
    Elsewhere(PathBuf),
}

impl Display for FlutterInUse {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            FlutterInUse::Nothing => formatter.write_str("fvm has no global version"),
            FlutterInUse::Installation(installation) if installation.is_set_up => {
                write!(formatter, "{installation} is in use")
            }
            FlutterInUse::Installation(installation) => {
                write!(formatter, "{installation} is in use and not set up")
            }
            FlutterInUse::Elsewhere(target) => write!(
                formatter,
                "fvm's default link leads to {}, where it lists no version",
                target.display()
            ),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WantedFlutter {
    Declared(FlutterVersion),
    NewestStable(FlutterVersion),
}

impl WantedFlutter {
    pub fn version(&self) -> &FlutterVersion {
        match self {
            WantedFlutter::Declared(version) | WantedFlutter::NewestStable(version) => version,
        }
    }

    pub fn drift_of(self, in_use: FlutterInUse) -> Option<FlutterDrift> {
        match &in_use {
            FlutterInUse::Installation(installation)
                if installation.is_of(self.version()) && installation.is_set_up =>
            {
                None
            }
            FlutterInUse::Nothing | FlutterInUse::Installation(_) | FlutterInUse::Elsewhere(_) => {
                Some(FlutterDrift {
                    in_use,
                    wanted: self,
                })
            }
        }
    }
}

impl Display for WantedFlutter {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            WantedFlutter::Declared(version) => {
                write!(formatter, "the version declared is {version}")
            }
            WantedFlutter::NewestStable(version) => {
                write!(formatter, "the newest stable release is {version}")
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlutterDrift {
    pub in_use: FlutterInUse,
    pub wanted: WantedFlutter,
}

impl Display for FlutterDrift {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}, and {}", self.in_use, self.wanted)
    }
}
