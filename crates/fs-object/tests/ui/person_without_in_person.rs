// The only path to a person's seat takes the proof that a person is present in person.
use fs_object::{ActorId, DoorProof, ObjectId, Seat};

fn main() {
    let actor: ActorId = "urn:uuid:01927f00-0000-7000-8000-0000000000a1".parse().unwrap();
    let home: ObjectId = "01927f00-0000-7000-8000-000000000001".parse().unwrap();
    let _ = Seat::person(actor, home, true, DoorProof::mint());
}
