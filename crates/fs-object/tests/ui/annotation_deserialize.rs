// An annotation cannot be read from a payload: it has no `Deserialize`, so a payload cannot name its own creator.
use fs_object::Annotation;

fn main() {
    let _: Annotation = serde_json::from_str("{}").unwrap();
}
