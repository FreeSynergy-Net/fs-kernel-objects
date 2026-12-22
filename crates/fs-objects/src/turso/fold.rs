//! Whether the log fold before a snapshot answered completely.
//!
//! Pattern: Guard (a pure check over the engine's answer, testable without the engine).

/// The answer of `wal_checkpoint(TRUNCATE)`, one `(busy, log, checkpointed)` per row: whole only when there is a row, every value is
/// there, nobody blocked the fold (busy 0) and every frame of the log reached the file. An answer that is missing or unreadable is no
/// answer to trust (fail closed).
pub(super) fn fold_complete(answers: &[(Option<i64>, Option<i64>, Option<i64>)]) -> bool {
    !answers.is_empty()
        && answers
            .iter()
            .all(|a| matches!(a, (Some(0), Some(log), Some(done)) if log == done))
}

#[cfg(test)]
mod fold_tests {
    use super::fold_complete;

    #[test]
    fn only_a_complete_readable_answer_passes() {
        assert!(fold_complete(&[(Some(0), Some(5), Some(5))]), "folded");
        assert!(
            fold_complete(&[(Some(0), Some(-1), Some(-1))]),
            "no log mode answers -1 twice"
        );
        assert!(!fold_complete(&[]), "no row is no answer");
        assert!(!fold_complete(&[(Some(1), Some(5), Some(5))]), "busy");
        assert!(
            !fold_complete(&[(Some(0), Some(5), Some(3))]),
            "frames left in the log"
        );
        assert!(
            !fold_complete(&[(Some(0), None, None)]),
            "unreadable values"
        );
        assert!(
            !fold_complete(&[(None, Some(1), Some(1))]),
            "unreadable busy"
        );
        assert!(
            !fold_complete(&[(Some(0), Some(5), Some(5)), (Some(1), Some(5), Some(5))]),
            "any bad row"
        );
    }
}
