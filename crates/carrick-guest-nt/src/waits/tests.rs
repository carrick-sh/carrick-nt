//! What no program can make happen: a look at a thread between its last word and its end.
extern crate std;
use super::*;
use crate::fake::{Processes, S, Shared};
use carrick_ladder::alone::alone;
use carrick_wire::StartError;
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};

/// How many have come to the end of their looks.
static DONE: AtomicU32 = AtomicU32::new(0);
#[derive(Default)]
struct Looks(Nt<S>);
impl Shared for Looks {
    fn does(&'static self, cx: &mut Cx<'_, S>, _: &[u8]) -> Result<(), StartError> {
        let at = &mut cx.at;
        let thread = self.0.new_thread(at)?;
        let [first, second] = [7, 8].map(NtStatus::from_raw);
        assert_eq!(thread.code(at), None, "it runs");
        thread.will_end(at, first);
        assert_eq!(thread.code(at), None, "it's still there");
        assert!(thread.signal.try_now(at, &()).is_none(), "it's still there");
        thread.will_end(at, second);
        thread.has_ended(at);
        assert_eq!(thread.code(at), Some(first), "its first word is right");
        assert!(thread.signal.try_now(at, &()).is_some(), "it has ended");
        DONE.fetch_add(1, SeqCst);
        Ok(())
    }
}
#[test]
fn nobody_hears_a_code_before_the_end() {
    alone("waits::tests::nobody_hears_a_code_before_the_end", || {
        let mut all = Processes::of::<Looks>(1);
        all.start(&[]);
        assert_eq!(DONE.load(SeqCst), 1, "nobody looked");
        all.stop()
    })
}
