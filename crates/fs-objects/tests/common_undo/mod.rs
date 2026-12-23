//! The program's side of the undo rows: the note table, the inverse writer `apply` and small helpers (shared by the undo test files).
#![allow(dead_code)]

use crate::common_v5::{NOTE, actor, id};
use fs_kernel_types::{ObjectId, Revision};
use fs_objects::v5::codec::{get_text, id_value};
use fs_objects::v5::log::{FieldChange, Kind};
use fs_objects::v5::log_codec::LogValue;
use fs_objects::v5::migrate::StepFuture;
use fs_objects::v5::translation;
use fs_objects::v5::{Conn, Put, RowWrite, Stamp, Store, Unit, put_and_log};
use turso::Value;

pub const T0: i64 = 1_794_823_200_000;

pub fn text_change(
    field: &str,
    key: Option<&str>,
    old: Option<&str>,
    new: Option<&str>,
) -> FieldChange {
    FieldChange {
        field: field.into(),
        row_key: key.map(Into::into),
        old: old.map(|v| LogValue::Text(v.into())),
        new: new.map(|v| LogValue::Text(v.into())),
    }
}

/// The program's side: write the inverse changes into the note table and the language rows.
pub fn apply<'a>(c: &'a Conn<'_>, o: ObjectId, changes: &'a [FieldChange]) -> StepFuture<'a> {
    Box::pin(async move {
        for ch in changes {
            let new = match &ch.new {
                Some(LogValue::Text(t)) => Some(t.clone()),
                _ => None,
            };
            match (ch.field.as_str(), ch.row_key.as_deref(), new) {
                ("body", _, Some(v)) => {
                    c.exec(
                        "UPDATE demo_note SET body = ? WHERE id = ?",
                        vec![Value::Text(v), id_value(o)],
                    )
                    .await?;
                }
                ("title", Some(lang), Some(v)) => {
                    translation::set(c, o, "title", lang, &v).await?;
                }
                ("title", Some(lang), None) => {
                    translation::remove(c, o, "title", lang).await?;
                }
                _ => {}
            }
        }
        Ok(())
    })
}

pub async fn make(s: &Store) -> ObjectId {
    let (o, a) = (id(T0), actor());
    let u = Unit {
        object: o,
        put: Put::Create {
            kind: "Note",
            name: "n",
        },
        activity: Kind::Create,
        actor: &a,
        now: T0,
        rows: vec![RowWrite {
            table: &NOTE,
            key: &["id"],
            values: vec![id_value(o), id_value(o), Value::Text("v1".into())],
        }],
        changes: vec![text_change("body", None, None, Some("v1"))],
        stamp: Stamp::default(),
    };
    put_and_log(s, &u).await.unwrap();
    o
}

/// Body `old` -> `new` as the next revision.
pub async fn edit(s: &Store, o: ObjectId, rev: u64, old: &str, new: &str) {
    let a = actor();
    let u = Unit {
        object: o,
        put: Put::Update {
            expect: Revision::read(rev),
            name: None,
        },
        activity: Kind::Update,
        actor: &a,
        now: T0 + 1,
        rows: vec![RowWrite {
            table: &NOTE,
            key: &["id"],
            values: vec![id_value(o), id_value(o), Value::Text(new.into())],
        }],
        changes: vec![text_change("body", None, Some(old), Some(new))],
        stamp: Stamp::default(),
    };
    put_and_log(s, &u).await.unwrap();
}

pub async fn body(s: &Store, o: ObjectId) -> String {
    let r = s
        .read()
        .await
        .query("SELECT body FROM demo_note WHERE id = ?", vec![id_value(o)])
        .await
        .unwrap();
    get_text(&r[0], 0).unwrap()
}

pub async fn activities(s: &Store, o: ObjectId) -> Vec<String> {
    let r = s
        .read()
        .await
        .query(
            "SELECT id FROM activity WHERE object = ? ORDER BY id",
            vec![id_value(o)],
        )
        .await
        .unwrap();
    r.iter().map(|x| get_text(x, 0).unwrap()).collect()
}
