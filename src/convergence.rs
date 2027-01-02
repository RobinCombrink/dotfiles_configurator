use {
    crate::{
        desired_state::{
            ChangeSetResource, DesiredState, Precedence, ResolvedResource, ResolvedWorkspace,
        },
        github::told_with_causes,
        machine::{
            clone_fetching::FetchFailure, dart_reading::DartDrift, fvm_reading::FlutterDrift,
        },
        reporting::RunReport,
    },
    apply::Handled,
    assess::{ServerDifference, WantedVersion},
    attribution::{Decided, DeclaredClone, UnreadClone, decided, unclaimed_binaries},
    cargo_listing::InstalledFrom,
    configuration::{
        AnsweringCandidate, CrateVersion, DotnetToolVersion, GitHubRepository, LinkSource,
        Migration, Notice, PresenceCheck, Requirement, Resource, Symlink, UvToolVersion,
        VariableValue, Version, WingetVersion,
    },
    member_currency::{BinaryDrift, SearchPathFinding},
    std::{collections::BTreeSet, fmt::Display, path::PathBuf},
};

pub mod apply;
pub mod assess;
pub mod attribution;
mod build_stage;
pub mod cargo_listing;
pub mod clones_fetched;
pub mod converge;
pub mod lane;
pub mod marked_folders;
pub mod member_currency;
mod obstacle;
pub mod resolve;
pub mod source_reading;
pub mod withdrawal;

pub use {
    apply::{ApplyOutcome, Enactment, LeftStanding, WorkDone},
    assess::{SourceReadings, assess},
    converge::install_release,
    lane::Lane,
    obstacle::{HeldReason, Obstacle},
    resolve::{Resolution, resolve},
    source_reading::{ReadSource, SourceReading, UnreadableReason},
    withdrawal::{UndecidedRemoval, Withdrawal, dangling_links},
};

#[derive(Debug, Clone)]
pub enum Assessment {
    Converged,
    // ADR 0032
    Found(Finding),
    Drifted(DriftReason),
    Unassessable(Impediment),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Finding {
    AnsweredBy(AnsweringCandidate),
    OnSearchPath(Vec<SearchPathFinding>),
}

impl Display for Finding {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Finding::AnsweredBy(candidate) => Display::fmt(candidate, formatter),
            Finding::OnSearchPath(findings) => write_joined(formatter, findings),
        }
    }
}

fn write_joined(
    formatter: &mut std::fmt::Formatter<'_>,
    items: &[impl Display],
) -> std::fmt::Result {
    for (position, item) in items.iter().enumerate() {
        if position > 0 {
            formatter.write_str("; ")?;
        }
        Display::fmt(item, formatter)?;
    }
    Ok(())
}

#[derive(Debug, Clone)]
pub enum Impediment {
    // ADR 0004
    Absent(Requirement),
    ActualStateUnreadable(UnreadableReason),
}

impl Display for Impediment {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Impediment::Absent(requirement) => Display::fmt(requirement, formatter),
            Impediment::ActualStateUnreadable(reason) => Display::fmt(reason, formatter),
        }
    }
}

#[derive(Debug, Clone)]
pub enum DriftReason {
    NoClone {
        clone_directory: PathBuf,
    },
    ShallowClone {
        clone_directory: PathBuf,
    },
    NotInstalled {
        presence_check: PresenceCheck,
    },
    NotYetDone {
        presence_check: PresenceCheck,
    },
    NoPresenceCheck,
    ReleaseNotInstalled {
        installed_path: PathBuf,
        repository: GitHubRepository,
        released: Version,
    },
    BehindRelease {
        installed: Version,
        repository: GitHubRepository,
        released: Version,
    },
    WingetHoldsNothing,
    WingetOffersNewer {
        installed: String,
        offered: WingetVersion,
    },
    WingetAtAnotherVersion {
        installed: String,
        declared: WingetVersion,
    },
    UvHoldsNothing,
    UvAtAnotherVersion {
        installed: UvToolVersion,
        declared: UvToolVersion,
    },
    UvBehindNewest {
        installed: UvToolVersion,
        newest: UvToolVersion,
    },
    DotnetHoldsNothing,
    DotnetAtAnotherVersion {
        installed: DotnetToolVersion,
        declared: DotnetToolVersion,
    },
    DotnetBehindNewest {
        installed: DotnetToolVersion,
        newest: DotnetToolVersion,
    },
    CargoHoldsNothing,
    CargoAtAnotherVersion {
        installed: CrateVersion,
        wanted: WantedVersion,
    },
    CargoInstalledFrom(InstalledFrom),
    Dart(DartDrift),
    Flutter(FlutterDrift),
    VariableSetTo(VariableValue),
    VariableNeverExpanded(VariableValue),
    VariableUnset,
    NotOnSearchPath {
        directory: PathBuf,
    },
    #[cfg(target_family = "windows")]
    NotFirstOnSearchPath {
        directory: PathBuf,
    },
    NotALink {
        link_path: PathBuf,
    },
    LinkMissing {
        link_path: PathBuf,
    },
    LinksElsewhere {
        target: PathBuf,
        source_path: PathBuf,
    },
    NoManifest,
    ManifestDiffers,
    NoSuchServer,
    Server(ServerDifference),
    OwnCopies {
        installs: Vec<BinaryDrift>,
        on_search_path: Vec<SearchPathFinding>,
    },
}

impl Display for DriftReason {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DriftReason::NoClone { clone_directory } => {
                write!(formatter, "{} holds no clone", clone_directory.display())
            }
            DriftReason::ShallowClone { clone_directory } => write!(
                formatter,
                "{} holds a shallow clone rather than the whole history",
                clone_directory.display()
            ),
            DriftReason::NotInstalled { presence_check } => {
                write!(formatter, "not installed — {presence_check}")
            }
            DriftReason::NotYetDone { presence_check } => {
                write!(formatter, "not yet done — {presence_check}")
            }
            DriftReason::NoPresenceCheck => {
                formatter.write_str("declares no presence check, so it runs every time")
            }
            DriftReason::ReleaseNotInstalled {
                installed_path,
                repository,
                released,
            } => write!(
                formatter,
                "not installed — nothing at {}, and the latest release of {repository} is \
                 {released}",
                installed_path.display()
            ),
            DriftReason::BehindRelease {
                installed,
                repository,
                released,
            } => write!(
                formatter,
                "{installed} is installed, and the latest release of {repository} is {released}"
            ),
            DriftReason::WingetHoldsNothing => {
                formatter.write_str("winget reports it as not installed")
            }
            DriftReason::WingetOffersNewer { installed, offered } => {
                write!(
                    formatter,
                    "{installed} is installed, and winget offers {offered}"
                )
            }
            DriftReason::WingetAtAnotherVersion {
                installed,
                declared,
            } => write!(
                formatter,
                "{installed} is installed, and the version declared is {declared}"
            ),
            DriftReason::UvHoldsNothing => formatter.write_str("uv has not installed it"),
            DriftReason::UvAtAnotherVersion {
                installed,
                declared,
            } => write!(
                formatter,
                "{installed} is installed, and the version declared is {declared}"
            ),
            DriftReason::UvBehindNewest { installed, newest } => write!(
                formatter,
                "{installed} is installed, and the newest version that resolves is {newest}"
            ),
            DriftReason::DotnetHoldsNothing => {
                formatter.write_str("dotnet has not installed it as a global tool")
            }
            DriftReason::DotnetAtAnotherVersion {
                installed,
                declared,
            } => write!(
                formatter,
                "{installed} is installed, and the version declared is {declared}"
            ),
            DriftReason::DotnetBehindNewest { installed, newest } => write!(
                formatter,
                "{installed} is installed, and the newest version NuGet publishes is {newest}"
            ),
            DriftReason::CargoHoldsNothing => formatter.write_str("cargo has not installed it"),
            DriftReason::CargoAtAnotherVersion { installed, wanted } => {
                write!(formatter, "{installed} is installed, and {wanted}")
            }
            DriftReason::CargoInstalledFrom(installed_from) => {
                write!(formatter, "installed from {installed_from}")
            }
            DriftReason::Dart(drift) => Display::fmt(drift, formatter),
            DriftReason::Flutter(drift) => Display::fmt(drift, formatter),
            DriftReason::VariableSetTo(value) => write!(formatter, "is set to {value}"),
            DriftReason::VariableNeverExpanded(value) => write!(
                formatter,
                "is stored as plain text, so Windows never expands {value}"
            ),
            DriftReason::VariableUnset => formatter.write_str("is not set"),
            DriftReason::NotOnSearchPath { directory } => {
                write!(formatter, "{} is not on it", directory.display())
            }
            #[cfg(target_family = "windows")]
            DriftReason::NotFirstOnSearchPath { directory } => {
                write!(
                    formatter,
                    "{} comes after another entry",
                    directory.display()
                )
            }
            DriftReason::NotALink { link_path } => {
                write!(formatter, "{} is not a link", link_path.display())
            }
            DriftReason::LinkMissing { link_path } => {
                write!(formatter, "{} is missing", link_path.display())
            }
            DriftReason::LinksElsewhere {
                target,
                source_path,
            } => write!(
                formatter,
                "links to {} instead of {}",
                target.display(),
                source_path.display()
            ),
            DriftReason::NoManifest => formatter.write_str("the machine holds no manifest"),
            DriftReason::ManifestDiffers => formatter.write_str("the manifest says something else"),
            DriftReason::NoSuchServer => formatter.write_str("claude holds no such server"),
            DriftReason::Server(difference) => Display::fmt(difference, formatter),
            DriftReason::OwnCopies {
                installs,
                on_search_path,
            } => {
                write_joined(formatter, installs)?;
                if !on_search_path.is_empty() {
                    formatter.write_str("; ")?;
                }
                write_joined(formatter, on_search_path)
            }
        }
    }
}

// ADR 0025
pub(crate) fn search_path_directory(
    entry: &configuration::SearchPathEntry,
    resource: &ResolvedResource,
    machine: &impl crate::machine::ReadMachine,
) -> Option<std::path::PathBuf> {
    match &entry.directory {
        configuration::SearchPathDirectory::ToolBinaries => Some(machine.binaries_directory()),
        configuration::SearchPathDirectory::Prerequisites => Some(
            crate::prerequisite::prerequisites_within(machine.home_directory()),
        ),
        configuration::SearchPathDirectory::Repository { repository, path } => resource
            .clone_directory(repository)
            .map(|clone_directory| clone_directory.join(path)),
        configuration::SearchPathDirectory::Home { path } => {
            Some(machine.resolve_against_home(path))
        }
    }
}

pub(crate) fn symlink_location(
    symlink: &Symlink,
    resource: &ResolvedResource,
    machine: &impl crate::machine::ReadMachine,
) -> Option<(std::path::PathBuf, std::path::PathBuf)> {
    let source_path = match &symlink.source {
        LinkSource::DotfilesRepository(source_path) => resource.files_root()?.join(source_path),
        LinkSource::DeclaredRepository(within) => resource
            .clone_directory(&within.repository)?
            .join(within.path.as_path()),
    };
    Some((
        machine.resolve_against_home(&symlink.link_path),
        source_path,
    ))
}

#[derive(Debug, Clone)]
pub struct Change {
    pub resource: ChangeSetResource,
    pub reason: DriftReason,
}

#[derive(Debug, Clone)]
pub struct Blocked {
    pub resource: ChangeSetResource,
    pub impediment: Impediment,
}

#[derive(Debug, Clone)]
pub struct Unfetched {
    pub workspace: ResolvedWorkspace,
    pub failure: FetchFailure,
}

impl Display for Unfetched {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "{} ({})",
            self.workspace,
            told_with_causes(&self.failure)
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub resource: ChangeSetResource,
    pub finding: Finding,
}

#[derive(Debug, Clone)]
pub struct ChangeSet {
    pub changes: Vec<Change>,
    pub withdrawals: Vec<Withdrawal>,
    pub undecided: Vec<UndecidedRemoval>,
    pub blocked: Vec<Blocked>,
    pub uncloned: Vec<ResolvedWorkspace>,
    pub unfetched: Vec<Unfetched>,
    pub converged: Vec<ChangeSetResource>,
    pub found: Vec<Found>,
    pub notices: Vec<Notice>,
    pub migrations: Vec<Migration>,
}

impl ChangeSet {
    pub fn is_converged(&self) -> bool {
        self.changes.is_empty()
            && self.withdrawals.is_empty()
            && self.undecided.is_empty()
            && self.blocked.is_empty()
            && self.uncloned.is_empty()
    }

    // ADR 0013
    pub fn would_enact_something(&self) -> bool {
        !self.changes.is_empty() || !self.withdrawals.is_empty() || !self.migrations.is_empty()
    }
}

// ADR 0004
// ADR 0010
pub async fn plan(
    desired_state: &DesiredState,
    machine: &impl crate::machine::ReadMachine,
    report: &RunReport,
    sign_ins: &crate::prerequisite::SignInStandings,
) -> anyhow::Result<(ChangeSet, SourceReadings)> {
    let readings = {
        let _doing = report.doing("reading what the machine already has");
        SourceReadings::read_for(desired_state, machine, sign_ins).await
    };
    let Resolution {
        resources,
        uncloned,
    } = resolve(desired_state, &readings, machine.home_directory())?;

    let mut assessed: Vec<(Precedence, usize, ChangeSetResource, Assessment)> = resources
        .iter()
        .enumerate()
        .map(|(position, resource)| {
            let _doing = report.doing(format!("reading {resource}"));
            (
                resource.precedence(),
                position,
                resource.clone(),
                assess(resource, machine, &readings),
            )
        })
        .collect();

    assessed.sort_by_key(|(precedence, position, _, _)| (*precedence, *position));

    let mut changes = Vec::new();
    let mut blocked = Vec::new();
    let mut converged = Vec::new();
    let mut found = Vec::new();
    let mut listed = Vec::new();
    for (_, _, resource, assessment) in assessed {
        let listing = (
            Handled::of(&resource, machine.home_directory()),
            std::mem::discriminant(&assessment),
        );
        if listed.contains(&listing) {
            continue;
        }
        listed.push(listing);

        match assessment {
            Assessment::Converged => converged.push(resource),
            Assessment::Found(finding) => {
                converged.push(resource.clone());
                found.push(Found { resource, finding });
            }
            Assessment::Drifted(reason) => changes.push(Change { resource, reason }),
            Assessment::Unassessable(impediment) => blocked.push(Blocked {
                resource,
                impediment,
            }),
        }
    }

    let mut notices: Vec<Notice> = desired_state
        .notices
        .iter()
        .map(|notice| Notice::Declared(notice.declared().clone()))
        .collect();
    notices.extend(desired_state.announcements.iter().cloned());
    let Decided {
        withdrawals,
        notices: left_behind,
        undecided,
    } = superseded_images(machine)
        .and(planned_withdrawals(desired_state, &readings, machine))
        .and(planned_unlinks(
            desired_state,
            &resources,
            &readings,
            machine,
        ));
    notices.extend(left_behind);

    Ok((
        ChangeSet {
            changes,
            withdrawals,
            undecided,
            blocked,
            uncloned,
            unfetched: Vec::new(),
            converged,
            found,
            notices,
            migrations: desired_state.migrations.clone(),
        },
        readings,
    ))
}

// ADR 0046
fn superseded_images(machine: &impl crate::machine::ReadMachine) -> Decided {
    let mut decided = Decided::default();
    for image in machine.superseded_images() {
        match image {
            Ok(image) => decided.notices.push(Notice::SupersededImage(image)),
            Err(failure) => decided
                .undecided
                .push(UndecidedRemoval::SupersededImagesUnread(failure)),
        }
    }
    decided
}

fn planned_withdrawals(
    desired_state: &DesiredState,
    readings: &SourceReadings,
    machine: &impl crate::machine::ReadMachine,
) -> Decided {
    let listing = match readings.cargo_listing() {
        SourceReading::Read(listing) => listing,
        SourceReading::Unreadable(reason) => {
            return UndecidedRemoval::CargoRecordsUnread(reason.clone()).into();
        }
        SourceReading::NotRequested(_) => return Decided::default(),
    };
    let records = match withdrawal::install_records(listing) {
        Ok(records) => records,
        Err(reason) => return UndecidedRemoval::CargoRecordsUnread(reason).into(),
    };
    let mut clones = Vec::new();
    let mut declared = BTreeSet::new();
    for workspace in &desired_state.workspaces {
        match readings.workspace(&workspace.clone_directory()) {
            Ok(Some(reading)) => {
                declared.extend(
                    reading
                        .members
                        .values()
                        .flat_map(|member| member.binaries.iter().cloned()),
                );
                clones.push(DeclaredClone::Read(workspace.source().clone()));
            }
            Ok(None) => {}
            Err(impediment) => clones.push(DeclaredClone::Unread(UnreadClone {
                clone: workspace.clone_directory(),
                impediment,
            })),
        }
    }

    let repositories: Vec<GitHubRepository> = desired_state
        .workspaces
        .iter()
        .filter_map(|workspace| workspace.source().repository().cloned())
        .collect();
    let mut decided = match unclaimed_binaries(listing, &clones, &declared, machine) {
        Ok(unclaimed) => decided(unclaimed, &declared),
        Err(failure) => UndecidedRemoval::BinariesUnread(failure).into(),
    };
    decided
        .withdrawals
        .extend(withdrawal::untracked(records, &repositories));
    decided
}

// ADR 0005
fn planned_unlinks(
    desired_state: &DesiredState,
    resolved: &[ChangeSetResource],
    readings: &SourceReadings,
    machine: &impl crate::machine::ReadMachine,
) -> Decided {
    let link_path_of = |resource: &ResolvedResource| match resource.declared() {
        Resource::Symlink(symlink) => {
            symlink_location(symlink, resource, machine).map(|(link_path, _)| link_path)
        }
        _ => None,
    };
    let declared_links: Vec<PathBuf> = desired_state
        .resources
        .iter()
        .filter_map(link_path_of)
        .collect();
    let every_link: Vec<PathBuf> = resolved
        .iter()
        .filter_map(|resource| match resource {
            ChangeSetResource::Declared(resource) => link_path_of(resource),
            _ => None,
        })
        .collect();
    let linked_into =
        desired_state
            .resources
            .iter()
            .filter_map(|resource| match resource.declared() {
                Resource::Symlink(Symlink {
                    source: LinkSource::DeclaredRepository(within),
                    ..
                }) => resource.clone_directory(&within.repository),
                _ => None,
            });
    let repositories: BTreeSet<PathBuf> = desired_state
        .files_roots
        .iter()
        .cloned()
        .chain(linked_into)
        .collect();

    let beside_declared_links: BTreeSet<PathBuf> = declared_links
        .iter()
        .filter_map(|link_path| link_path.parent().map(PathBuf::from))
        .collect();

    let dangling = dangling_links(&beside_declared_links, &every_link, &repositories, machine);
    marked_folders::judged_by_marker(dangling, desired_state, &every_link, readings, machine)
}

impl Display for ChangeSet {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for change in &self.changes {
            writeln!(
                formatter,
                "  change  {} ({})",
                change.resource, change.reason
            )?;
        }
        for withdrawal in &self.withdrawals {
            writeln!(formatter, "  remove  {withdrawal}")?;
        }
        for undecided in &self.undecided {
            writeln!(formatter, "  undecided {undecided}")?;
        }
        for blocked in &self.blocked {
            writeln!(
                formatter,
                "  blocked {} ({})",
                blocked.resource, blocked.impediment
            )?;
        }
        for workspace in &self.uncloned {
            writeln!(
                formatter,
                "  uncloned {workspace} (its members are unknown until it is cloned)"
            )?;
        }
        for unfetched in &self.unfetched {
            writeln!(formatter, "  unfetched {unfetched}")?;
        }
        for found in &self.found {
            writeln!(
                formatter,
                "  found   {} ({})",
                found.resource, found.finding
            )?;
        }
        for migration in &self.migrations {
            writeln!(formatter, "  migrate {migration}")?;
        }
        for notice in &self.notices {
            writeln!(formatter, "  notice  {notice}")?;
        }
        write!(
            formatter,
            "\n{} to change, {} to remove, {} undecided, {} blocked, {} uncloned, {} unfetched, \
             {} already converged, {} to migrate",
            self.changes.len(),
            self.withdrawals.len(),
            self.undecided.len(),
            self.blocked.len(),
            self.uncloned.len(),
            self.unfetched.len(),
            self.converged.len(),
            self.migrations.len()
        )
    }
}
