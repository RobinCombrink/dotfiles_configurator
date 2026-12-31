use proptest::collection::vec;
use proptest::prelude::*;

use super::*;

fn shown(answer: &[u8]) -> Shown<'_> {
    Shown::from(Some(answer))
}

fn reads(count: usize) -> NonZeroUsize {
    NonZeroUsize::new(count).expect("at least one")
}

fn answer(text: &str) -> Option<Vec<u8>> {
    Some(text.as_bytes().to_vec())
}

#[test]
fn an_answer_of_exactly_the_shown_length_is_shown_whole() {
    let answer = [b'a'; SHOWN_BYTES];

    assert_eq!(shown(&answer), Shown::Whole(&answer));
}

#[test]
fn an_answer_one_byte_past_the_shown_length_is_cut() {
    let answer = [b'a'; SHOWN_BYTES + 1];

    assert_eq!(
        shown(&answer),
        Shown::Cut {
            length: SHOWN_BYTES + 1,
            start: &answer[..SHOWN_BYTES]
        }
    );
}

#[test]
fn no_answer_is_shown_as_nothing() {
    assert_eq!(Shown::from(None), Shown::Nothing);
}

proptest! {
    #[test]
    fn an_answer_is_cut_only_past_the_shown_length(answer in vec(any::<u8>(), 0..3 * SHOWN_BYTES)) {
        let expected = if answer.len() > SHOWN_BYTES {
            Shown::Cut { length: answer.len(), start: &answer[..SHOWN_BYTES] }
        } else {
            Shown::Whole(&answer)
        };

        prop_assert_eq!(shown(&answer), expected);
    }
}

#[test]
fn each_kind_of_read_is_judged_by_its_own_reads() {
    let mut comparison = Comparison::default();
    for asked in ["refs/heads/main", "refs/heads/side"] {
        comparison.compare(
            ReadKind::Reference,
            asked.to_owned(),
            Ok(answer("one")),
            answer("one"),
        );
    }
    for (asked, git) in [("a.txt", "one"), ("b.txt", "two"), ("c.txt", "three")] {
        comparison.compare(
            ReadKind::Blob,
            asked.to_owned(),
            Ok(answer("one")),
            answer(git),
        );
    }

    assert_eq!(
        comparison.verdicts().collect::<Vec<_>>(),
        [
            (ReadKind::RevisionResolution, Verdict::NotRead),
            (
                ReadKind::Blob,
                Verdict::Differed {
                    reads: reads(3),
                    differences: reads(2)
                }
            ),
            (ReadKind::TreeListing, Verdict::NotRead),
            (ReadKind::Reference, Verdict::Agreed { reads: reads(2) }),
            (ReadKind::MergeBase, Verdict::NotRead),
            (ReadKind::TreeDiff, Verdict::NotRead),
            (ReadKind::TrackedCommit, Verdict::NotRead),
            (ReadKind::Presence, Verdict::NotRead),
            (ReadKind::Shallowness, Verdict::NotRead),
        ]
    );
    assert!(!comparison.agreed());
}
