//! The sealed parts at compile time (trybuild). Every compile-fail row keeps its `.stderr` so an unrelated error
//! cannot pass as a green row; its runtime twin is in `tests/contract.rs` (a failing check makes no object, the
//! record words follow the state, serde goes through the check). A toolchain bump regenerates the `.stderr` files
//! (`TRYBUILD=overwrite`) and reviews them in the same head.

#[test]
fn the_sealed_parts_hold() {
    let rows = trybuild::TestCases::new();
    rows.pass("tests/ui/kind_ok.rs");
    rows.compile_fail("tests/ui/outside_calls_check.rs");
    rows.compile_fail("tests/ui/object_literal.rs");
    rows.compile_fail("tests/ui/override_delete.rs");
    rows.compile_fail("tests/ui/bad_role_name.rs");
    rows.compile_fail("tests/ui/composite_literal.rs");
    rows.compile_fail("tests/ui/declaration_literal.rs");
    rows.compile_fail("tests/ui/seat_literal.rs");
    rows.compile_fail("tests/ui/person_without_in_person.rs");
    rows.compile_fail("tests/ui/proof_clone.rs");
    rows.compile_fail("tests/ui/annotation_deserialize.rs");
    rows.compile_fail("tests/ui/accept_twice.rs");
}
