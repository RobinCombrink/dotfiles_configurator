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

Decisions are recorded in [`docs/adr/`](docs/adr/), and the vocabulary in [`CONTEXT.md`](CONTEXT.md).

## Schemas

The JSON Schemas of a configuration, [`schema/configuration_schema.json`](schema/configuration_schema.json), and of the machine manifest, [`schema/machine.schema.json`](schema/machine.schema.json), are generated from the types and published on `main`. [ADR 0037](docs/adr/0037-a-test-checks-the-committed-schema-and-the-build-never-writes-it.md) records how the configuration's is kept in step with them.
