// A kind cannot override a record word: `delete` is no member of `Kind`.
use fs_object::{CheckToken, Kind, Object};

struct K;
impl Kind for K {
    const NAME: &'static str = "k";
    const VERSION: u32 = 1;
    type Value = String;
    type Problem = String;
    fn check(_token: &CheckToken, raw: &str) -> Result<String, String> {
        Ok(raw.to_owned())
    }
    fn text(value: &String) -> String {
        value.clone()
    }
    fn delete(object: &Object<Self>) {
        let _ = object;
    }
}

fn main() {}
