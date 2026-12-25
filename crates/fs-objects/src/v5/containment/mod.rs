//! "Contained in": where an object sits in the one tree of containers (a book holds pages, a shelf holds books).
//!
//! Pattern: Transaction script (in the caller's transaction) over one derived-free table, `object_containment`. The table has one
//! row per CONTAINED object with `child` as its primary key, so "exactly one container" is a rule of the data, not of the code.
//! Containment is a TREE: a write that would make a cycle is refused. Cross-links are another relation and may form cycles.
//!
//! What the writer checks, in the same transaction as the write (the reviewed design of the tree rule):
//! 1. Rights: the host says whether the actor may write the child (it moves), the new container (something is put into it) and the
//!    old container (something leaves it). The store has no rights of its own; it asks, and a missing right refuses the write.
//! 2. Kind: the container's kind must name the child's kind in its `ACCEPTS` list (`fs_object::Declared::ACCEPTS`); an empty list
//!    accepts nothing (fail closed).
//! 3. Cycle and depth: the chain above the new container is walked up to the depth cap; the child's own subtree height counts too.
//! 4. Order: the position among the new siblings is a sparse key (a fractional index); the key has a length bound.
//!
//! A move changes ONE row (the moved object's); everything below follows by its own parent pointer, so moving a subtree of any size
//! is one write and one activity (`Move`), and the id, the history and the comments of every object stay as they were.
//! Listing returns only the children the asker may see and never counts what is hidden.

mod limits;
mod order;
mod place;
mod walk;

pub use limits::{Limits, Moved, Placing, Position};
pub use place::{check_key, children, contain};
pub use walk::{container_of, holds_any, holds_live};
