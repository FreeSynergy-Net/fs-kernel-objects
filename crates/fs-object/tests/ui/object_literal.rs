// An object cannot be built around `make`: its fields are private (and there is no Default).
use fs_object::{CheckToken, Declared, Kind, Object, ObjectId, Revision};

struct K;
impl Declared for K {
    const NAME: &'static str = "k";
    const VERSION: u32 = 1;
}
impl Kind for K {
    type Value = String;
    type Problem = String;
    fn check(_token: &CheckToken, raw: &str) -> Result<String, String> {
        Ok(raw.to_owned())
    }
    fn text(value: &String) -> String {
        value.clone()
    }
}

fn main() {
    let _ = Object::<K> {
        id: ObjectId::new(),
        revision: Revision::first(),
        deleted: false,
        value: String::new(),
        kind: std::marker::PhantomData,
    };
}
