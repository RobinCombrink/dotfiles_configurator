# dotfiles_configurator

Brings a machine into the state a declarative configuration describes — programs present,
dotfiles linked, repositories cloned — by reading what is already true and changing only
what is not.

## Language

### Convergence

**Desired state**:
What the configuration determines should be true of a machine. Usually declared outright; a
resource kind may instead resolve it when the change set is produced, from a source the
configuration names. Never resolved while applying.
_Avoid_: target state, wanted state, spec

**Actual state**:
What is observably true of the machine right now, read from the machine itself rather than
from any record of past runs.
_Avoid_: current state, real state, live state

**Drift**:
A difference between the desired state and the actual state of a single resource.
_Avoid_: delta, divergence, mismatch

**Drift reason**:
Why a resource has drifted. Carries the facts the reading that found the drift held — the paths,
versions and names involved, and what another program printed — and is rendered to text only where
it is shown. Defined by `DriftReason`.

**Impediment**:
Why a resource could not be assessed: something it requires is absent, or its actual state could not
be read. A resource with one is blocked rather than drifted, and the impediment carries facts as a
drift reason does. Defined by `Impediment`.

**Read failure**:
A reading of the machine that could not be completed, carrying the facts the reader that failed
held: the clone, file, program, registry key, repository or crate it was reading, and what a
foreign library or program reported. The cause an impediment carries when a resource's actual
state could not be read. Distinct from **Unreadable**, which is a configuration's own fault.
_Avoid_: unreadable
Defined by `ReadFailure`.

**Member currency**:
Whether a binary a workspace member installed is the one its workspace's tracked commit builds,
judged from the commit the binary reports. Defined by `member-currency`'s `OwnCopy`.
_Avoid_: freshness, up to date

**Member hosts**:
The **hosts** a workspace member is for, as its own Cargo.toml lists them. Defined by `MemberHosts`.
_Avoid_: platforms, targets

**Build profile**:
The cargo profile a workspace's members are built with. Defined by `BuildProfile`.
_Avoid_: mode, build configuration

**Tracking**:
Which remote commit the branch checked out in a clone follows, if any. Defined by `Tracking`.
_Avoid_: upstream status

**Untracked reason**:
Why a clone's checked-out state follows no remote commit. An answer about the clone, never a failure
to read it. Defined by `Why`.
_Avoid_: tracking error

**Presence**:
What a clone holds under a commit's id. Defined by `Presence`.
_Avoid_: existence, resolved

**Object kind**:
What kind of git object an id names where it names no commit. Defined by `ObjectKind`.
_Avoid_: object type

**Finding**:
Something an assessment noticed about a converged resource that a person should see, such as which
candidate answered a path check or which other file shadows an installed binary. Not drift, so
nothing is changed for it. Defined by `Finding`.

**Undecided removal**:
A removal that could be neither planned nor ruled out, because a reading it rests on failed. Carries
that failure. Distinct from a blocked resource, which a configuration declares. Defined by
`UndecidedRemoval`.
_Avoid_: blocked removal, skipped removal

**Change set**:
The ordered set of changes that would close every drift. Produced by comparing desired
against actual, and inspectable without being enacted.
_Avoid_: plan, diff, execution plan

**Apply**:
To enact a change set. An apply that finds no drift changes nothing.
_Avoid_: execute, run, provision

**Apply lock**:
A machine-wide lock an apply holds for its whole run. An apply that finds another holding it is
refused and changes nothing.
_Avoid_: mutex, pid file, run lock

**Confirmation**:
A question put to a person before this program changes anything: whether to enact the change set
it has just shown, and — where a configuration cannot be read until this build is replaced —
whether to obtain that newer build. Each is put once, and a change set that would enact nothing is
put to nobody. Later passes converge what became ready once earlier changes landed and are not put
again. `--yes` answers every one of them in advance, which suppresses the questions and never the
change set.
_Avoid_: prompt, approval, consent, acknowledgement

**Declined**:
Describes a run stopped at its confirmation, which has read the machine and changed none of it. A
run refused for want of anyone to ask ends the same way, without reading anything at all. Neither
is converged and neither failed, so both carry an exit status that is neither.
_Avoid_: aborted, cancelled, rejected

**Converged**:
Describes a machine with no drift. Applying to a converged machine is a no-op, which is what
makes repeated runs safe. Convergence is additive: it makes declared things true and never
makes undeclared things false, so withdrawing a declaration ends the tool's interest in a
resource rather than undoing it.
_Avoid_: in sync, up to date, provisioned

**Displace**:
To move a running image aside so that its name is free to be written, leaving whatever holds it
running on the moved file. The alternative to stopping that process, which this program never does.
_Avoid_: evict, rename aside, unlock, replace

**Replace**:
To free a name another system holds and then claim it for what a configuration declares, where that
system offers no way to do both at once. Unlike displacing, what held the name is destroyed rather
than moved aside, so a replacement whose claim is refused leaves the name holding nothing, which
the result names rather than hides.
_Avoid_: displace, swap, overwrite, re-register

**Held**:
Describes a resource that could not converge for want of something only a person can release: the
machine is executing the file it must replace and displacing that file was refused as well, or the
elevation it needed was declined. Neither blocked, where something is missing rather than in use,
nor failed, which is a fault rather than an obstruction. A held resource leaves the machine
unconverged, and carries which of these held it.
_Avoid_: locked, busy, in use, pinned

**Elevated batch**:
The entries a pass was refused for want of elevation or a privilege, run together at the end of
that pass by one elevated relaunch of the configurator, so that the pass asks for elevation at most
once. Each is a link, an installer, or a directory put first on the Machine PATH. Defined by
`ElevatedWork`.
_Avoid_: sudo, admin run, UAC batch

### Resources

**Resource**:
The unit a change set is composed of. Defined by `Resource`.
_Avoid_: item, entry, task, step

**Resolved**:
Describes a resource the configuration named through a source rather than individually,
discovered by reading that source when the change set is produced. Once the set is complete, a
resolved resource is indistinguishable from a declared one.
_Avoid_: generated, derived, implicit, expanded

**Origin**:
Which configuration a resource came from, carried by the resource itself: where its files and its
clones live, and the directory a read of GitHub is asked from. Never handled as a value of its own — a resource answers
the questions its origin decides, so no resource can be read against another configuration's.
_Avoid_: settings, provenance, scope, context

**Resource kind**:
The category a resource belongs to, which determines how its actual state is read. Symlink,
directory links, repository, application, package, environment variable, registration, notice, and
command.
_Avoid_: type, category, variant

**Application**:
A program on the machine. How it arrives is a shape of the application rather than a setting on
it, and the shape determines how its actual state is read: an installer is read through a
presence check, a released binary through the version it reports.
_Avoid_: program, app, software, tool

**Installer**:
The shape of an application that is downloaded and run, and whose presence the machine cannot be
asked about directly.
_Avoid_: setup, package, executable

**Released binary**:
The shape of an application that is an executable inside a release archive, installed under the
name it carries inside that archive. Its desired state is the version of the latest release and
its actual state is the version the installed binary reports, so it is the one application shape
that can be assessed for currency rather than for presence.
_Avoid_: download, artifact, portable app

**Superseded image**:
The file a displacement leaves behind, holding the program that was replaced for as long as
something is still executing it. Not a resource — nothing declares it, and it is deleted when it
can be rather than converged.
_Avoid_: residue, backup, old binary, orphan, tombstone

**Environment variable**:
A resource kind in two shapes. A variable's desired state is its whole value; a search path
entry's desired state is membership of the search path, never the whole of it, because the
machine and other installers write there too.
_Avoid_: env var, setting, PATH entry

**Cargo binaries first**:
The resource no configuration declares, whose desired state is the cargo binaries directory as the
first entry of the Machine PATH.
_Avoid_: search path entry, cargo PATH fix

**Identity**:
The machine fact a resource claims, by which two declarations are recognised as the same
resource. Identical claims collapse to one resource; conflicting claims on one fact are
rejected before any change is enacted, because no machine could satisfy both. A command
claims no fact and so has no identity, which is part of what makes it the last resort. Directory
links have none either, because each link they resolve to claims its own path.
_Avoid_: key, id, name

**Package**:
A resource a package manager owns. Defined by `Package`.
_Avoid_: dependency, library, install

**Flutter SDK package**:
The package standing for the Flutter SDK a machine uses, owned by fvm. Its actual state is where
fvm's default link leads. Defined by `FlutterSdkPackage`.
_Avoid_: flutter clone, vendored SDK

**Flutter version**:
A numbered release of the Flutter SDK, as opposed to a channel, whose name stays while the release
it stands for changes. Defined by `FlutterVersion`.
_Avoid_: channel

**Tool**:
A program a resource kind needs in order to read or converge a resource. A tool's presence is
probed on the machine, never declared, so a tool installed by hand counts exactly as much as
one this tool installed. The same program can be a tool to a resource that needs it and a
package to the resource that installs it — those are different roles, not a contradiction.
_Avoid_: dependency, prerequisite, requirement

**Readiness**:
Whether a resource's tools are present, and therefore whether it can be read or converged yet.
Read from the machine each time rather than inferred from order, so a resource blocked now may
become ready once something else has been applied.
_Avoid_: available, satisfied, unblocked

**Presence check**:
An author-declared test that establishes whether a resource is already in its desired state,
used where the machine cannot be asked directly. Chosen from a fixed set of forms rather than
written as arbitrary shell, so that most checks cannot change the machine they are asking
about.
_Avoid_: guard, precondition, unless, creates

**Candidate**:
One of the locations a path check will accept. The check is satisfied by any candidate and names
the one that answered, so a candidate no machine satisfies is observable rather than silent.
_Avoid_: alternative, fallback, option

**Notice**:
A message for a person, and not a resource. Carries the facts the site that raised it held and
is rendered to text only where it is shown. Defined by `Notice`; the one a configuration writes
down in free text is `DeclaredNotice`.
_Avoid_: reminder, warning, message

**Command**:
An arbitrary shell invocation, and the resource kind of last resort. Deliberately retained as
the place new capabilities first appear: a capability is expressed as a command until enough
instances accumulate to justify promoting it to a resource kind of its own.
_Avoid_: script, hook, action

### Configuration

**Configuration**:
One file declaring part of a desired state, and the machines it is for. Several are read together
and merged. A configuration is self-describing: it says which machines it applies to, so nothing
outside it decides whether it is read.
_Avoid_: manifest, profile, layer, tier

**Configuration name**:
The document a configuration was read out of, as a person is told it when two of them make
conflicting claims: a path for a local source, `owner/repository/file` for one read from GitHub.
Defined by `ConfigurationName`.
_Avoid_: source, file name, path, identifier

**Generation**:
The lowest build of this program that can read a given configuration, stated by the configuration
itself. A build reads its own generation and the one below it, migrating the older shape as it
reads, and refuses anything above or further below. A floor belongs to each document rather than
to the set, so configurations read together may state different ones.
_Avoid_: schema version, format version, revision

**Unreadable**:
Describes a configuration a run could not turn into desired state.
_Avoid_: invalid, broken, corrupt

**Malformed**:
Describes an **unreadable** configuration whose own text is at fault.
_Avoid_: invalid, corrupt

**Too new**:
Describes an **unreadable** configuration whose **generation** is above the build reading it.
_Avoid_: unsupported, newer version

**Too old**:
Describes an **unreadable** configuration whose **generation** the build reading it has outgrown.
_Avoid_: unsupported, outdated, legacy

**Environment failure**:
Describes a configuration source a run could not reach, as opposed to a configuration it reached
and could not read: a GitHub request failing on its authentication or its network or naming nothing, or a local directory or file that cannot be read.
A fault in the machine running the program rather than in any repository or build, so a person
resolves it on that machine, and it is never counted among the unreadable configurations.
_Avoid_: malformed, unreachable configuration, network error

**Migration**:
The rewriting of a configuration from the generation below into the one this build reads. Neither
a change nor a notice, and reported in its own right: it alters a configuration rather than the
machine, and it is something the tool does rather than something it cannot. Written back to a
local source when applied, and announced where the source cannot be written.
_Avoid_: upgrade, conversion, transform

**Label**:
One fact about a machine on one axis: its **machine class** and its **host**. A machine carries
exactly one label per axis, named by an invocation and recorded in the machine manifest. The
platform is not a label; it is read from the operating system.
_Avoid_: tag, attribute, fact, grain

**Selector**:
Which machines a configuration is for, declared by the configuration itself as `applies_to`: for
each axis it names, the label a machine must carry, every axis it leaves out matching any label.
`{}` selects every machine. A run applies every configuration whose selector selects the machine,
with no precedence between them, and refuses only a machine none selects.
_Avoid_: context, environment, mode, tier, scope, everywhere

**Machine class**:
Whose work this machine does, a **label**. It says nothing about where a repository clones: that
follows the estate keying the repository's owner. Defined by `MachineClass`.
_Avoid_: context, machine type, environment, profile

**Host**:
What this machine can do, a **label** beside the class. Defined by `Host`.
_Avoid_: platform, environment, machine type, runner

**Workstation**:
A **host** with a human at it, credentials, and services that outlive a run.
_Avoid_: desktop, laptop, local machine

**Cloud host**:
A **host** that is an ephemeral VM with no human at it, no credentials and no services that outlive
a run, reaching GitHub only through its session's proxy.
_Avoid_: runner, container, remote machine

**Configuration source**:
Where configurations are read from — a local directory, or a directory in a GitHub repository. It
does not decide which configurations apply, which each one's **selector** decides; it does decide
their **files root**.
_Avoid_: config location, provider, backend

**GitHub account**:
The account an estate reaches GitHub as, declared once, in the estate's `estate.json`, and by no
configuration. Not a repository's owner — an owner is an address, and a public repository is read
by any account or by none. Defined by `Account`.
_Avoid_: identity, username, credential, login

**Symlink**:
Owned by the dotfiles repository of the configuration that declares it, or by another repository
that configuration declares, whose clone it links into and waits for. Defined by `Symlink`.
_Avoid_: dotfile, config file, rc file, setting

**Directory links**:
The resource naming a source directory in the dotfiles repository, a link directory and a
**marker**, resolved into one **symlink** for each folder of the source directory that holds the
marker. Defined by `DirectoryLinks`.
_Avoid_: link group, glob, wildcard link

**Marker**:
The path a folder must hold for directory links to link it. Defined by `Marker`.
_Avoid_: filter, pattern

**Dotfiles repository**:
The repository holding the dotfiles a configuration's symlinks link to unless a link names another
repository it declares, which is the repository that configuration was written in. One per
configuration rather than one per machine, so a machine applying configurations from two
repositories links from both.
_Avoid_: config repo, source repo

**Files root**:
The directory a configuration's dotfiles are read from: the clone of its dotfiles repository, or
the checkout it was read out of where its source is a local directory. The second needs no clone,
which is why a symlink waits for one only in the first case.
_Avoid_: source directory, base path, repo root

**Machine manifest**:
The document this program writes for programs it does not own, naming the machine's **labels**,
the **repositories root**, the names of the estates the machine carries, its slots per bank and
the configuration sources the run that wrote it was given. A fact about the machine, which no
configuration can declare. An estate's owners and account are not in it: they are its
`estate.json`'s.
_Avoid_: machine config, machine state, dotconfig

**Slots per bank**:
How many session slots one bank of this machine's screen holds, two or three, recorded in the
machine manifest for the session daemon to read. Declared by exactly one of the configurations a
run applies; two declaring it are refused, and so is a set declaring none.
_Avoid_: bank size, slot count, panes

**Recorded run**:
The **labels** and the configuration sources the run that wrote the machine manifest was given,
carried in the manifest.
_Avoid_: last run, saved arguments, defaults

**Estate**:
A named body of work: its owners and the **GitHub account** that reaches them, both declared only
in its `estate.json`, the same on every machine carrying it. A configuration declares at most one
estate, the one it applies, by its name and the folder of the dotfiles repository holding that
file, which is linked at `.dotconfig/estates/<name>`. The owners of a configuration's workspaces
are among its estate's owners, or the configuration is refused; a workspace of a checkout names no
owner. Each estate is declared by one
configuration, and each owner belongs to one estate. The owner of a repository a configuration only
clones belongs to none unless the file keys it.
_Avoid_: context, organisation, owner, tenant

**Tool directory**:
The directory this program owns on a machine, holding the binaries it installs and the log of
every run. Distinct from the dotfiles repository, which this program reads and does not own.
_Avoid_: home, install directory, data directory

### Credentials

**Credential**:
What reaches GitHub as an account: the account an estate answers with for a **subject**, an
**access** and a directory, and the token gh's keyring holds for that account.
_Avoid_: token (bare), login, auth, secret

**Subject**:
What an access to GitHub is about: an owner, or nothing naming one, which is unowned. A gist is
unowned, and so is a call naming no repository made where no origin names an owner.
_Avoid_: target, resource, repository

**Access**:
Whether an access to GitHub reads or writes.
_Avoid_: permission, scope, mode

**Reach**:
Why a credential's account was chosen: the owner's estate, where an estate keys the subject's
owner, or the directory's estate, where the directory asked from is at or beneath that estate's
root and no estate keys the owner.
_Avoid_: route, routing, mapping

**Repositories root**:
The per-platform directory every estate root sits in, `C:/Repositories` on Windows and
`<home>/Repositories` on Linux, recorded in the machine manifest. A fact about the machine.
_Avoid_: base directory

**Estate root**:
The directory an estate's repositories clone into: the repositories root joined with the estate's
name, derived when asked and never stored. Which estate root a clone lands in is
[ADR 0025](docs/adr/0025-a-resources-location-is-derived-never-declared.md)'s. A directory at or
beneath it reaches an owner in no estate as that estate's account.
_Avoid_: repositories directory, tree, leaf, work root

**Sign-in**:
An estate's account held in gh's keyring, a resource assessed as held, expired or absent and
converged by a person signing in through gh in a browser. Every resource reaching GitHub requires
its estate's sign-in.
_Avoid_: login, authentication, session
