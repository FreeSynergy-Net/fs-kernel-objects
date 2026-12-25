//! The opaque foreign part of an import: capped by count and bytes below a compiled ceiling, the rest only counted, never shown,
//! given back to the same format only.

use fs_object::{FormatName, MAX_OPAQUE_BYTES, MAX_OPAQUE_PARTS, OpaqueCaps, OpaqueKeep};

fn vcard() -> FormatName {
    FormatName::new("vcard").unwrap()
}

#[test]
fn data_lowers_the_caps_and_never_raises_them_above_the_ceiling() {
    let caps = OpaqueCaps::new(3, 10);
    assert_eq!((caps.parts(), caps.bytes()), (3, 10));
    let huge = OpaqueCaps::new(usize::MAX, usize::MAX);
    assert_eq!(
        (huge.parts(), huge.bytes()),
        (MAX_OPAQUE_PARTS, MAX_OPAQUE_BYTES)
    );
    assert_eq!(OpaqueCaps::default(), huge);
}

#[test]
fn what_does_not_fit_is_counted_and_a_small_part_after_a_big_one_still_fits() {
    let caps = OpaqueCaps::new(3, 10);
    let parts = vec![vec![1; 4], vec![2; 8], vec![3; 5], vec![4; 1], vec![5; 1]];
    let keep = OpaqueKeep::collect(&vcard(), caps, parts);
    // 4 fits, 8 would pass 10, 5 fits (9), 1 fits (10) = three parts, the last one finds the count full
    assert_eq!(keep.kept(), 3);
    assert_eq!(keep.left_out(), 2);
    let back = keep.write_back(&vcard()).unwrap();
    assert_eq!(back, [vec![1; 4], vec![3; 5], vec![4; 1]]);
}

#[test]
fn the_parts_go_back_to_the_same_format_only_and_debug_shows_no_byte() {
    let keep = OpaqueKeep::collect(
        &vcard(),
        OpaqueCaps::default(),
        vec![b"X-SECRET:1".to_vec()],
    );
    assert!(keep.write_back(&FormatName::new("ical").unwrap()).is_none());
    assert!(keep.write_back(&vcard()).is_some());
    let shown = format!("{keep:?}");
    assert!(!shown.contains("SECRET") && shown.contains("1 kept"));
}

#[test]
fn a_part_above_the_byte_cap_alone_is_left_out() {
    let keep = OpaqueKeep::collect(&vcard(), OpaqueCaps::new(5, 4), vec![vec![0; 5]]);
    assert_eq!((keep.kept(), keep.left_out()), (0, 1));
}

#[test]
fn a_format_name_is_typed_and_a_look_alike_text_is_no_name() {
    for bad in [
        "",
        "VCard",
        "v card",
        "../vcard",
        "1vcard",
        "vcard\n",
        &"a".repeat(33),
    ] {
        assert!(FormatName::new(bad).is_err(), "{bad:?}");
    }
    assert_eq!(FormatName::new("vcard-4").unwrap().as_str(), "vcard-4");
}
