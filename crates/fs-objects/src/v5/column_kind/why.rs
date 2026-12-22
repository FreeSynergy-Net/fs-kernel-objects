//! Why a column kind refuses a value.
//!
//! Pattern: Value Object (a closed set of codes; the sentence is data of the code, text objects later).

/// The reason a value does not fit its column kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Why {
    /// The value is of another storage class than the kind's.
    StorageClass,
    /// A flag that is not 0 or 1.
    NotZeroOrOne,
    /// A number that is not finite.
    NotFinite,
    /// A moment or day that is no real calendar value.
    NotCalendar,
    /// A zone written as a custom one (not stored here).
    CustomZone,
    /// Text that is no zone name.
    NotZoneName,
    /// Text that is no object id.
    NotObjectId,
    /// Text that is no absolute IRI.
    NotIri,
    /// A word that is not one of the allowed words.
    NotAllowedWord,
}

impl Why {
    /// The sentence of the refusal (the reason of the `Problem`).
    #[must_use]
    pub const fn text(self) -> &'static str {
        match self {
            Self::StorageClass => "wrong storage class",
            Self::NotZeroOrOne => "must be 0 or 1",
            Self::NotFinite => "NaN and infinity are refused",
            Self::NotCalendar => "not a real calendar value",
            Self::CustomZone => "custom zones are not stored in this slice",
            Self::NotZoneName => "not a zone name",
            Self::NotObjectId => "not an object id",
            Self::NotIri => "not an absolute IRI",
            Self::NotAllowedWord => "not one of the allowed words",
        }
    }
}
