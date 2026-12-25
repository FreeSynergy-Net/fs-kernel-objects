// A composite cannot be built around `make_from_slots`: its fields are private.
use fs_object::{
    CheckToken, Composite, CompositeKind, Declared, ObjectId, Revision, SlotSpec, Slots,
};

struct C;
impl Declared for C {
    const NAME: &'static str = "c";
    const VERSION: u32 = 1;
}
impl CompositeKind for C {
    const SLOTS: &'static [SlotSpec] = &[];
    type Value = String;
    type Problem = String;
    fn check_slots(_token: &CheckToken, _slots: &Slots<Self>) -> Result<String, String> {
        Ok(String::new())
    }
    fn text(value: &String) -> String {
        value.clone()
    }
}

fn main() {
    let _ = Composite::<C> {
        id: ObjectId::new(),
        revision: Revision::first(),
        deleted: false,
        value: String::new(),
        slots: Slots::new(),
    };
}
