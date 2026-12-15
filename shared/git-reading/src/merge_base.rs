use std::cmp::Reverse;
use std::collections::BinaryHeap;

use gix::ObjectId;
use gix::date::SecondsSinceUnixEpoch;
use gix::revision::plumbing::merge_base::Flags;
use gix::revwalk;

type Graph<'find, 'cache> = revwalk::Graph<'find, 'cache, revwalk::graph::Commit<Flags>>;

const BOTH: Flags = Flags::COMMIT1.union(Flags::COMMIT2);

pub(crate) fn best_merge_base(
    repository: &gix::Repository,
    of: ObjectId,
    and: ObjectId,
) -> gix::Result<Option<ObjectId>> {
    let written = repository.commit_graph_if_enabled()?;
    let mut graph = repository.revision_graph(written.as_ref());
    let shared = shared_ancestors(&mut graph, of, &[and])?;
    let best = without_ancestors_of_another(&mut graph, shared)?;
    Ok(best.first().copied())
}

fn without_ancestors_of_another(
    graph: &mut Graph<'_, '_>,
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
        shared_ancestors(graph, judged, &others)?;
        kept.retain(|one| {
            let another = if *one == judged {
                Flags::COMMIT2
            } else {
                Flags::COMMIT1
            };
            !reached(graph, one).contains(another)
        });
    }
    Ok(kept)
}

fn shared_ancestors(
    graph: &mut Graph<'_, '_>,
    of: ObjectId,
    and: &[ObjectId],
) -> gix::Result<Vec<ObjectId>> {
    graph.clear_commit_data(|reached| *reached = Flags::empty());
    let mut walk = Walk::default();
    walk.reach(graph, of, Flags::COMMIT1)?;
    for other in and {
        walk.reach(graph, *other, Flags::COMMIT2)?;
    }
    let mut shared = Vec::new();
    while let Some(met) = walk.next(graph) {
        let Some(commit) = graph.get_mut(&met) else {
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
        let parents = commit.parents.clone();
        for parent in parents {
            walk.reach(graph, parent, sides)?;
        }
    }
    shared.retain(|(_, commit)| !reached(graph, commit).contains(Flags::STALE));
    shared.sort_by_key(|(committed, _)| *committed);
    Ok(shared.into_iter().map(|(_, commit)| commit).collect())
}

fn reached(graph: &Graph<'_, '_>, commit: &ObjectId) -> Flags {
    graph
        .get(commit)
        .map_or(Flags::empty(), |commit| commit.data)
}

#[derive(Default)]
struct Walk {
    ahead: BinaryHeap<(SecondsSinceUnixEpoch, Reverse<u64>, ObjectId)>,
    pushed: u64,
}

impl Walk {
    fn next(&mut self, graph: &Graph<'_, '_>) -> Option<ObjectId> {
        let undecided = self
            .ahead
            .iter()
            .any(|(_, _, commit)| !reached(graph, commit).contains(Flags::STALE));
        if !undecided {
            return None;
        }
        self.ahead.pop().map(|(_, _, commit)| commit)
    }

    fn reach(&mut self, graph: &mut Graph<'_, '_>, commit: ObjectId, from: Flags) -> gix::Result {
        graph.get_or_insert_full_commit(commit, |found| {
            if !found.data.contains(from) {
                found.data |= from;
                self.ahead
                    .push((found.commit_time, Reverse(self.pushed), commit));
                self.pushed += 1;
            }
        })?;
        Ok(())
    }
}
