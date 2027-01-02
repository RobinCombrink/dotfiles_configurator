# dotfiles_configurator

Brings a machine into the state a declarative configuration describes — programs present, dotfiles linked, repositories cloned — by reading what is already true and changing only what is not.

## What it does

Reads declarative JSON configuration files (from a local directory, or from paths in a GitHub repository) that declare the **desired state** of a machine as a set of **resources**. It reads each resource's **actual state** from the machine, compares the two to produce a **change set**, and applies only that. Applying to a machine with no drift changes nothing, which is what makes repeated runs safe.

Resource kinds:
- **Repository** — cloned from GitHub, and left on whatever branch a person checks out in it
- **Application** — installed by downloading and running an installer, from a URL or a GitHub release asset
- **Package** — installed by a package manager (winget, cargo, uv as a tool kept at the newest version that resolves, dotnet as a global tool, dart from a git repository, or fvm for the Flutter SDK, kept at the newest stable release or at one version)
- **Symlink** — a file or directory in the dotfiles repository, or in a repository the same configuration declares, linked into place
- **Directory links** — one link for each folder of a dotfiles directory that holds a marker file, so a folder added there is linked without being declared
- **Registration** — a record this machine holds in another tool's configuration
- **Command** — an arbitrary shell invocation (Bash, PowerShell, Command Prompt, WSL), the escape hatch

Alongside them, **notices** carry messages about things the tool cannot do. They never converge and are reported by every change set.

## Tech Stack

- **Rust** — core language
- **clap** — CLI argument parsing with subcommands
- **octocrab** — GitHub API client for fetching configs and release assets
- **gix** — cloning, fetching and deepening repositories
- **schemars** — JSON Schema generation from Rust types
- **tokio** — async runtime

## Running locally

An apply installs its own GitHub CLI (`gh`) before it reads any configuration source, and asks at a terminal for each estate sign-in the run needs. A run that cannot ask refuses the sign-in and names the account. A plan writes nothing: where `gh` is absent, whatever the source, or the source needs a sign-in, it reports that and stops there.

An owner is reached on GitHub as the account of the estate holding it, and an owner in no estate as the account of the estate the declaring configuration declares, or anonymously where it declares none. Each account's token comes from `gh`, and is asked for at the moment a repository is cloned or a release is read.

A configuration declaring a command or check in the `power_shell` shell requires PowerShell 7 (`pwsh`) on the path, not Windows PowerShell 5.1; one declaring the `bash` shell requires `bash`, and one declaring `wsl` requires `wsl`. Where the program is absent, that entry is planned as blocked rather than failed.

A machine has two labels — its class, `personal` or `work`, and its host, `workstation` or `cloud`. A run names both with `--machine` and `--host` or neither; naming one alone is refused. A plan or an apply naming neither runs with the labels the machine manifest records, and refuses on a machine no apply has recorded. Each configuration declares which machines it is for as a selector on their labels — `{}` for every machine, `{"class": "work"}` for work machines — so where they are read from cannot change which of them apply.

```bash
# Report what would change on a personal machine, without touching it
cargo run -- plan --machine personal --host workstation

# Report what the last apply on this machine would change now
cargo run -- plan

# Apply again what the last apply on this machine ran with
cargo run -- apply

# Read a local directory of configurations instead of the default remote
cargo run -- plan --machine personal --host workstation --source local:config

# Read several sources, merged in the order given
cargo run -- apply --machine work --host cloud --source github:owner/repo/config --source local:config

# Enact without being asked, which a run with no terminal needs
cargo run -- apply --machine personal --host workstation --yes
```

A source is a directory: every `*.dotconfig.json` directly in it is loaded — subdirectories are not descended into — and each one applies only if its selector selects the machine. A run applies every configuration whose selector selects the machine, however many that is, and refuses only a set in which none does. Each repository clones into the root of the estate whose owners include its owner: the repositories root joined with the estate's name. A repository whose owner no estate holds clones into the estate its declaring configuration declares, and a configuration declaring none is refused for it when it loads; a configuration read from a repository whose owner no estate holds is refused the same way. The program's own resources — its own release, the search-path entries for the binaries it installs and the machine manifest — belong to the run rather than to any configuration, so they act as no account; its own release is read without one, even where a configuration also declares a binary released from this repository.

`apply` prints the change set before it enacts anything and asks once whether to proceed. A change set that would enact nothing — no drift, no document to rewrite — prints its summary and asks nothing. The one other question is whether to replace the running build, which is asked only where a configuration states a generation this build cannot read. `--yes` answers both in advance and suppresses the questions, never the change set; a run with no terminal to ask at and no `--yes` is refused before it reads anything, so a prompt can never appear where nothing could answer it.

On Windows, a symlink refused for want of Developer Mode or elevation, and an installer that refuses to start unelevated, are collected rather than failed, and at the end of the pass every collected entry runs in one elevated relaunch of the configurator. That pass asks Windows for elevation once, and `--yes` does not answer the prompt; an apply that is already elevated never relaunches.

`plan` and `apply` exit non-zero when the machine is left unconverged — whether because something drifted, failed, is held open by whatever is executing it, waits on elevation that was declined, or could not be read at all. One apply runs on a machine at a time. An apply that was declined, or refused for want of a terminal or because another is running, changed nothing but the workspace clones a declined one may have fetched, and is neither converged nor failed: it exits 2.

## Design Decisions

Recorded in full under [`docs/adr/`](docs/adr/); the vocabulary is in [`CONTEXT.md`](CONTEXT.md). In short:

- **Configuration is a desired state, applied as a change set** (ADR 0001). Idempotency is not implemented per resource kind — it is what remains when nothing has drifted. The machine is the only source of truth, so there is no state file to lose or to be lied to by.
- **Readiness is observed, not ordered** (ADR 0004). A resource whose tools are absent is unassessable rather than failed, and apply repeats until a pass changes nothing. Kind order survives as a safety property: applications are installed before anything links into their configuration directories.
- **Convergence is additive** (ADR 0005). Withdrawing a declaration ends the tool's interest in a resource; it does not undo it.
- **The configurator updates itself from an origin it carries** (ADR 0019). Its own currency is a resolved resource in every change set that no configuration declares — plan reports it, apply converges it. That is also what lets the generation floor be escaped: a configuration stating a generation above the build cannot be read, so an apply obtains a newer build once and reads again rather than needing a person.
- **Plan cannot change the machine** (ADR 0006). Reading a machine and changing one are separate capabilities, so plan's guarantee is checked by the compiler rather than by review. Presence checks come from a fixed set of forms rather than arbitrary shell.
- **A configuration declares which machines it is for** (ADR 0014). An invocation names the class of machine it is on and nothing else; a directory of configurations composes by what its files declare, so pointing at a local checkout cannot change which of them apply.
- **A resource's location is derived, never declared** ([ADR 0025](docs/adr/0025-a-resources-location-is-derived-never-declared.md)).
- **An origin is a sealed witness, not a field** (ADR 0027). A resource carries the configuration it came from as a value with no accessor, so it can only be observed through the answers that origin produces — its files root, its identity, its requirements — and no resource can be read against another configuration's settings.
- **Every unreadable configuration is reported, and none is applied** (ADR 0009). A run that cannot read every configuration it was given names all of them at once, each with the path within it that failed, and converges nothing — a partial desired state is a different one, not a smaller one.
- **A build reads one generation back and rewrites what it can** (ADR 0026). A document stating the generation below this build is migrated as it is read, and an apply writes the migrated shape back where the source is a local directory. Anything older is refused as too old, which a person resolves by running an intervening build once.
- **The schema is generated from the types.** A test renders [`schema/configuration_schema.json`](schema/configuration_schema.json) from the same types the tool reads configurations with and fails when the committed file differs, so it cannot describe a shape the tool would refuse. Its failure message names how to regenerate the file. The machine manifest it writes is held the same way: [`schema/machine.schema.json`](schema/machine.schema.json) is rendered from `machine-manifest-document`, the library every reader of `machine.json` decodes it through, and `github-owner` holds the owner rule both sides compare estates by.
