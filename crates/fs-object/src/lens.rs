//! The round-trip rule of a lens: a format package that turns a flat structure into a liftable object and back must give the
//! flat structure back exactly, for every part it did not touch. Unmodelled content stays an opaque part. A lens that cannot do
//! this is registered read-only, never as a writer.
//!
//! Pattern: Port + one shared check. The contract does not know the formats; every format package runs [`round_trip_holds`] in its own tests.

/// A reader and a writer of one flat structure.
pub trait Lens {
    /// The flat structure as it is stored (a block, a page, a file, a drawing).
    type Flat: PartialEq;
    /// The liftable object the tools work on.
    type Lifted;

    /// Flat to liftable (the reader).
    fn lift(flat: &Self::Flat) -> Self::Lifted;

    /// Liftable to flat (the writer).
    fn lower(lifted: &Self::Lifted) -> Self::Flat;
}

/// Whether lifting `sample` and lowering it again gives `sample` back exactly.
pub fn round_trip_holds<L: Lens>(sample: &L::Flat) -> bool {
    L::lower(&L::lift(sample)) == *sample
}
