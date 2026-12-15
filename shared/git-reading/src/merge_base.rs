use std::cmp::Reverse;
use std::collections::BinaryHeap;

use gix::ObjectId;
use gix::date::SecondsSinceUnixEpoch;
use gix::error::message;
use gix::revision::plumbing::merge_base::Flags;
use gix::revwalk;

const BOTH: Flags = Flags::COMMIT1.union(Flags::COMMIT2);

pub(crate) fn best_merge_base(
    repository: &gix::Repository,
    of: ObjectId,
    and: ObjectId,
) -> gix::Result<Option<ObjectId>> {
    let written = repository.commit_graph_if_enabled()?;
    let mut history = History {
        graph: repository.revision_graph(written.as_ref()),
        cut_short: repository.is_shallow()?,
        ahead: BinaryHeap::new(),
        pushed: 0,
    };
    let shared = history.shared_ancestors(of, &[and])?;
    let best = history.without_ancestors_of_another(shared)?;
    Ok(best.first().copied())
}

struct History<'find, 'cache> {
    graph: revwalk::Graph<'find, 'cache, revwalk::graph::Commit<Flags>>,
    cut_short: bool,
    ahead: BinaryHeap<(SecondsSinceUnixEpoch, Reverse<u64>, ObjectId)>,
    pushed: u64,
}

impl History<'_, '_> {
    fn without_ancestors_of_another(
        &mut self,
        shared: Vec<ObjectId>,
    ) -> gix::Result<Vec<ObjectId>> {
        let mut kept = shared.clone();
        for judged in shared {
            if !kept.contains(&judged) {
                continue;
            }
            let others: Vec<ObjectId> = kept.iter().copied().filter(|one| *one != judged).collect();
            if others.is_empty() {
                break;
            }
            self.shared_ancestors(judged, &others)?;
            kept.retain(|one| {
                let another = if *one == judged {
                    Flags::COMMIT2
                } else {
                    Flags::COMMIT1
                };
                !self.reached(one).contains(another)
            });
        }
        Ok(kept)
    }

    fn shared_ancestors(&mut self, of: ObjectId, and: &[ObjectId]) -> gix::Result<Vec<ObjectId>> {
        self.graph
            .clear_commit_data(|reached| *reached = Flags::empty());
        self.ahead.clear();
        self.reach(of, Flags::COMMIT1)?;
        for other in and {
            self.reach(*other, Flags::COMMIT2)?;
        }
        let mut shared = Vec::new();
        while let Some(met) = self.next_undecided() {
            let Some(commit) = self.graph.get_mut(&met) else {
                continue;
            };
            let mut sides = commit.data & (BOTH | Flags::STALE);
            if sides == BOTH {
                if !commit.data.contains(Flags::RESULT) {
                    commit.data |= Flags::RESULT;
                    shared.push((Reverse(commit.commit_time), met));
                }
                sides |= Flags::STALE;
            }
            for parent in commit.parents.clone() {
                self.reach(parent, sides)?;
            }
        }
        shared.retain(|(_, commit)| !self.reached(commit).contains(Flags::STALE));
        shared.sort_by_key(|(committed, _)| *committed);
        Ok(shared.into_iter().map(|(_, commit)| commit).collect())
    }

    fn reached(&self, commit: &ObjectId) -> Flags {
        self.graph
            .get(commit)
            .map_or(Flags::empty(), |commit| commit.data)
    }

    fn next_undecided(&mut self) -> Option<ObjectId> {
        let undecided = self
            .ahead
            .iter()
            .any(|(_, _, commit)| !self.reached(commit).contains(Flags::STALE));
        if !undecided {
            return None;
        }
        self.ahead.pop().map(|(_, _, commit)| commit)
    }

    fn reach(&mut self, commit: ObjectId, from: Flags) -> gix::Result {
        let held = self.graph.get_or_insert_full_commit(commit, |found| {
            if !found.data.contains(from) {
                found.data |= from;
                self.ahead
                    .push((found.commit_time, Reverse(self.pushed), commit));
                self.pushed += 1;
            }
        })?;
        if held.is_none() && !self.cut_short {
            return Err(message!("The commit {commit} could not be found").not_found_error());
        }
        Ok(())
    }
}
