//! The block digest: what it covers, what it ignores on purpose, and its text form.

use fs_object::{BlockDigest, BlockDigestError, BlockParts, block_digest};

fn parts<'a>(id: &'a str, text: &'a str, attributes: &'a [(&'a str, &'a str)]) -> BlockParts<'a> {
    BlockParts {
        id,
        kind: "paragraph",
        attributes,
        text,
    }
}

#[test]
fn the_digest_covers_the_id_the_kind_the_text_and_the_attributes() {
    let base = block_digest(&parts("b1", "Hello", &[("align", "left")])).unwrap();
    assert_ne!(
        base,
        block_digest(&parts("b2", "Hello", &[("align", "left")])).unwrap()
    );
    assert_ne!(
        base,
        block_digest(&parts("b1", "Hello!", &[("align", "left")])).unwrap()
    );
    assert_ne!(
        base,
        block_digest(&parts("b1", "Hello", &[("align", "right")])).unwrap()
    );
    assert_ne!(base, block_digest(&parts("b1", "Hello", &[])).unwrap());
    let heading = BlockParts {
        kind: "heading",
        ..parts("b1", "Hello", &[("align", "left")])
    };
    assert_ne!(base, block_digest(&heading).unwrap());
}

#[test]
fn two_blocks_with_equal_text_never_compare_equal_and_a_field_boundary_cannot_be_moved() {
    // the lengths are part of the encoding: "ab" + "c" is not "a" + "bc"
    let one = block_digest(&BlockParts {
        id: "ab",
        kind: "c",
        attributes: &[],
        text: "",
    })
    .unwrap();
    let two = block_digest(&BlockParts {
        id: "a",
        kind: "bc",
        attributes: &[],
        text: "",
    })
    .unwrap();
    assert_ne!(one, two);
    let a = block_digest(&parts("b1", "same", &[])).unwrap();
    let b = block_digest(&parts("b2", "same", &[])).unwrap();
    assert_ne!(a, b);
}

#[test]
fn the_order_of_the_attributes_does_not_matter() {
    let one = block_digest(&parts("b1", "t", &[("a", "1"), ("b", "2")])).unwrap();
    let two = block_digest(&parts("b1", "t", &[("b", "2"), ("a", "1")])).unwrap();
    assert_eq!(one, two);
}

#[test]
fn a_change_that_goes_back_is_no_change_on_purpose() {
    // A -> B -> A: the content is equal, so a put-back that expects A is no conflict
    let a1 = block_digest(&parts("b1", "A", &[])).unwrap();
    let _b = block_digest(&parts("b1", "B", &[])).unwrap();
    let a2 = block_digest(&parts("b1", "A", &[])).unwrap();
    assert_eq!(a1, a2);
}

#[test]
fn a_bad_set_of_parts_has_no_digest() {
    assert_eq!(
        block_digest(&parts("", "t", &[])),
        Err(BlockDigestError::Empty)
    );
    assert_eq!(
        block_digest(&BlockParts {
            kind: "",
            ..parts("b1", "t", &[])
        }),
        Err(BlockDigestError::Empty)
    );
    assert_eq!(
        block_digest(&parts("b1", "t", &[("a", "1"), ("a", "2")])),
        Err(BlockDigestError::DuplicateAttribute("a".to_owned()))
    );
}

#[test]
fn the_text_form_is_64_lower_case_hex_digits_and_reads_back() {
    let digest = block_digest(&parts("b1", "t", &[("a", "1")])).unwrap();
    let text = digest.to_string();
    assert_eq!(text.len(), 64);
    assert!(
        text.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    );
    assert_eq!(text.parse::<BlockDigest>().unwrap(), digest);
    assert!(text.to_uppercase().parse::<BlockDigest>().is_err());
    assert!("zz".parse::<BlockDigest>().is_err());
    let json = serde_json::to_string(&digest).unwrap();
    assert_eq!(json, format!("\"{text}\""));
    assert_eq!(serde_json::from_str::<BlockDigest>(&json).unwrap(), digest);
}

/// The golden row: the encoding of version 1 never changes silently. A change of the bytes below is a new tag (`v2`) and a decision.
#[test]
fn the_golden_digest_of_the_encoding_version_1() {
    let digest = block_digest(&parts("b1", "Hello", &[("align", "left")])).unwrap();
    assert_eq!(
        digest.to_string(),
        "4b03cc1a6275a1cc68672164ddd41bb2e49ebc922228c15a5f7304c765fe2f68"
    );
}
