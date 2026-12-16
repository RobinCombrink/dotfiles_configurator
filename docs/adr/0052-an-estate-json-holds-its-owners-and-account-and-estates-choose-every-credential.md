---
status: accepted
---

# An estate's `estate.json` holds its owners and account, and `Estates` chooses every GitHub credential

Which account reaches an owner on GitHub had several homes on one machine: the account a
configuration declared, a username routed by the directory a repository sits in, the account gh
last made active, an account written into a clone URL, and the owners and account the machine
manifest repeated for each estate. Each home answered for some programs and not for others, so two
programs could reach one owner as two accounts, and a fetch that named no account reached every
owner as whichever account last signed in.

An estate's `estate.json` holds the estate's owners and its account, the same on every machine
carrying the estate, and nothing else declares either. `Estates`, in this repository's `estates`
crate, is built from those files and answers every GitHub credential on the machine through one
call, `Estates::credential_for::<A: Access>(Subject, &Directory)`. git's credential helper, a `gh`
wrapper, a local GitHub service and this program all take their credential from it. The crate
lives here because this program runs before any other tool is installed, and a credential is
needed for its first fetch.

The credential follows the subject, the access and the directory it is asked from:

| Subject | Directory asked from | Read | Write |
| --- | --- | --- | --- |
| An owner in an estate | any | that estate's account | that estate's account |
| An owner in no estate, or unowned | at or beneath an estate root | that estate's account | that estate's account |
| An owner in no estate, or unowned | outside every estate root | anonymous | refused, naming the subject |

An unowned subject names no owner: a gist, or a call naming no repository and run where no origin
names one. The reach, the owner's estate or the directory's estate, travels with the account it
chose, so every credential says why it was given. An estate root is the repositories root joined
with the estate's name, derived when asked and never stored, and no machine class chooses it.

Access is a type, read or write. A read is answered with an account or anonymously, and a write
with an account or a refusal, never the other way round. The account reached, `Reached<A>`, is
the only way to a token: `credential_for`, gh's sign-in and its assessment build it, and nothing
else can. A token reached for a read cannot be handed to a write. Every token is gh's answer to
`gh auth token --user <account>`, so gh's keyring is the only credential store, and nothing chooses
a credential by reading which account gh holds active.

`Owner` and `Account` compare without regard to case, as GitHub compares them, and each is one type
across every program calling the crate.

## Considered options

- **A local service as the only holder of tokens.** Rejected: the service has to be running before
  the first fetch, and on a fresh machine that fetch is this program's.
- **Git Credential Manager under generated per-owner git configuration.** Rejected: it is a second
  credential store beside gh's keyring, and git matches credential configuration against URLs
  case-sensitively where GitHub's owners are not.
- **An owner outside every estate reached as gh's active account.** Rejected: the active account is
  whichever signed in last, so the answer would follow the machine's history rather than any
  estate.

## Consequences

- **A read from outside every estate root is anonymous**, so a public repository stays readable
  there, and a write there is refused rather than made as an account nobody chose.
- **The account no longer crosses to a credential source as a string**: the crate owning `Account`
  also drives gh, and keeps `Account`'s schema behind a feature for the documents that name one.
- **Tokens from another source**, such as a GitHub App's installation tokens, can arrive behind
  `Reached` without any caller changing.
