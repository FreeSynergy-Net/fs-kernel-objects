//! The host and the helpers of the containment tests.
#![allow(dead_code)]

use std::collections::HashSet;

use crate::common_v5::{actor, id};
use fs_kernel_types::ObjectId;
use fs_objects::v5::containment::{Limits, Moved, Placing, Position, contain};
use fs_objects::v5::envelope::insert;
use fs_objects::v5::{Error, Store};

pub const T0: i64 = 1_794_823_200_000;

/// The host of the tests: every object is writable and visible unless listed; `Shelf` holds books and shelves, `Book` holds pages.
#[derive(Default)]
pub struct Host {
    pub read_only: HashSet<ObjectId>,
    pub hidden: HashSet<ObjectId>,
}

impl Placing for Host {
    fn may_write(&self, object: ObjectId) -> bool {
        !self.read_only.contains(&object)
    }
    fn may_see(&self, object: ObjectId) -> bool {
        !self.hidden.contains(&object)
    }
    fn accepts(&self, container_type: &str) -> &'static [&'static str] {
        match container_type {
            "Shelf" => &["Book", "Shelf"],
            "Book" => &["Page"],
            _ => &[],
        }
    }
}

pub async fn make(s: &Store, kind: &str) -> ObjectId {
    let o = id(T0);
    let c = s.begin().await.unwrap();
    let r = insert(&c, o, kind, "x", &actor(), T0).await;
    c.finish(r).await.unwrap();
    o
}

pub async fn put(
    s: &Store,
    host: &Host,
    limits: &Limits,
    child: ObjectId,
    parent: Option<ObjectId>,
    at: Position,
) -> Result<Moved, Error> {
    let c = s.begin().await.unwrap();
    let r = contain(&c, host, limits, &actor(), T0, child, parent, at).await;
    c.finish(r).await
}

pub fn reason(e: &Error) -> String {
    match e {
        Error::Invalid(p) => p[0].reason.clone(),
        other => format!("{other:?}"),
    }
}

pub async fn rows(s: &Store) -> Vec<(String, Option<String>, String)> {
    let c = s.read().await;
    let mut v: Vec<_> = c
        .query(
            "SELECT child, parent, order_key FROM object_containment ORDER BY child",
            Vec::new(),
        )
        .await
        .unwrap()
        .iter()
        .map(|r| {
            (
                fs_objects::v5::codec::get_text(r, 0).unwrap(),
                fs_objects::v5::codec::get_opt_text(r, 1).unwrap(),
                fs_objects::v5::codec::get_text(r, 2).unwrap(),
            )
        })
        .collect();
    v.sort();
    v
}

pub async fn moves_of(s: &Store, o: ObjectId) -> usize {
    let c = s.read().await;
    c.query(
        "SELECT 1 FROM activity WHERE object = ? AND kind = 'Move'",
        vec![fs_objects::v5::codec::id_value(o)],
    )
    .await
    .unwrap()
    .len()
}
