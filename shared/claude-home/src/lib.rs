use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

pub const MACHINE_STATE: &str = ".claude";
pub const AGENT_INSTRUCTIONS: &str = "CLAUDE.md";
pub const RULES_DIRECTORY: &str = "rules";
const CARGO_HOME: &str = ".cargo";
const LIVE_SET: &str = "live-set";
const SESSIONS: &str = "sessions";
const PROJECTS: &str = "projects";
const WATERMARKS: &str = "watermarks";
const SKILLS: &str = "skills";
const DOTFILES_PLUGIN: &str = "dotfiles";
const SETTINGS: &str = "settings.json";
const ROSTER: &str = "roster.json";
const SWEEP_LOCK: &str = "sweep.lock";
const PLUGINS: &str = "plugins";
const INSTALLED_PLUGINS: &str = "installed_plugins.json";
const TELEMETRY: &str = "telemetry";
const TOOL_DECISIONS: &str = "tool-decisions.jsonl";
const CHECK_FIRINGS: &str = "check-firings.jsonl";
const GITHUB_WRITES: &str = "github-writes.jsonl";
const GITHUB_PUSHES: &str = "github-pushes";
const LINEAR_WRITES: &str = "linear-writes.jsonl";
const SUB_AGENT_START_MARKS: &str = "sub-agent-start-marks";
const DOCTRINE_SHOWN: &str = "doctrine-shown";
const ISSUE_KEYS_CACHE: &str = "issue-keys-cache.json";
const SIMPLIFICATION_PASSES: &str = "simplification-passes";
const TYPE_AUDITS: &str = "type-audits";
const WORKTREES: &str = "worktrees";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoHome;

impl fmt::Display for NoHome {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(
            "this machine reports no home directory, so there is nowhere for Claude Code to \
             keep the state this reads",
        )
    }
}

impl std::error::Error for NoHome {}

impl From<NoHome> for io::Error {
    fn from(nowhere: NoHome) -> Self {
        io::Error::new(io::ErrorKind::NotFound, nowhere)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaudeHome {
    user: PathBuf,
    root: PathBuf,
}

impl ClaudeHome {
    #[expect(
        clippy::disallowed_methods,
        reason = "claude-home is the one reader of the home directory; every other tool takes it \
                  from here and refuses through NoHome"
    )]
    pub fn on_this_machine() -> Result<Self, NoHome> {
        std::env::home_dir().ok_or(NoHome).map(Self::beneath)
    }

    pub fn beneath(user: impl Into<PathBuf>) -> Self {
        let user = user.into();
        let root = user.join(MACHINE_STATE);
        Self { user, root }
    }

    pub fn user_directory(&self) -> &Path {
        &self.user
    }

    pub fn cargo_home(&self) -> PathBuf {
        self.user.join(CARGO_HOME)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn live_set(&self) -> PathBuf {
        self.root.join(LIVE_SET)
    }

    pub fn sessions(&self) -> PathBuf {
        self.root.join(SESSIONS)
    }

    pub fn projects(&self) -> PathBuf {
        self.root.join(PROJECTS)
    }

    pub fn watermarks(&self) -> PathBuf {
        self.root.join(WATERMARKS)
    }

    pub fn skills(&self) -> PathBuf {
        self.root.join(SKILLS)
    }

    pub fn dotfiles_plugin(&self) -> PathBuf {
        self.skills().join(DOTFILES_PLUGIN)
    }

    pub fn resolved_dotfiles_plugin(&self) -> io::Result<PathBuf> {
        dunce::canonicalize(self.dotfiles_plugin())
    }

    pub fn settings(&self) -> PathBuf {
        self.root.join(SETTINGS)
    }

    pub fn roster(&self) -> PathBuf {
        self.root.join(ROSTER)
    }

    pub fn sweep_lock(&self) -> PathBuf {
        self.root.join(SWEEP_LOCK)
    }

    pub fn installed_plugins(&self) -> PathBuf {
        self.root.join(PLUGINS).join(INSTALLED_PLUGINS)
    }

    pub fn decision_lines(&self) -> PathBuf {
        self.root.join(TELEMETRY).join(TOOL_DECISIONS)
    }

    pub fn check_firings_log(&self) -> PathBuf {
        self.root.join(TELEMETRY).join(CHECK_FIRINGS)
    }

    pub fn github_writes_log(&self) -> PathBuf {
        self.root.join(TELEMETRY).join(GITHUB_WRITES)
    }

    pub fn github_pushes(&self) -> PathBuf {
        self.root.join(TELEMETRY).join(GITHUB_PUSHES)
    }

    pub fn linear_writes_log(&self) -> PathBuf {
        self.root.join(TELEMETRY).join(LINEAR_WRITES)
    }

    pub fn sub_agent_start_marks(&self) -> PathBuf {
        self.root.join(SUB_AGENT_START_MARKS)
    }

    pub fn doctrine_shown(&self) -> PathBuf {
        self.root.join(DOCTRINE_SHOWN)
    }

    pub fn issue_keys_cache(&self) -> PathBuf {
        self.root.join(ISSUE_KEYS_CACHE)
    }

    pub fn simplification_passes(&self) -> PathBuf {
        self.root.join(SIMPLIFICATION_PASSES)
    }

    pub fn type_audits(&self) -> PathBuf {
        self.root.join(TYPE_AUDITS)
    }
}

pub fn worktrees_within_a_checkout() -> PathBuf {
    Path::new(MACHINE_STATE).join(WORKTREES)
}

#[cfg(test)]
mod tests;
