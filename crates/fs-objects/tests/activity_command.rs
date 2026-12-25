//! The key of the command behind the head of a unit is stored with its activity and read back; an undo names the command it takes back;
//! a write that names none leaves `None` (and so do the older rows).
//! Pattern: Round trip over a real store in memory.

use fs_object::ActivityId;
use fs_objects::testing::{options, owner};
use fs_objects::*;

mod common;
use common::*;

fn done(o: Outcome) -> Recorded {
    match o {
        Outcome::Done(r) => r,
        other => panic!("expected Done, got {other:?}"),
    }
}

fn put(o: StoredObject) -> Write {
    Write::Put {
        object: o,
        expect: None,
    }
}

async fn head_of(s: &TursoStore, id: ActivityId) -> Activity {
    s.activities(&ActivityFilter::default())
        .await
        .unwrap()
        .into_iter()
        .find(|a| a.id == id)
        .expect("the activity is in the log")
}

#[tokio::test]
async fn the_command_of_a_write_is_stored_on_the_head_and_read_back() {
    let s = TursoStore::open_with(":memory:", options()).await.unwrap();
    let by = By::new(ME, owner()).command("note.create");
    let made = done(s.write_by(&by, vec![put(obj("Note", "a"))]).await.unwrap());
    assert_eq!(
        head_of(&s, made.head.id).await.command.as_deref(),
        Some("note.create")
    );
}

#[tokio::test]
async fn a_write_that_names_no_command_has_none() {
    let s = TursoStore::open_with(":memory:", options()).await.unwrap();
    let by = By::new(ME, owner());
    let made = done(s.write_by(&by, vec![put(obj("Note", "a"))]).await.unwrap());
    assert!(head_of(&s, made.head.id).await.command.is_none());
}

#[tokio::test]
async fn an_undo_names_the_command_it_takes_back() {
    let s = TursoStore::open_with(":memory:", options()).await.unwrap();
    let by = By::new(ME, owner()).command("note.create");
    let made = done(s.write_by(&by, vec![put(obj("Note", "a"))]).await.unwrap());
    let undo = By::new(ME, owner()).command("note.revert");
    let reverted = done(s.revert_by(made.head.id, &undo).await.unwrap());
    assert_eq!(
        head_of(&s, reverted.head.id).await.command.as_deref(),
        Some("note.create"),
        "the key of the ORIGINAL command, whatever the undo was called"
    );
}
