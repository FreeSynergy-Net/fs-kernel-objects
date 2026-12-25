// An outside crate cannot run a check by hand: the token cannot be built.
use fs_object::{CheckToken, Kind};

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
}

fn main() {
    let token = CheckToken { _private: () };
    let _ = K::check(&token, "x");
}
