// An annotation is accepted once: `accept` consumes it.
use fs_object::{ActorId, Annotation, BlockDigest, DoorProof, InPerson, ObjectId, Seat};

fn main() {
    let actor: ActorId = "urn:uuid:01927f00-0000-7000-8000-0000000000a1".parse().unwrap();
    let home: ObjectId = "01927f00-0000-7000-8000-000000000001".parse().unwrap();
    let seat = Seat::person(actor, home, true, DoorProof::mint(), InPerson::mint());
    let digest: BlockDigest = "00".repeat(32).parse().unwrap();
    let note = Annotation::propose(&seat, "b".into(), digest, "x".into()).unwrap();
    let _first = note.accept(&seat, &digest);
    let _second = note.accept(&seat, &digest);
}
