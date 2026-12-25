// A role name with a bad spelling does not compile in a const (the runtime twin panics in tests/declaration.rs).
use fs_object::RoleName;

const BAD: RoleName = RoleName::new("Family");

fn main() {
    let _ = BAD;
}
