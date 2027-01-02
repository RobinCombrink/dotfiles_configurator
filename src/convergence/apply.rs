use {
    crate::{
        apply_lock::ApplyLock,
        configuration_source::WriteSource,
        confirmation::{Confirm, EnactTheChangeSet, Question, Yes},
        convergence::{
            Blocked, Change, ChangeSet, DriftReason, HeldReason, Lane, Obstacle, SourceReadings,
            Unfetched,
            build_stage::{self, BuiltMembers},
            clones_fetched::ClonesFetched,
            converge::{Download, Fetched, converge},
            plan,
            withdrawal::{UndecidedRemoval, Withdrawal, Withdrawn, withdraw},
        },
        currency::{self, SelfReplacement},
        desired_state::{ChangeSetResource, DesiredState, ResolvedWorkspace, SourceTree},
        ending::Convergence,
        handover::Handover,
        machine::{
            Answered, Batched, ElevatedBatch, ElevatedOutcome, ElevatedWork, Elevation, Placement,
            PrivilegeRefusal, ReadMachine, WriteMachine,
            build_reading::BuiltMember,
            clone_fetching::{FETCHES_SHARE, FetchLimit},
        },
        prerequisite::{
            EstateUnread, SignInCheck, SignInStandings, SigningIn, UnassessedSignIn, UnsignedIn,
        },
        reporting::{Closing, Entry, EntryOutcome, RunReport, StillStanding},
    },
    anyhow::{Context, anyhow},
    clock::{Clock, Deadline, SystemClock},
    configuration::{Identity, Migration, Notice, Resource, ResourceKind, Version, path_folding},
    estates::Account,
    futures::future,
    std::{
        collections::{BTreeMap, BTreeSet},
        fmt::{self, Display},
        path::Path,
    },
};

#[derive(Debug)]
pub enum FailureReason {
    Error(anyhow::Error),
    Refused(PrivilegeRefusal),
}

#[derive(Debug)]
pub struct Failure {
    pub resource: ChangeSetResource,
    pub reason: FailureReason,
}

#[derive(Debug)]
pub struct Held {
    pub resource: ChangeSetResource,
    pub reason: HeldReason,
}

#[derive(Debug, Default)]
pub struct WorkDone {
    pub converged: Vec<ChangeSetResource>,
    pub failed: Vec<Failure>,
    pub held: Vec<Held>,
    pub removed: Vec<Withdrawal>,
    pub notices: Vec<Notice>,
    pub migrated: Vec<Migration>,
    pub unsigned: Vec<UnsignedIn>,
    pub unassessed: Vec<UnassessedSignIn>,
    pub estate_unread: Option<EstateUnread>,
    pub passes: usize,
}

#[derive(Debug)]
pub struct LeftStanding {
    pub blocked: Vec<Blocked>,
    pub uncloned: Vec<ResolvedWorkspace>,
    pub unfetched: Vec<Unfetched>,
    pub unverified: Vec<Change>,
    pub unremoved: Vec<Withdrawal>,
    pub undecided: Vec<UndecidedRemoval>,
}

#[derive(Debug)]
pub struct ApplyOutcome {
    pub work: WorkDone,
    pub left: LeftStanding,
}

impl WorkDone {
    fn left_nothing_undone(&self) -> bool {
        self.failed.is_empty()
            && self.held.is_empty()
            && self.unsigned.is_empty()
            && self.unassessed.is_empty()
            && self.estate_unread.is_none()
    }

    fn checked(&mut self, standings: SignInStandings) {
        (self.unassessed, self.estate_unread) = match standings {
            SignInStandings::Checked { unassessed, .. } => (unassessed, None),
            SignInStandings::Unchecked(unread) => (Vec::new(), Some(unread)),
        };
    }

    fn closing(&self) -> Closing {
        Closing {
            converged: self.converged.len(),
            failed: self.failed.len()
                + self.unsigned.len()
                + self.unassessed.len()
                + usize::from(self.estate_unread.is_some()),
            held: self.held.len(),
            removed: self.removed.len(),
            migrated: self.migrated.iter().map(ToString::to_string).collect(),
            notices: self
                .notices
                .iter()
                .map(ToString::to_string)
                .chain(self.unsigned.iter().map(ToString::to_string))
                .chain(self.unassessed.iter().map(ToString::to_string))
                .chain(self.estate_unread.iter().map(ToString::to_string))
                .collect(),
            passes: self.passes,
            left_standing: None,
        }
    }
}

impl LeftStanding {
    fn is_empty(&self) -> bool {
        self.blocked.is_empty()
            && self.uncloned.is_empty()
            && self.unverified.is_empty()
            && self.unremoved.is_empty()
            && self.undecided.is_empty()
    }

    fn still_standing(&self) -> StillStanding {
        StillStanding {
            blocked: self
                .blocked
                .iter()
                .map(|blocked| (blocked.resource.entry(), blocked.impediment.to_string()))
                .collect(),
            uncloned: self.uncloned.iter().map(ToString::to_string).collect(),
            unfetched: self.unfetched.iter().map(ToString::to_string).collect(),
            undecided: self.undecided.iter().map(ToString::to_string).collect(),
            did_not_take: self
                .unverified
                .iter()
                .map(|change| {
                    (
                        change.entry(),
                        format!("converged, but still {}", change.reason),
                    )
                })
                .collect(),
        }
    }
}

impl ApplyOutcome {
    pub fn convergence(&self) -> Convergence {
        match self.work.left_nothing_undone() && self.left.is_empty() {
            true => Convergence::Converged,
            false => Convergence::Unconverged,
        }
    }

    fn closing(&self) -> Closing {
        let work = self.work.closing();
        Closing {
            failed: work.failed + self.left.unremoved.len(),
            left_standing: Some(self.left.still_standing()),
            ..work
        }
    }
}

#[derive(Debug)]
pub enum Enactment {
    Enacted(Box<ApplyOutcome>),
    Declined(StayedChanged),
    ReplacedItself {
        work: Box<WorkDone>,
        handover: Handover,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum Unplanned {
    #[error("Nothing was applied")]
    BeforeAnyChange {
        #[source]
        cause: anyhow::Error,
    },
    #[error("{cause:#}")]
    AfterWork {
        work: Box<WorkDone>,
        cause: anyhow::Error,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StayedChanged {
    pub signed_in: Vec<Account>,
    pub fetched_any_clone: bool,
}

impl Display for StayedChanged {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let fetched = self
            .fetched_any_clone
            .then(|| "The workspace clones were fetched".to_owned());
        let kept = (!self.signed_in.is_empty()).then(|| {
            let accounts: Vec<String> = self.signed_in.iter().map(ToString::to_string).collect();
            format!("The sign-in of {} stays in gh", accounts.join(", "))
        });
        let changed: Vec<String> = fetched.into_iter().chain(kept).collect();
        match changed.is_empty() {
            true => write!(formatter, "Nothing on this machine was changed."),
            false => write!(
                formatter,
                "{}; nothing else on this machine was changed.",
                changed.join(". ")
            ),
        }
    }
}

fn confirmed_by(
    operator: &impl Confirm,
    change_set: &ChangeSet,
    report: &RunReport,
    signed_in: &[Account],
    clones: &ClonesFetched,
) -> Result<Yes<EnactTheChangeSet>, StayedChanged> {
    report.propose(change_set);
    EnactTheChangeSet::put_to(operator).ok_or_else(|| {
        let stayed = StayedChanged {
            signed_in: signed_in.to_vec(),
            fetched_any_clone: clones.fetched_any(),
        };
        report.announce(&format!("Declined. {stayed}"));
        stayed
    })
}

async fn planned(
    desired_state: &DesiredState,
    machine: &impl ReadMachine,
    report: &RunReport,
    standings: &SignInStandings,
    clones: &ClonesFetched,
) -> anyhow::Result<(ChangeSet, SourceReadings)> {
    let (change_set, readings) = plan(desired_state, machine, report, standings).await?;
    let change_set = ChangeSet {
        unfetched: clones.unfetched().to_vec(),
        ..change_set
    };
    Ok((change_set, readings))
}

// ADR 0004, ADR 0013, ADR 0056
pub async fn apply(
    _alone: &ApplyLock,
    desired_state: &DesiredState,
    machine: &(impl WriteMachine + WriteSource),
    report: &RunReport,
    operator: &impl Confirm,
    sign_ins: &SigningIn,
    self_replacement: &SelfReplacement,
) -> anyhow::Result<Enactment> {
    {
        let _doing = report.doing("removing the binaries earlier runs replaced");
        machine.sweep_superseded_images();
    }

    let clones = ClonesFetched::from_their_remotes(
        &desired_state.workspaces,
        machine,
        report,
        FetchLimit::of_this_machine(),
        Deadline::after(SystemClock.instant(), FETCHES_SHARE),
    )
    .await;

    let first_check = SignInCheck::made_on(machine);
    let first_standings = first_check.standings();
    let (first_change_set, first_readings) =
        planned(desired_state, machine, report, &first_standings, &clones)
            .await
            .map_err(|cause| Unplanned::BeforeAnyChange { cause })?;

    let mut confirmed = None;
    if first_change_set.would_enact_something() {
        match confirmed_by(operator, &first_change_set, report, &[], &clones) {
            Ok(yes) => confirmed = Some(yes),
            Err(stayed) => return Ok(Enactment::Declined(stayed)),
        }
    }

    let mut work = WorkDone {
        migrated: desired_state.migrations.clone(),
        ..WorkDone::default()
    };
    let mut signed_in: Vec<Account> = Vec::new();
    let mut signed_in_or_tried: BTreeSet<Account> = BTreeSet::new();
    let mut handled: BTreeSet<Handled> = BTreeSet::new();
    let mut attempted_withdrawals: BTreeSet<Withdrawal> = BTreeSet::new();

    for migration in &desired_state.migrations {
        let _doing = report.doing(format!("rewriting {migration}"));
        machine.rewrite(migration)?;
    }

    let mut first_check = Some(first_check);
    let mut first_planned = Some((first_change_set, first_readings));
    let change_set = loop {
        let mut check = match first_check.take() {
            Some(check) => check,
            None => SignInCheck::made_on(machine),
        };
        let sign_ins_of_this_pass = sign_ins
            .converged_in_pass(
                machine,
                &mut check,
                &mut signed_in_or_tried,
                &mut |announcement| report.announce(&announcement.to_string()),
            )
            .await;
        work.unsigned.extend(sign_ins_of_this_pass.unsigned);
        signed_in.extend(sign_ins_of_this_pass.signed_in);
        let standings = check.standings();
        work.checked(standings.clone());
        let (change_set, readings) = match (first_planned.take(), standings == first_standings) {
            (Some(already_planned), true) => already_planned,
            _ => match planned(desired_state, machine, report, &standings, &clones).await {
                Ok(planned) => planned,
                Err(cause) => {
                    work.notices
                        .extend(notice_of_an_environment_change(&work.converged));
                    report.conclude(work.closing());
                    return Err(Unplanned::AfterWork {
                        work: Box::new(work),
                        cause,
                    }
                    .into());
                }
            },
        };
        work.passes += 1;
        let yes = match confirmed.take() {
            Some(yes) => yes,
            None if change_set.would_enact_something() => {
                match confirmed_by(operator, &change_set, report, &signed_in, &clones) {
                    Ok(yes) => yes,
                    Err(stayed) => return Ok(Enactment::Declined(stayed)),
                }
            }
            None => break change_set,
        };

        let pass = attempt(
            &change_set,
            &readings,
            machine,
            report,
            &handled,
            &attempted_withdrawals,
            self_replacement,
        )
        .await;
        report.note(&format!(
            "pass {} converged {} resource(s)",
            work.passes,
            pass.converged.len()
        ));

        let productive = !pass.converged.is_empty() || !pass.withdrawn.removed.is_empty();
        attempted_withdrawals.extend(pass.withdrawn.attempted);
        handled.extend(pass.handled);
        work.removed.extend(pass.withdrawn.removed);
        work.converged.extend(pass.converged);
        work.failed.extend(pass.failed);
        work.held.extend(pass.held);

        if pass.replaced_itself {
            work.notices
                .extend(notice_of_an_environment_change(&work.converged));
            report.conclude(work.closing());
            report.announce(&format!(
                "Installed the latest release over {}. The rest of this run belongs to it.",
                currency::this_build()
            ));
            return Ok(Enactment::ReplacedItself {
                work: Box::new(work),
                handover: Handover::from(yes),
            });
        }

        if !productive {
            break change_set;
        }
        confirmed = Some(yes);
    };

    let unverified = change_set
        .changes
        .iter()
        .filter(|change| {
            work.converged.contains(&change.resource) && change.resource.can_be_read_back()
        })
        .cloned()
        .collect();

    work.notices = change_set.notices;
    work.notices
        .extend(notice_of_an_environment_change(&work.converged));

    let outcome = ApplyOutcome {
        work,
        left: LeftStanding {
            blocked: change_set.blocked,
            uncloned: change_set.uncloned,
            unfetched: change_set.unfetched,
            unverified,
            unremoved: change_set.withdrawals,
            undecided: change_set.undecided,
        },
    };
    report.conclude(outcome.closing());
    Ok(Enactment::Enacted(Box::new(outcome)))
}

// ADR 0017
fn notice_of_an_environment_change(converged: &[ChangeSetResource]) -> Option<Notice> {
    let changed = converged
        .iter()
        .any(|resource| resource.kind() == ResourceKind::EnvironmentVariable);

    changed.then_some(Notice::EnvironmentChanged)
}

/// The work a resource performs, which is what makes two declarations of it the same work. A
/// command's work is its arguments and the shell they are run through; the presence check that
/// guards it is not part of it, having already spoken by the time a change exists.
///
/// ```
/// # use {
/// #     configuration::{Command, Resource, Shell},
/// #     dotfiles_configurator::convergence::apply::Invocation,
/// # };
/// let declared = |argument: &str, shell: Shell| {
///     Resource::Command(Command {
///         shell,
///         arguments: vec![argument.to_owned()],
///         presence_check: None,
///     })
/// };
/// assert_eq!(
///     Invocation::from(&declared("refresh-completions", Shell::Bash)),
///     Invocation::from(&declared("refresh-completions", Shell::Bash))
/// );
/// assert_ne!(
///     Invocation::from(&declared("refresh-completions", Shell::Bash)),
///     Invocation::from(&declared("sync-secrets", Shell::Bash))
/// );
/// assert_ne!(
///     Invocation::from(&declared("refresh-completions", Shell::Bash)),
///     Invocation::from(&declared("refresh-completions", Shell::PowerShell))
/// );
/// ```
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
#[repr(transparent)]
pub struct Invocation(String);

impl From<&Resource> for Invocation {
    fn from(resource: &Resource) -> Self {
        match resource {
            Resource::Command(command) => {
                Invocation(format!("{:?} {}", command.shell, command.rendered()))
            }
            resource => Invocation(resource.to_string()),
        }
    }
}

/// What a pass has already accounted for, so that a later pass leaves it alone. A resource that
/// claims an identity is keyed by it; one that claims none — a command, or directory links not yet
/// resolved — is keyed by what it declares, so that two configurations declaring the same one
/// converge it once.
///
/// ```
/// # use {
/// #     configuration::{Command, Identity, Resource, Shell},
/// #     dotfiles_configurator::convergence::apply::{Handled, Invocation},
/// # };
/// let refresh = Resource::Command(Command {
///     shell: Shell::Bash,
///     arguments: vec!["refresh-completions".to_owned()],
///     presence_check: None,
/// });
/// assert_eq!(
///     Handled::Claimed(Identity::MachineManifest),
///     Handled::Claimed(Identity::MachineManifest)
/// );
/// assert_ne!(
///     Handled::Claimed(Identity::MachineManifest),
///     Handled::Unclaimable(Invocation::from(&refresh))
/// );
/// ```
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Handled {
    Claimed(Identity),
    Unclaimable(Invocation),
}

impl Handled {
    pub fn of(resource: &ChangeSetResource, home_directory: &Path) -> Self {
        let resource = match resource {
            ChangeSetResource::Declared(resource) => resource,
            ChangeSetResource::Member(member) => return Handled::Claimed(member.identity()),
            #[cfg(target_family = "windows")]
            ChangeSetResource::CargoBinariesFirst => {
                return Handled::Claimed(Identity::CargoBinariesFirst);
            }
        };
        match resource.identity(home_directory) {
            Some(identity) => Handled::Claimed(identity),
            None => Handled::Unclaimable(Invocation::from(resource.declared())),
        }
    }
}

#[derive(Debug)]
enum Attempted {
    Converged,
    Held(HeldReason),
    Failed(FailureReason),
}

// ADR 0042
#[derive(Debug)]
enum Reached {
    Attempted(Attempted),
    AwaitingElevation(ElevatedWork),
}

#[derive(Debug, Default)]
struct Pass {
    converged: Vec<ChangeSetResource>,
    failed: Vec<Failure>,
    held: Vec<Held>,
    handled: BTreeSet<Handled>,
    withdrawn: Withdrawn,
    replaced_itself: bool,
}

#[derive(Debug)]
struct Settled<'change, Outcome = Attempted> {
    position: usize,
    change: &'change Change,
    attempted: Outcome,
}

impl<'change> Settled<'change, Reached> {
    fn deepened(&self) -> Option<&'change Path> {
        match (&self.attempted, &self.change.reason) {
            (
                Reached::Attempted(Attempted::Converged),
                DriftReason::ShallowClone { clone_directory },
            ) => Some(clone_directory),
            _ => None,
        }
    }
}

impl Pass {
    fn of(
        mut settled: Vec<Settled<'_>>,
        handled: BTreeSet<Handled>,
        replaced_itself: bool,
    ) -> Self {
        settled.sort_by_key(|settled| settled.position);

        let mut pass = Pass {
            handled,
            replaced_itself,
            ..Pass::default()
        };
        for Settled {
            change, attempted, ..
        } in settled
        {
            let resource = change.resource.clone();
            match attempted {
                Attempted::Converged => pass.converged.push(resource),
                Attempted::Held(reason) => pass.held.push(Held { resource, reason }),
                Attempted::Failed(reason) => pass.failed.push(Failure { resource, reason }),
            }
        }
        pass
    }
}

#[derive(Debug)]
enum Prepared {
    Nothing,
    Fetched(Fetched),
    Built {
        built: BuiltMember,
        workspace: SourceTree,
    },
}

#[derive(Debug)]
struct Work<'change> {
    position: usize,
    change: &'change Change,
    prepared: Prepared,
}

impl<'change> Work<'change> {
    fn change(&self) -> &'change Change {
        self.change
    }

    fn built_among(self, built: &mut BuiltMembers) -> Self {
        let ChangeSetResource::Member(member) = &self.change.resource else {
            return self;
        };
        match built.remove(&(member.clone_directory(), member.crate_name().clone())) {
            Some(built) => Work {
                prepared: Prepared::Built {
                    built,
                    workspace: member.workspace().source().clone(),
                },
                ..self
            },
            None => self,
        }
    }

    async fn run(
        self,
        readings: &SourceReadings,
        machine: &impl WriteMachine,
        report: &RunReport,
    ) -> Settled<'change, Reached> {
        let Work {
            position,
            change,
            prepared,
        } = self;
        let attempted = match prepared {
            Prepared::Nothing => converge_one(change, readings, machine, report).await,
            Prepared::Fetched(fetched) => install_fetched(change, fetched, machine, report).await,
            Prepared::Built { built, workspace } => {
                place_built(change, &built, &workspace, machine, report).await
            }
        };

        Settled {
            position,
            change,
            attempted,
        }
    }
}

async fn attempt(
    change_set: &ChangeSet,
    readings: &SourceReadings,
    machine: &impl WriteMachine,
    report: &RunReport,
    handled: &BTreeSet<Handled>,
    attempted_withdrawals: &BTreeSet<Withdrawal>,
    self_replacement: &SelfReplacement,
) -> Pass {
    let mut claimed: BTreeSet<Handled> = BTreeSet::new();
    let pending: Vec<(usize, &Change)> = change_set
        .changes
        .iter()
        .enumerate()
        .filter(|(_, change)| {
            let key = Handled::of(&change.resource, machine.home_directory());
            !handled.contains(&key) && claimed.insert(key)
        })
        .collect();
    let mut settled: Vec<Settled<Reached>> = Vec::new();
    for (position, change) in in_lane(&pending, Lane::Replacement) {
        let attempted = match refusal_to_replace_again(change, self_replacement) {
            Some(refusal) => {
                Reached::Attempted(failed(change, &change.entry(), refusal.into(), report))
            }
            None => converge_one(change, readings, machine, report).await,
        };
        let replaced_itself = match attempted {
            Reached::Attempted(Attempted::Converged) => true,
            Reached::Attempted(Attempted::Held(_) | Attempted::Failed(_))
            | Reached::AwaitingElevation(_) => false,
        };
        settled.push(Settled {
            position,
            change,
            attempted,
        });
        if replaced_itself {
            let settled = settled_with_elevation(settled, machine, report).await;
            return Pass::of(settled, claimed, true);
        }
    }

    for (position, change) in in_lane(&pending, Lane::Repositories) {
        settled.push(Settled {
            position,
            change,
            attempted: converge_one(change, readings, machine, report).await,
        });
    }
    let deepened: BTreeSet<String> = settled
        .iter()
        .filter_map(Settled::deepened)
        .map(path_folding::comparable)
        .collect();
    let was_deepened =
        |directory: &Path| -> bool { deepened.contains(&path_folding::comparable(directory)) };
    let (awaiting_the_next_pass, pending): (Vec<_>, Vec<_>) =
        pending
            .into_iter()
            .partition(|(_, change)| match &change.resource {
                ChangeSetResource::Member(member) => was_deepened(&member.clone_directory()),
                _ => false,
            });
    for (_, change) in awaiting_the_next_pass {
        claimed.remove(&Handled::of(&change.resource, machine.home_directory()));
    }

    let (mut fetched, failed_downloads) =
        fetch_ahead_of_the_lanes(&pending, readings, machine, report).await;
    settled.extend(failed_downloads);
    let mut work_in = |lane: Lane| -> Vec<Work> {
        in_lane(&pending, lane)
            .filter_map(|(position, change)| match change.download() {
                None => Some(Work {
                    position,
                    change,
                    prepared: Prepared::Nothing,
                }),
                Some(_) => fetched.remove(&position).map(|fetched| Work {
                    position,
                    change,
                    prepared: Prepared::Fetched(fetched),
                }),
            })
            .collect()
    };
    let (cargo, install, uv, dotnet, dart, fvm, instant) = (
        work_in(Lane::Cargo),
        work_in(Lane::Install),
        work_in(Lane::Uv),
        work_in(Lane::Dotnet),
        work_in(Lane::Dart),
        work_in(Lane::Fvm),
        work_in(Lane::Instant),
    );

    let withdrawals_in = |lane: Lane| -> Vec<&Withdrawal> {
        change_set
            .withdrawals
            .iter()
            .filter(|withdrawal| withdrawal.lane() == lane)
            .filter(|withdrawal| !attempted_withdrawals.contains(withdrawal))
            .filter(|withdrawal| match withdrawal {
                Withdrawal::Remove { workspace, .. } => !was_deepened(workspace.directory()),
                Withdrawal::Untrack { .. }
                | Withdrawal::Unlink { .. }
                | Withdrawal::UnlinkUnmarked { .. } => true,
            })
            .collect()
    };

    let ((cargo, uninstalled), install, uv, dotnet, dart, fvm, (instant, unlinked)) = tokio::join!(
        cargo_lane(
            cargo,
            withdrawals_in(Lane::Cargo),
            readings,
            machine,
            report
        ),
        install_lane(install, readings, machine, report),
        in_order(uv, readings, machine, report),
        in_order(dotnet, readings, machine, report),
        in_order(dart, readings, machine, report),
        in_order(fvm, readings, machine, report),
        instant_lane(
            instant,
            withdrawals_in(Lane::Instant),
            readings,
            machine,
            report
        ),
    );
    let withdrawn = uninstalled.and(unlinked);
    settled.extend(
        cargo
            .into_iter()
            .chain(install)
            .chain(uv)
            .chain(dotnet)
            .chain(dart)
            .chain(fvm)
            .chain(instant),
    );

    for (position, change) in in_lane(&pending, Lane::Commands) {
        settled.push(Settled {
            position,
            change,
            attempted: converge_one(change, readings, machine, report).await,
        });
    }

    let settled = settled_with_elevation(settled, machine, report).await;
    Pass {
        withdrawn,
        ..Pass::of(settled, claimed, false)
    }
}

fn in_lane<'change>(
    pending: &[(usize, &'change Change)],
    lane: Lane,
) -> impl Iterator<Item = (usize, &'change Change)> {
    pending
        .iter()
        .copied()
        .filter(move |(_, change)| Lane::of(&change.resource) == lane)
}

// ADR 0042
async fn settled_with_elevation<'change>(
    reached: Vec<Settled<'change, Reached>>,
    machine: &impl WriteMachine,
    report: &RunReport,
) -> Vec<Settled<'change>> {
    let mut settled = Vec::new();
    let mut entries = Vec::new();
    for Settled {
        position,
        change,
        attempted,
    } in reached
    {
        match attempted {
            Reached::Attempted(attempted) => settled.push(Settled {
                position,
                change,
                attempted,
            }),
            Reached::AwaitingElevation(work) => entries.push(Batched {
                work,
                carried: (position, change),
            }),
        }
    }
    if entries.is_empty() {
        return settled;
    }

    let batch = ElevatedBatch { entries };
    let elevation = {
        let _doing = report.doing(format!(
            "asking for elevation to settle {} refused resource(s)",
            batch.entries.len()
        ));
        machine.run_elevated(&batch).await
    };

    for ((position, change), outcome) in elevated_outcomes(&batch, elevation) {
        settled.push(Settled {
            position,
            change,
            attempted: conclude(change, &change.entry(), outcome, report),
        });
    }
    settled
}

fn elevated_outcomes<Asker: Copy>(
    batch: &ElevatedBatch<Asker>,
    elevation: anyhow::Result<Elevation<Asker>>,
) -> Vec<(Asker, anyhow::Result<Placement<Obstacle>>)> {
    let each_answered = |answer: &dyn Fn() -> anyhow::Result<Placement<Obstacle>>| {
        batch
            .entries
            .iter()
            .map(|asked| (asked.carried, answer()))
            .collect()
    };
    match elevation {
        Ok(Elevation::Performed(answered)) => answered
            .into_iter()
            .map(|Answered { asker, outcome }| match outcome {
                ElevatedOutcome::Converged => (asker, Ok(Placement::Placed)),
                ElevatedOutcome::Failed { reason } => (asker, Err(anyhow!(reason))),
            })
            .collect(),
        Ok(Elevation::Declined) => each_answered(&|| {
            Ok(Placement::Stopped(Obstacle::Held(
                HeldReason::ElevationDeclined,
            )))
        }),
        Err(error) => {
            each_answered(&|| Err(anyhow!("the elevated batch could not be run: {error:#}")))
        }
    }
}

async fn fetch_ahead_of_the_lanes<'change>(
    pending: &[(usize, &'change Change)],
    readings: &SourceReadings,
    machine: &impl WriteMachine,
    report: &RunReport,
) -> (BTreeMap<usize, Fetched>, Vec<Settled<'change, Reached>>) {
    let fetching = pending
        .iter()
        .filter(|(_, change)| Lane::of(&change.resource) != Lane::Replacement)
        .filter_map(|&(position, change)| {
            let download = change.download()?;
            Some(async move {
                let entry = change.entry();
                let fetched = report
                    .converging(&entry, download.fetched(machine, readings))
                    .await;
                (position, change, entry, fetched)
            })
        });

    let mut ready = BTreeMap::new();
    let mut failed = Vec::new();
    for (position, change, entry, fetched) in future::join_all(fetching).await {
        match fetched {
            Ok(fetched) => {
                report.awaiting_its_lane(&entry);
                ready.insert(position, fetched);
            }
            Err(error) => failed.push(Settled {
                position,
                change,
                attempted: Reached::Attempted(conclude(change, &entry, Err(error), report)),
            }),
        }
    }
    (ready, failed)
}

impl ChangeSetResource {
    fn entry(&self) -> Entry {
        Entry::resource(Lane::of(self), self.kind(), self.name())
    }
}

impl Change {
    fn entry(&self) -> Entry {
        self.resource.entry()
    }

    fn download(&self) -> Option<Download<'_>> {
        match &self.resource {
            ChangeSetResource::Declared(resource) => Download::of(resource.declared()),
            ChangeSetResource::Member(_) => None,
            #[cfg(target_family = "windows")]
            ChangeSetResource::CargoBinariesFirst => None,
        }
    }
}

async fn in_order<'change>(
    work: Vec<Work<'change>>,
    readings: &SourceReadings,
    machine: &impl WriteMachine,
    report: &RunReport,
) -> Vec<Settled<'change, Reached>> {
    let mut settled = Vec::new();
    for item in work {
        settled.push(item.run(readings, machine, report).await);
    }
    settled
}

// ADR 0046, ADR 0060
async fn cargo_lane<'change>(
    work: Vec<Work<'change>>,
    withdrawals: Vec<&Withdrawal>,
    readings: &SourceReadings,
    machine: &impl WriteMachine,
    report: &RunReport,
) -> (Vec<Settled<'change, Reached>>, Withdrawn) {
    let mut built = build_stage::build(
        &build_stage::workspace_builds(work.iter().map(Work::change), readings),
        readings.declared_clones(),
        machine,
        report,
    )
    .await;
    let work = work
        .into_iter()
        .map(|item| item.built_among(&mut built))
        .collect();

    let settled = in_order(work, readings, machine, report).await;
    (settled, withdraw(withdrawals, machine, report).await)
}

// ADR 0005
async fn instant_lane<'change>(
    work: Vec<Work<'change>>,
    withdrawals: Vec<&Withdrawal>,
    readings: &SourceReadings,
    machine: &impl WriteMachine,
    report: &RunReport,
) -> (Vec<Settled<'change, Reached>>, Withdrawn) {
    let settled = in_order(work, readings, machine, report).await;
    (settled, withdraw(withdrawals, machine, report).await)
}

async fn install_lane<'change>(
    work: Vec<Work<'change>>,
    readings: &SourceReadings,
    machine: &impl WriteMachine,
    report: &RunReport,
) -> Vec<Settled<'change, Reached>> {
    let (installers, winget): (Vec<Work>, Vec<Work>) =
        work.into_iter().partition(|item| match item.prepared {
            Prepared::Fetched(_) => true,
            Prepared::Nothing | Prepared::Built { .. } => false,
        });

    if !winget.is_empty() {
        update_winget_sources(machine, report).await;
    }
    let mut settled = future::join_all(
        winget
            .into_iter()
            .map(|item| item.run(readings, machine, report)),
    )
    .await;
    settled.extend(in_order(installers, readings, machine, report).await);
    settled
}

async fn update_winget_sources(machine: &impl WriteMachine, report: &RunReport) {
    let entry = Entry::winget_sources();
    let updated = report
        .converging(&entry, machine.update_winget_sources())
        .await;
    let Err(error) = updated else {
        report.entry_finished(&entry, EntryOutcome::Converged);
        return;
    };

    let reason = format!(
        "winget's sources could not be updated, so each install reads the sources winget already \
         holds: {error:#}"
    );
    report.note(&reason);
    report.entry_finished(&entry, EntryOutcome::Failed { reason });
}

fn refusal_to_replace_again(
    change: &Change,
    self_replacement: &SelfReplacement,
) -> Option<AlreadyTookOver> {
    let SelfReplacement::Spent { replaced } = self_replacement else {
        return None;
    };
    if !change.resource.replaces_the_running_build() {
        return None;
    }

    Some(AlreadyTookOver {
        replaced: replaced.clone(),
        reason: change.reason.clone(),
    })
}

#[derive(Debug, thiserror::Error)]
#[error(
    "{} took this run over from {replaced} and still reads as behind its latest release \
     ({reason}). Replacing it a second time in one run could restart it without end.",
    currency::this_build()
)]
pub struct AlreadyTookOver {
    pub replaced: Version,
    pub reason: DriftReason,
}

async fn converge_one(
    change: &Change,
    readings: &SourceReadings,
    machine: &impl WriteMachine,
    report: &RunReport,
) -> Reached {
    let entry = change.entry();
    let outcome = report
        .converging(&entry, Box::pin(converge(change, machine, readings)))
        .await;

    reached(change, &entry, outcome, machine, report)
}

async fn install_fetched(
    change: &Change,
    fetched: Fetched,
    machine: &impl WriteMachine,
    report: &RunReport,
) -> Reached {
    let entry = change.entry();
    let outcome = report
        .resuming(&entry, Box::pin(fetched.installed(machine)))
        .await;

    reached(change, &entry, outcome, machine, report)
}

async fn place_built(
    change: &Change,
    built: &BuiltMember,
    workspace: &SourceTree,
    machine: &impl WriteMachine,
    report: &RunReport,
) -> Reached {
    let entry = change.entry();
    let outcome = report
        .converging(&entry, async {
            machine
                .place_built_member(built)
                .map(Placement::widened)
                .with_context(|| {
                    format!(
                        "{}, built from {workspace}, could not be placed",
                        built.crate_name
                    )
                })
        })
        .await;

    reached(change, &entry, outcome, machine, report)
}

// ADR 0042
fn reached(
    change: &Change,
    entry: &Entry,
    outcome: anyhow::Result<Placement<Obstacle>>,
    machine: &impl ReadMachine,
    report: &RunReport,
) -> Reached {
    match outcome {
        Ok(Placement::Stopped(Obstacle::Refused(refusal))) if !machine.is_elevated() => {
            report.awaiting_elevation(entry, &refusal.to_string());
            Reached::AwaitingElevation(refusal.into_work())
        }
        outcome => Reached::Attempted(conclude(change, entry, outcome, report)),
    }
}

fn conclude(
    change: &Change,
    entry: &Entry,
    outcome: anyhow::Result<Placement<Obstacle>>,
    report: &RunReport,
) -> Attempted {
    match outcome {
        Ok(Placement::Placed) => {
            report.converged(&change.resource);
            report.entry_finished(entry, EntryOutcome::Converged);
            Attempted::Converged
        }
        Ok(Placement::Stopped(Obstacle::Held(reason))) => {
            report.note(&format!("HELD {}: {reason}", change.resource));
            report.entry_finished(
                entry,
                EntryOutcome::Held {
                    reason: reason.clone(),
                },
            );
            Attempted::Held(reason)
        }
        Ok(Placement::Stopped(Obstacle::Refused(refusal))) => {
            report.note(&format!("FAILED {}: {refusal}", change.resource));
            report.entry_finished(
                entry,
                EntryOutcome::Refused {
                    refusal: refusal.clone(),
                },
            );
            Attempted::Failed(FailureReason::Refused(refusal))
        }
        Err(error) => failed(change, entry, error, report),
    }
}

fn failed(change: &Change, entry: &Entry, error: anyhow::Error, report: &RunReport) -> Attempted {
    let reason = format!("{error:#}");
    report.note(&format!("FAILED {}: {reason}", change.resource));
    report.entry_finished(entry, EntryOutcome::Failed { reason });
    Attempted::Failed(FailureReason::Error(error))
}

#[cfg(test)]
mod tests;
