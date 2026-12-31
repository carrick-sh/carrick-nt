//! What no program can make happen for certain: the memory ends just after somebody has got a number.
extern crate std;
use crate::{
    budget::{Amount, Budget},
    fake::{Processes, S, Shared, plenty},
    nt::Nt,
    stops::Starts,
    waits::{After, Is, Waitable},
};
use carrick_kernel::{Cx, Kinds};
use carrick_ladder::alone::alone;
use carrick_mem::{Ref, Sys, TakeError};
use carrick_nt_user::PriorityClass;
use carrick_sync::{At, Top};
use carrick_wire::StartError;
use std::vec::Vec;

const ASKS_WITHOUT_MEMORY: u8 = 0;
/// Once whoever asked has gone.
const LOOKS: u8 = 1;
const TIMES: u32 = 50;

struct Numbered(Nt<S>);
impl Shared for Numbered {
    fn new(kinds: &Kinds<S>, at: &mut At<'_, Top>) -> Result<Self, TakeError> {
        Ok(Numbered(Nt::new(kinds, at)?))
    }
    fn does(&'static self, cx: &mut Cx<'_, S>, what: &[u8]) -> Result<(), StartError> {
        let nt = &self.0;
        match what {
            [ASKS_WITHOUT_MEMORY] => {
                let among = plenty(&mut cx.at)?;
                let (program, _) = nt.new_program(&mut cx.at, &among, PriorityClass::Normal)?;
                let (before, share) = nt.new_number(&mut cx.at)?;
                let memory = <S as Sys>::memory();
                let mut frames = Vec::new();
                while let Ok(frame) = memory.frames.take(&mut cx.at) {
                    frames.push(frame)
                }
                let mut others = Vec::new();
                let taken = || Budget::takes(&among, Amount::ONE).expect("there is plenty");
                let new = || Waitable::event(Is::NotSet, After::Stays, taken());
                while let Ok(other) = Ref::new(&mut cx.at, &nt.waitables, new()) {
                    others.push(other)
                }
                // Now there is memory for one number, and none for its thread.
                drop(share);
                for _ in 0..TIMES {
                    assert!(
                        nt.new_thread(&mut cx.at, Starts::AtOnce, &program, &among)
                            .is_err(),
                        "there was memory"
                    )
                }
                drop((frames, others, program));
                let (after, _share) = nt.new_number(&mut cx.at)?;
                let given = (after.id() - before.id()) / 4 - 1;
                assert_eq!(given, TIMES, "each has a number, and gives it back");
            }
            [LOOKS] => {
                let left = nt.numbers.with(&mut cx.at, |all, _| all.is_empty());
                assert!(left, "a number has nobody, and never comes back")
            }
            _ => unreachable!("no such byte"),
        }
        Ok(())
    }
}
/// The same for a thread and for a process: both ask here.
#[test]
fn a_number_comes_back_if_nobody_gets_it() {
    let name = "shares::tests::a_number_comes_back_if_nobody_gets_it";
    alone(name, || {
        let mut all = Processes::of::<Numbered>(1);
        all.start(&[ASKS_WITHOUT_MEMORY]);
        all.start(&[LOOKS]);
        all.stop()
    })
}
