extern crate alloc;
#[path = "../../voyager7/src/replay_stress.rs"]
mod replay_stress;
#[test]
fn shared_vm_stress() {
    replay_stress::run().unwrap();
}
