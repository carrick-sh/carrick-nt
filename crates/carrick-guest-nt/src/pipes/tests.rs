//! What a pipe takes from the machine, against what it says to its container.
extern crate std;
use super::*;
use crate::{
    fake::{Processes, S, Shared, one_of_plenty},
    nt::Nt,
};
use carrick_kernel::Kinds;
use carrick_ladder::alone::alone;
use carrick_mem::TakeError;
use carrick_sync::Top;
use carrick_wire::StartError;
use std::{sync::OnceLock, vec::Vec};

static FIRST: OnceLock<usize> = OnceLock::new();
struct Piped(Nt<S>);
/// Pages that the container has, and pages that the machine has left.
fn now(cx: &mut Cx<'_, S>) -> [usize; 2] {
    let held = cx.process().container().tally().held();
    let free = <S as Sys>::memory().frames.free(&mut cx.at.lend());
    [held.0, free.0]
}
impl Shared for Piped {
    fn new(kinds: &Kinds<S>, at: &mut At<'_, Top>) -> Result<Self, TakeError> {
        Ok(Piped(Nt::new(kinds, at)?))
    }
    fn does(&'static self, cx: &mut Cx<'_, S>, what: &[u8]) -> Result<(), StartError> {
        let [pages, many] = what else {
            return Err(StartError::BadProgram);
        };
        let bytes = usize::from(*pages) * PAGE + 1;
        let size = Size::of(bytes as u64).expect("it isn't too large");
        let before = now(cx);
        // Each process is the only one, and has as much as the first one at this point. The pipes of those before it have gone.
        let first = *FIRST.get_or_init(|| before[0]);
        assert_eq!(before[0], first, "a pipe that has gone still counts");
        let mut all = Vec::new();
        for _ in 0..*many {
            let taken = one_of_plenty(&mut cx.at)?;
            let its = new(cx, &self.0.pipes, size, taken);
            all.push(its.unwrap_or_else(|_| panic!("there is memory")))
        }
        let with = now(cx);
        let (says, takes) = (with[0] - before[0], before[1] - with[1]);
        assert!(says >= takes, "it takes more than it says");
        assert!(says >= usize::from(*many), "each has one at least");
        Ok(())
    }
}
/// The largest one, one whose list just fits into half as many pages, small ones, and at last none. Nothing is written to any.
#[test]
fn a_pipe_counts_for_its_container() {
    let name = "pipes::tests::a_pipe_counts_for_its_container";
    alone(name, || {
        let mut all = Processes::of::<Piped>(1);
        for what in [[255, 20], [254, 20], [0, 200], [16, 100], [0, 0]] {
            all.start(&what)
        }
        all.stop()
    })
}
