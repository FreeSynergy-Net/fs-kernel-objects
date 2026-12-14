//! The links of a record: which records its inline-text values mention, kept as rows beside the record.
//!
//! Pattern: Transaction script (small functions on the caller's connection guard, as `hold`); the rows are DERIVED data:
//! the caller tells a [`LinkSlot`] (one property of one record) what the value now links to, and the slot replaces its
//! rows in the same transaction as the record write, so a rollback leaves no row and a final delete leaves none (cascade).
//! The link rows come from `extract_mentions` / `Inline::mention_rows` of the text model (`fs-lib-document`: a
//! `MentionRow { mark, value: MentionValue { address, kind, relative_to, rank }, range }`), mapped 1:1 by the caller to
//! [`Link`] (mark and range are dropped); this layer does not read text. Lookup is the other direction ("backlinks"): [`Backlinks`].

use fs_kernel_types::value_kind::{PartName, ValueKindName};
use fs_kernel_types::{CheckedName, ObjectId, RecordAddress, RelativeTo};
use turso::Value;

use super::codec::{
    boolean, damaged, get_id, get_int, get_opt_text, get_text, id_value, int, invalid, text,
};
use super::conn::Conn;
use super::error::Result;

/// Pattern: Value Object - whether a link is the main one of its value (an event's place). A closed set; the same words
/// as `Rank` of `fs-lib-document` (a caller maps it 1:1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Rank {
    /// Not marked.
    #[default]
    Plain,
    /// Marked as the main one.
    Main,
}

impl Rank {
    /// The stored form (a flag column): the one place that turns the rank into a number.
    fn to_column(self) -> bool {
        self == Self::Main
    }

    /// Read back from the column.
    fn from_column(v: i64) -> Self {
        if v == 0 { Self::Plain } else { Self::Main }
    }
}

/// Pattern: Value Object - one link of a value: the record it points at, the kind of that record, where it is relative
/// to its owner (an event's start or end), and whether it is the main one of the value. Built only through
/// [`Link::new`], so a stored row never names a basic kind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    address: RecordAddress,
    kind: ValueKindName,
    relative_to: Option<RelativeTo>,
    rank: Rank,
}

impl Link {
    /// A link to the record at `address`, of the kind `kind` (`Location`, `Person`).
    ///
    /// # Errors
    /// `Invalid`: `kind` is a basic type; only a kind of record can be linked.
    pub fn new(address: RecordAddress, kind: ValueKindName) -> Result<Self> {
        if kind.as_whole().is_none() {
            return Err(invalid("object_link.kind", "basic-kind"));
        }
        Ok(Self {
            address,
            kind,
            relative_to: None,
            rank: Rank::Plain,
        })
    }

    /// With "starts here" or "ends here" (`None` removes it).
    #[must_use]
    pub fn with_relative_to(mut self, relative_to: Option<RelativeTo>) -> Self {
        self.relative_to = relative_to;
        self
    }

    /// With the given rank.
    #[must_use]
    pub fn with_rank(mut self, rank: Rank) -> Self {
        self.rank = rank;
        self
    }

    /// The linked record.
    #[must_use]
    pub fn address(&self) -> &RecordAddress {
        &self.address
    }

    /// The kind of the linked record.
    #[must_use]
    pub fn kind(&self) -> &ValueKindName {
        &self.kind
    }

    /// Where the link is relative to its owner, when it says so.
    #[must_use]
    pub fn relative_to(&self) -> Option<&RelativeTo> {
        self.relative_to.as_ref()
    }

    /// Whether it is the main link of the value.
    #[must_use]
    pub fn rank(&self) -> Rank {
        self.rank
    }
}

/// Pattern: Value Object - one property of one record that holds links (the field the inline text sits in).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkSlot {
    object: ObjectId,
    property: PartName,
}

impl LinkSlot {
    /// The slot `property` of the record `object`.
    #[must_use]
    pub fn new(object: ObjectId, property: PartName) -> Self {
        Self { object, property }
    }

    /// The value of this slot is now `links` (in the order of the text): the earlier rows go, the new ones are written.
    /// Told inside the transaction of the record write. No link: the slot is cleared.
    ///
    /// # Errors
    /// `Invalid` when the record does not exist (foreign key), or the engine's error.
    pub async fn replace(&self, c: &Conn<'_>, links: &[Link]) -> Result<()> {
        self.clear(c).await?;
        for (seq, link) in links.iter().enumerate() {
            let seq = i64::try_from(seq).map_err(|_| invalid("object_link.seq", "too many"))?;
            c.insert(
                &super::tables_more::OBJECT_LINK,
                vec![
                    id_value(self.object),
                    text(self.property.as_str()),
                    int(seq),
                    text(&link.address.to_string()),
                    text(&link.kind.to_string()),
                    link.relative_to
                        .as_ref()
                        .map_or(Value::Null, |r| text(r.as_str())),
                    boolean(link.rank.to_column()),
                ],
            )
            .await?;
        }
        Ok(())
    }

    /// The value of this slot is gone: its rows go.
    ///
    /// # Errors
    /// The engine's error.
    pub async fn clear(&self, c: &Conn<'_>) -> Result<()> {
        c.exec(
            "DELETE FROM object_link WHERE object = ? AND property = ?",
            vec![id_value(self.object), text(self.property.as_str())],
        )
        .await
        .map(|_| ())
    }

    /// The links of this slot, in the order of the text.
    ///
    /// # Errors
    /// The engine's error, or a damaged row.
    pub async fn links(&self, c: &Conn<'_>) -> Result<Vec<Link>> {
        let sql = "SELECT address, kind, relative_to, main FROM object_link WHERE object = ? AND property = ? ORDER BY seq";
        let rows = c
            .query(
                sql,
                vec![id_value(self.object), text(self.property.as_str())],
            )
            .await?;
        rows.iter()
            .map(|r| {
                let address =
                    RecordAddress::parse(&get_text(r, 0)?).map_err(|_| damaged("link address"))?;
                let kind =
                    ValueKindName::parse(&get_text(r, 1)?).map_err(|_| damaged("link kind"))?;
                let relative_to = get_opt_text(r, 2)?.map(|w| RelativeTo::from_text(&w));
                Ok(Link::new(address, kind)
                    .map_err(|_| damaged("link kind"))?
                    .with_relative_to(relative_to)
                    .with_rank(Rank::from_column(get_int(r, 3)?)))
            })
            .collect()
    }
}

/// Pattern: Specification - "which records link to this address", optionally only in one property. Records in the trash
/// do not count (they are not there for a reader); a record that is back counts again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Backlinks {
    address: RecordAddress,
    property: Option<PartName>,
}

impl Backlinks {
    /// The records that link to `address`, in any property.
    #[must_use]
    pub fn to(address: RecordAddress) -> Self {
        Self {
            address,
            property: None,
        }
    }

    /// Only the links held in `property`.
    #[must_use]
    pub fn in_property(mut self, property: PartName) -> Self {
        self.property = Some(property);
        self
    }

    /// The records, each once, in id order.
    ///
    /// # Errors
    /// The engine's error, or a damaged row.
    pub async fn records(&self, c: &Conn<'_>) -> Result<Vec<ObjectId>> {
        let mut sql = String::from(
            "SELECT DISTINCT l.object FROM object_link l JOIN objects o ON o.id = l.object \
             WHERE l.address = ? AND o.deleted IS NULL",
        );
        let mut params = vec![text(&self.address.to_string())];
        if let Some(p) = &self.property {
            sql.push_str(" AND l.property = ?");
            params.push(text(p.as_str()));
        }
        sql.push_str(" ORDER BY l.object");
        let rows = c.query(&sql, params).await?;
        rows.iter().map(|r| get_id(r, 0)).collect()
    }
}
