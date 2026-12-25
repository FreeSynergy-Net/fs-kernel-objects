// A declaration cannot be written as a literal outside the crate: it is non-exhaustive, so a later field never breaks a golden row.
use fs_object::{AiCeiling, Declaration, Marking, Sight};

fn main() {
    let _ = Declaration {
        marking: Marking::Open,
        sight: Sight::Owner,
        ai_ceiling: AiCeiling::None,
        accepts: &[],
    };
}
