//! The kernel tells an end while a program asks for it, in all orders, by loom.
extern crate std;
use super::*;
use loom::{
    sync::atomic::{
        AtomicU32, AtomicU64,
        Ordering::{Acquire, Relaxed, Release},
        fence,
    },
    thread,
};
use std::sync::Arc;

struct Words {
    status: AtomicU32,
    count: AtomicU64,
}
impl StatusBlock for Words {
    fn status(&self) -> NtStatus {
        NtStatus::from_raw(self.status.load(Relaxed))
    }
    fn fence(&self) {
        fence(Acquire)
    }
    fn count(&self) -> u64 {
        self.count.load(Relaxed)
    }
}
#[test]
fn a_status_brings_its_count() {
    const BYTES: u64 = 5;
    loom::model(|| {
        let block = Arc::new(Words {
            status: AtomicU32::new(NtStatus::STATUS_PENDING.as_u32()),
            count: AtomicU64::new(0),
        });
        let its = block.clone();
        let kernel = thread::spawn(move || {
            its.count.store(BYTES, Relaxed);
            fence(Release);
            its.status.store(NtStatus::STATUS_SUCCESS.as_u32(), Relaxed)
        });
        let says = |its: IoStatusBlock| (its.status, its.information);
        let end = (NtStatus::STATUS_SUCCESS, BYTES);
        if let Some(its) = is_over(&*block) {
            assert_eq!(says(its), end, "it's over, and the count is an old one")
        }
        kernel.join().expect("it comes back");
        assert_eq!(is_over(&*block).map(says), Some(end), "it's over by now")
    })
}
