---
status: superseded by [ADR 0061](0061-the-flutter-sdk-is-a-package-fvm-manages.md)
---

# A clone follows the branch its repository declares

A repository resource may declare a branch. A clone of a repository declaring one is converged when
it has that branch checked out and the branch holds the commit origin's branch is at. A clone with
anything else checked out, or whose branch lacks that commit, has drift. Absent a branch, neither
the branch nor its currency is asserted, and
[ADR 0038](0038-a-clone-holds-its-whole-history-unless-it-declares-a-depth.md) alone governs the
clone.

A vendored SDK is used at whatever its clone has checked out, so a clone is current only by
following a branch, and which branch varies by repository: `flutter/flutter` is wanted at `stable`,
which moves with its releases, and not at `master`, which moves with every commit.

Plan asks origin where the branch is, as `git ls-remote` does, and writes nothing to the clone
([ADR 0006](0006-plan-cannot-change-the-machine.md)). The answer the clone's own remote-tracking
branch gives is only as new as its last fetch, and plan fetches nothing.
[ADR 0007](0007-workspace-membership-and-revision-are-resolved.md) reads no workspace membership
over the network, because membership decides which resources exist. A clone's tip describes one
resource that exists already, so an origin that does not answer leaves that one clone unassessable
and the run goes on.

Apply fetches the branch, checks it out, and moves it to origin's commit, whether or not that commit
descends from the clone's own, provided a tag or a remote branch holds every commit the move leaves
behind. It never merges, and never moves a clone that would lose something by it. Such a clone is
held, untouched, for a person to settle:

- it has uncommitted changes to files git tracks, or a merge or rebase nobody has finished
- it holds files git does not track, ignored ones included, where the branch has files of its own
- origin's branch lacks commits its copy of the branch holds, and no tag or remote branch holds them
- it has a commit checked out that no branch or tag holds
- the branch is checked out in another worktree of the clone

Switching a clean clone removes nothing ([ADR 0005](0005-convergence-is-additive.md)): the branch
switched away from keeps its commits, untracked files stay where they are, and every file the
switch takes out of the working tree is committed on the branch it was on.

## Considered options

- **Judging the tip by the remote-tracking branch.** Needs no network at plan, and reports a clone
  nobody has fetched for a month as current.
- **Fetching at plan.** Writes to the machine from the run that promises not to.
- **Resetting the clone to origin's commit whatever it holds.** Follows every branch, and destroys a
  person's commits and changes to do it.
- **Moving only where origin's commit descends from the clone's own.** Loses nothing, and holds the
  clone of `flutter/flutter` at minor releases for commits its release tags keep: `3.44.0`, `3.47.0`
  and `3.50.0` do not descend from the stable release before each.
- **Declaring a commit or a tag.** Holds the clone still, where what is wanted is that it moves when
  the branch does.

## Consequences

- **The generation moves**, per [ADR 0028](0028-a-new-resource-kind-moves-the-generation.md): a
  document can name the new field.
- **Apply moves a clone in two ways**: to the commit of the branch declared, and deeper as ADR 0038
  says. It never makes one shallower.
- **A branch its owner rewrites is followed only where a tag or a remote branch keeps what was
  there**. Otherwise the clone is held until a person moves it.
- **A declared depth governs the branch as it is first fetched into a shallow clone.** Later fetches
  bring the commits between the clone's own and origin's, since a fetch cut to a depth could not
  show that one descends from the other.
- **A clone holding commits beyond origin's is converged**, since it lacks nothing origin has.
- **Plan reaches the network once for each clone whose repository declares a branch.**
- **Whether a clone is held is found only by an apply.** Plan reports the drift and not what stands
  in the way of closing it.
