//! The judgements of the kinds, one function each (a value is never null here: the column decides that).
//!
//! Pattern: Strategy (function values for [`super::ColumnKind`]).

use chrono::DateTime;
use fs_kernel_types::{BasicValue, Reference, Zone};
use turso::Value;

use super::Why;
use crate::v5::codec::{int_to_date, parse_id};
use crate::v5::spec::Logical;

type Verdict = Result<(), Why>;

pub(super) fn integer(_: &Logical, v: &Value) -> Verdict {
    matches!(v, Value::Integer(_))
        .then_some(())
        .ok_or(Why::StorageClass)
}

pub(super) fn text(_: &Logical, v: &Value) -> Verdict {
    matches!(v, Value::Text(_))
        .then_some(())
        .ok_or(Why::StorageClass)
}

pub(super) fn blob(_: &Logical, v: &Value) -> Verdict {
    matches!(v, Value::Blob(_))
        .then_some(())
        .ok_or(Why::StorageClass)
}

pub(super) fn flag(_: &Logical, v: &Value) -> Verdict {
    matches!(v, Value::Integer(0 | 1))
        .then_some(())
        .ok_or(Why::NotZeroOrOne)
}

pub(super) fn real(_: &Logical, v: &Value) -> Verdict {
    matches!(v, Value::Real(f) if f.is_finite())
        .then_some(())
        .ok_or(Why::NotFinite)
}

pub(super) fn local(_: &Logical, v: &Value) -> Verdict {
    match v {
        Value::Integer(s) if DateTime::from_timestamp(*s, 0).is_some() => Ok(()),
        _ => Err(Why::NotCalendar),
    }
}

pub(super) fn date(_: &Logical, v: &Value) -> Verdict {
    match v {
        Value::Integer(d) if int_to_date(*d).is_ok() => Ok(()),
        _ => Err(Why::NotCalendar),
    }
}

/// Whether an IANA zone name exists is the program's knowledge (it has the zone database); here a zone must only be well formed.
pub(super) fn zone(_: &Logical, v: &Value) -> Verdict {
    let Value::Text(name) = v else {
        return Err(Why::StorageClass);
    };
    if name.starts_with('/') {
        return Err(Why::CustomZone);
    }
    Zone::iana(name).map(|_| ()).map_err(|_| Why::NotZoneName)
}

pub(super) fn reference(_: &Logical, v: &Value) -> Verdict {
    match v {
        Value::Text(r) if parse_id(r).is_some() => Ok(()),
        _ => Err(Why::NotObjectId),
    }
}

pub(super) fn iri(_: &Logical, v: &Value) -> Verdict {
    match v {
        Value::Text(i) if Reference::parse(i).is_ok() => Ok(()),
        _ => Err(Why::NotIri),
    }
}

pub(super) fn word(logical: &Logical, v: &Value) -> Verdict {
    match (logical, v) {
        (Logical::Enum(words), Value::Text(w)) if words.contains(&w.as_str()) => Ok(()),
        _ => Err(Why::NotAllowedWord),
    }
}
