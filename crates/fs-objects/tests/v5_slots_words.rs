//! The slot rows follow the record words of a composite: a soft delete keeps them, a restore finds them, a purge clears them, and the
//! text of a sensitive slot is found in no table but `object_slot.value_text`.
#![cfg(feature = "v5")]

mod common_v5;

use common_v5::{actor, store};
use fs_kernel_types::ObjectId as StoreId;
use fs_object::{
    AiCeiling, CheckToken, Composite, CompositeKind, Declared, Kind, Marking, Object, Share, Sight,
    SlotRule, SlotSpec, Slots,
};
use fs_objects::v5::envelope::insert;
use fs_objects::v5::slots::{apply, rows};
use fs_objects::v5::{Result, Store};
use turso::Value;

const T0: i64 = 1_794_823_200_000;
const MARKER: &str = "zq-marker-7731";

struct Note;
impl Declared for Note {
    const NAME: &'static str = "note";
    const VERSION: u32 = 1;
    const MARKING: Marking = Marking::Sensitive;
}
impl Kind for Note {
    type Value = String;
    type Problem = String;
    fn check(_t: &CheckToken, raw: &str) -> std::result::Result<String, String> {
        Ok(raw.to_owned())
    }
    fn text(v: &String) -> String {
        v.clone()
    }
}

struct Diary;
impl Declared for Diary {
    const NAME: &'static str = "diary";
    const VERSION: u32 = 1;
    const MARKING: Marking = Marking::Sensitive;
}
impl CompositeKind for Diary {
    const SLOTS: &'static [SlotSpec] = &[SlotSpec {
        name: "note",
        kind: "note",
        multiple: false,
        required: true,
        rule: SlotRule {
            marking: Marking::Sensitive,
            sight: Sight::Owner,
            ai_ceiling: AiCeiling::None,
            share: Share::Never,
        },
    }];
    type Value = String;
    type Problem = String;
    fn check_slots(_t: &CheckToken, slots: &Slots<Self>) -> std::result::Result<String, String> {
        Ok(slots.texts("note")[0].clone())
    }
    fn text(v: &String) -> String {
        v.clone()
    }
}

fn store_id(id: fs_object::ObjectId) -> StoreId {
    StoreId(*id.as_uuid().as_bytes())
}

async fn write(s: &Store, o: StoreId, plan: &fs_object::WritePlan, first: bool) {
    let c = s.begin().await.unwrap();
    let r: Result<()> = async {
        if first {
            insert(&c, o, "Diary", "d", &actor(), T0).await?;
        }
        apply(&c, o, plan).await
    }
    .await;
    c.finish(r).await.unwrap();
}

async fn stored(s: &Store, o: StoreId) -> Vec<fs_object::SlotRow> {
    rows(&s.read().await, o).await.unwrap()
}

#[tokio::test]
async fn a_soft_delete_keeps_the_parts_a_restore_finds_them_and_a_purge_clears_them() {
    let db = store(&[]).await;
    let mut slots = Slots::<Diary>::new();
    slots
        .put("note", &Object::<Note>::make(MARKER).unwrap().object)
        .unwrap();
    let made = Composite::<Diary>::make_from_slots(&slots).unwrap();
    let o = store_id(made.composite.id());
    write(&db, o, &made.plan, true).await;
    let kept = stored(&db, o).await;
    assert_eq!(kept.len(), 1);

    let deleted = made.composite.delete().unwrap();
    write(&db, o, &deleted.plan, false).await;
    assert_eq!(stored(&db, o).await, kept, "a soft delete leaves the parts");

    // restore_from the stored rows, then restore: byte-equal slots
    let again = Slots::<Diary>::from_rows(&stored(&db, o).await, |_| true).unwrap();
    let read = Composite::<Diary>::restore_from(
        deleted.composite.id(),
        deleted.composite.revision(),
        true,
        &again,
    )
    .unwrap();
    let back = read.restore().unwrap();
    write(&db, o, &back.plan, false).await;
    assert_eq!(stored(&db, o).await, kept);

    let gone = back.composite.delete().unwrap().composite.purge().unwrap();
    write(&db, o, &gone.plan, false).await;
    assert!(stored(&db, o).await.is_empty(), "a purge clears the parts");
}

#[tokio::test]
async fn the_text_of_a_sensitive_slot_is_found_in_no_table_but_the_slot_rows() {
    let db = store(&[]).await;
    let mut slots = Slots::<Diary>::new();
    slots
        .put("note", &Object::<Note>::make(MARKER).unwrap().object)
        .unwrap();
    let made = Composite::<Diary>::make_from_slots(&slots).unwrap();
    let o = store_id(made.composite.id());
    write(&db, o, &made.plan, true).await;
    let c = db.read().await;
    let tables = c
        .query(
            "SELECT name FROM sqlite_master WHERE type = 'table'",
            Vec::new(),
        )
        .await
        .unwrap();
    let mut seen = 0;
    for t in &tables {
        let Value::Text(name) = &t[0] else {
            panic!("name")
        };
        let all = c
            .query(&format!("SELECT * FROM {name}"), Vec::new())
            .await
            .unwrap();
        let hit = all.iter().any(|row| {
            row.iter().any(|v| match v {
                Value::Blob(b) => b.windows(MARKER.len()).any(|w| w == MARKER.as_bytes()),
                other => format!("{other:?}").contains(MARKER),
            })
        });
        assert_eq!(hit, name == "object_slot", "{name}");
        seen += usize::from(hit);
    }
    assert_eq!(seen, 1);
}
