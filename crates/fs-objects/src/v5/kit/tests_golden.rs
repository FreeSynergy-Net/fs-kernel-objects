//! Golden fingerprints: what is stored in `fs_step` must not change by the `Col::def` refactor or a kit change.
//!
//! Pattern: Golden Master - fixed fingerprints of the stored steps; any drift is a red test.

use fs_kernel_types::kit::{MEASURE, PERSON_REF, WALL_TIME};

use super::group::Presence;
use crate::kit_cols;
use crate::v5::migrate::Step;
use crate::v5::spec::Table;
use crate::v5::{own, setting::tables as settings};

/// Fingerprints of the steps of the store's own domain, taken BEFORE `Col::def` was drawn out of `Table::ddl`.
const OWN: [&str; 13] = [
    "0a2bb7c0baeec7c231fe9e117768380b2447a8e6f892a13d541c7d5ef79ebf88",
    "172bae5548ed99c15885807c4d3714df4b5bbdc79db298893c29aca020cad30f",
    "e85ab7de6c18ec9bc3c3e082be9a5fa2ffc038b6287dc2592bd2313599a387bf",
    "5be64dcb4440cba24a6edda3b4c39d3b4867f76b6114332d2e2245afeaa888ec",
    "013ffc146345e231606ffe9d75ce73d479a29dc49743a9df119cbc7b2a5ded97",
    "0dd277684b1b185319ed800d750284b321980f3449a99990d06517bbc51adf43",
    "b1009a8795ab0f6a73aa1c30b88ecc8c33a6566e08d5bdf62234ddfb09745b42",
    "837889ff45cb4bd0f62fd63b19361c349e3284231cf52dc9c701f4547b2aaa8c",
    "19bd569bf973a32d0982a4bcd633c5f314990f855fbe9476b25415c0f61f64c8",
    "99f41ed68b34aafa937b7fb8648bb9f3673a20c4fa820884ef218c76a2040155",
    // step 11, appended: the containment table
    "f37804bae3fb8967b77fe4f9f38edd9c9cd56b0223a3c81daebc7167a7527bad",
    // step 12, appended: the slot rows of a composite
    "bbb8e085d482f89ac663a828d5cba25226ff77c981d2e50c604512a4491f33e9",
    // step 13, appended: the share choices of a composite
    "ab398f9778d5f5a98d6c6be6037a3e40ad88a82d88b996cd18768a4db520a4d6",
];
/// The same for the settings domain.
const SETTINGS: [&str; 7] = [
    "612051a8ceb8bd5a8f4ac3ae2d9f1456311a53143781fc2802284ef12fe007df",
    "55a174768cf449d33e33928728ed85e064c1bd9104947dc8c3131ce135387331",
    "602ae46a7c2d412057b074e83530280624cb9b1cfda329de32fb69697d29c732",
    "c90dd4ba27a0ce807f9df1d39cfc0ca794c01258061d2026b9a9fa87fe8cfba1",
    "88d65999a552f9b2a34b9924447b7e1b24d7a975c3b16cc7cfb5e23160b82a8b",
    "7af2f2238c01e73573e4138a74e4867902b6c7c5877061285238a86c119b7e45",
    "c92acb4150aa8d06d419b9ff340fa54961f9e7c8a7e0053a40d911c82dd68cfb",
];

#[test]
fn the_fingerprints_of_the_existing_steps_did_not_change() {
    let own: Vec<String> = own::steps().iter().map(Step::fingerprint).collect();
    assert_eq!(own, OWN);
    let set: Vec<String> = settings::STEPS.iter().map(Step::fingerprint).collect();
    assert_eq!(set, SETTINGS);
}

kit_cols!(PR_REQ = PERSON_REF, "p", Presence::Required, 1);
kit_cols!(PR_OPT = PERSON_REF, "p", Presence::Optional, 1);
kit_cols!(WT_REQ = WALL_TIME, "p", Presence::Required, 1);
kit_cols!(WT_OPT = WALL_TIME, "p", Presence::Optional, 1);
kit_cols!(ME_REQ = MEASURE, "p", Presence::Required, 1);
kit_cols!(ME_OPT = MEASURE, "p", Presence::Optional, 1);

const fn t(cols: &'static [crate::v5::spec::Col]) -> Table {
    Table {
        name: "t",
        cols,
        constraints: &[],
        indexes: &[],
    }
}
const T0: Table = t(&PR_REQ);
const T1: Table = t(&PR_OPT);
const T2: Table = t(&WT_REQ);
const T3: Table = t(&WT_OPT);
const T4: Table = t(&ME_REQ);
const T5: Table = t(&ME_OPT);

/// `Create` per real kit at version 1: renaming, reordering or changing a field in fs-kernel-types turns this red.
#[test]
fn the_create_step_of_every_kit_at_version_1_is_pinned() {
    let got = [
        Step::Create(&[T0]).fingerprint(),
        Step::Create(&[T1]).fingerprint(),
        Step::Create(&[T2]).fingerprint(),
        Step::Create(&[T3]).fingerprint(),
        Step::Create(&[T4]).fingerprint(),
        Step::Create(&[T5]).fingerprint(),
    ];
    assert_eq!(got, KITS);
}

const KITS: [&str; 6] = [
    "621746593bf077b7e9f4b8b14b30f95b5e0a8688865da8a44e19df823d12a13b",
    "0873b711b8ed4e8a5f87a85795860e2a0b2abfce1c4d55e1a11538b6531b8210",
    "23480d35fca759047ec4cd2708ae5db33362ceaec63095f39ae758000bb99e47",
    "ebfc71f3ae67264de88cf833d48e3fade59c8a487e1b87c4e385f50860f9475f",
    "c308b7683107994f9704c70159388d95cbebe90101d5f56738237f67f73b4b68",
    "8b1f4695ef301f60f94210fb89f362b5ebb4446fabe0b05253e2a3cf93ce49fd",
];
