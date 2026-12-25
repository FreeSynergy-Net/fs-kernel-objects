// A seat cannot be built around the door: its fields are private.
use fs_object::{Acting, ActorId, ObjectId, Seat};

fn main() {
    let actor: ActorId = "urn:uuid:01927f00-0000-7000-8000-0000000000a1".parse().unwrap();
    let home: ObjectId = "01927f00-0000-7000-8000-000000000001".parse().unwrap();
    let _ = Seat { actor, acting: Acting::Person, run: None, home, may_write_home: true };
}
