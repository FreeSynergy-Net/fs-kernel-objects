//! A kit grows by one step: the first step keeps its fingerprint, the second appends the column, the structure matches
//! (ADR 0098, test B).
#![cfg(feature = "v5")]

use fs_kernel_objects::v5::kit::{Presence, join};
use fs_kernel_objects::v5::spec::Logical::Ref;
use fs_kernel_objects::v5::{Col, Domain, Step, Store, Table, schema};
use fs_kernel_objects::{kit_add, kit_cols};
use fs_kernel_types::BasicType as B;
use fs_kernel_types::kit::{Kit, KitField};

const V1: Kit = Kit::new(
    "demo",
    "ADR 0098",
    "text/plain",
    &[
        KitField::new("a", B::Text, "ADR 0098").required(),
        KitField::new("b", B::Flag, "ADR 0098"),
    ],
);
const V2: Kit = Kit::new(
    "demo",
    "ADR 0098",
    "text/plain",
    &[
        KitField::new("a", B::Text, "ADR 0098").required(),
        KitField::new("b", B::Flag, "ADR 0098"),
        KitField::new("c", B::Date, "ADR 0098").since(2),
    ],
);
kit_cols!(OLD = V1, "p", Presence::Optional, 1);
kit_cols!(PIN = V2, "p", Presence::Optional, 1);
kit_cols!(NEW = V2, "p", Presence::Optional, 2);
kit_add!(ADD = V2, "demo_t", "p", 2);

const ID: [Col; 1] = [Col::req("id", Ref)];
const COLS_AT_1: [Col; 3] = join(ID, OLD);
const COLS_AT_2: [Col; 4] = join(ID, NEW);
const PIN_AT_1: [Col; 3] = join(ID, PIN);
const fn table(cols: &'static [Col]) -> Table {
    Table {
        name: "demo_t",
        cols,
        constraints: &["PRIMARY KEY (id)"],
        indexes: &[],
    }
}
const AT_1: Table = table(&COLS_AT_1);
const AT_2: Table = table(&COLS_AT_2);
const PINNED: Table = table(&PIN_AT_1);
const STEPS: [Step; 2] = [Step::Create(&[PINNED]), Step::Sql(ADD[0])];
const OLD_STEPS: [Step; 1] = [Step::Create(&[AT_1])];
const DOMAIN: Domain = Domain::new("demo", "demo", &[AT_2], &STEPS);

#[test]
fn the_pin_gives_the_fingerprint_of_the_old_step() {
    assert_eq!(
        Step::Create(&[PINNED]).fingerprint(),
        OLD_STEPS[0].fingerprint()
    );
}

#[tokio::test]
async fn appending_a_field_is_a_new_step_and_the_structure_matches() {
    let s = Store::open(":memory:", 0).await.unwrap();
    s.register_domain(&DOMAIN, 0).await.unwrap();
    let rows = s
        .read()
        .await
        .query("SELECT 1 FROM fs_step WHERE domain = 'demo'", Vec::new())
        .await
        .unwrap();
    assert_eq!(rows.len(), 2);
    let c = s.read().await;
    schema::check_structure(&c, &[AT_2]).await.unwrap();
}
