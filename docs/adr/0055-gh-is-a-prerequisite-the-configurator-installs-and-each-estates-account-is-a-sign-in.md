---
status: accepted
---

# gh is a prerequisite the configurator installs, and each estate's account is a sign-in resource

gh's keyring is the only credential store
([ADR 0052](0052-an-estate-json-holds-its-owners-and-account-and-estates-choose-every-credential.md)),
so a run needs gh before its first credential, and that credential reads the configuration source.
gh declared as a package in a configuration would be installed only after the configuration was
read, which needs gh.

gh is a prerequisite this program installs itself, before reading any configuration source: the
latest release asset of gh's own repository, read anonymously as this program's self-install reads
its own release ([ADR 0008](0008-the-configurator-installs-itself-from-its-own-release.md)), on
every platform, into `~/.dotconfig/bin`. That directory sits on the search path after cargo's
binaries directory, so a `gh` wrapper installed there stays first. This program always runs its gh
by its absolute path with gh's shared config directory, never the `gh` first on the search path. A
run whose gh cannot be installed reads no source, applies nothing, and reports why.

Each estate's account is a sign-in resource. It is assessed as held, expired or absent, an expired
sign-in told by GitHub answering the keyring's token with 401, and converged through
`gh auth login --web`, whose login is then compared with the account. A login that differs is
reported, left in gh, and asked for again. The same sign-in serves a source that anyone able to read
it may open ([ADR 0054](0054-a-run-reads-its-configuration-source-in-a-phase-of-its-own.md)), which
is satisfied by reading the source instead of by the account's name.

An account is absent only where gh says it holds no token for it. Any other failure of gh, such as a
keyring it cannot open, leaves the account unassessed: the run shows what gh said and asks for no
sign-in, since signing in would not mend it.

The sign-ins are checked once when a run starts and once in each pass, and a pass plans with that
pass's own check. An earlier pass's answer is never reused, since a sign-in can lapse or appear
between passes. Planning is given each account's standing and never the means to reach GitHub as it.
Where a check fails, every resource reaching GitHub is blocked, every other resource converges, and
the run does not end converged.

In each pass after confirmation the sign-ins converge
first, and every resource reaching GitHub requires its estate's sign-in, so a sign-in left
unconverged leaves those resources unmet, as
[ADR 0004](0004-readiness-is-observed-not-ordered.md) reports any unmet requirement, while every
other resource converges.

A sign-in needs a person at a browser. A run asks for one exactly where
[ADR 0013](0013-apply-shows-its-change-set-and-reports-as-it-acts.md)'s asking finds standard input
and standard error both terminals, whether or not `--yes` was passed, since `--yes` answers only the
change set's confirmation; a run that cannot ask refuses a sign-in it would need, naming the
account. Each attempt, a retry included, runs under its own deadline of 10 minutes from the moment
`gh auth login` starts, and passing it abandons the attempt. A plan, which writes nothing, reports
what an apply would do first, installing gh or signing in an account, and stops there when gh is
absent or the source needs a sign-in.

## Considered options

- **gh declared as a package in a configuration.** Rejected for the cycle above.
- **Tokens this program stores itself.** Rejected: a second credential store beside gh's keyring.
- **Sign-ins left to a person to run by hand.** Rejected: nothing would converge them, and a fresh
  machine would fail at its first private read with nothing naming the account it lacks.

## Consequences

- **gh is declared as a package in no configuration**; a copy a package manager installed before
  stays, since convergence is additive ([ADR 0005](0005-convergence-is-additive.md)).
- **An unattended apply converges everything but what needs a missing sign-in**, and names the
  account each unmet resource waits for.
