//! On the fake CPU, whose time passes only when a test says so. Nobody can start a second program yet, so the test makes the object by itself.
extern crate std;
use super::*;
use crate::{
    fake::{Processes, S, Shared, plenty},
    nt::Nt,
    waits::Waitable,
};
use carrick_kernel::{Cx, Kinds, Used};
use carrick_ladder::{alone::alone, fake_cpu::FakeCpu};
use carrick_mem::{Ref, TakeError};
use carrick_nt_abi::NtStatus;
use carrick_nt_user::PriorityClass;
use carrick_sync::{At, Top};
use carrick_wire::{StartError, Ticks};
use std::sync::Mutex;

const BEGINS: u8 = 0;
const RUNS: u8 = 1;
const ENDS: u8 = 2;
const IS_OVER: u8 = 3;
const MILLISECOND: u64 = FakeCpu::HZ / 1000;
/// In units of 100 ns: a second after 1970, when it begins.
const BEGAN: u64 = 116_444_736_010_000_000;

struct Lives {
    nt: Nt<S>,
    its: Mutex<Option<Ref<Waitable<S>>>>,
}
/// So many milliseconds of the program's own, and of the kernel's.
fn used(cx: &mut Cx<'_, S>, program: u64, kernel: u64) -> Usage {
    let [program, kernel] = [program, kernel].map(|its| Ticks(its * MILLISECOND));
    Usage {
        time: Used { program, kernel },
        ..cx.used_by_the_process()
    }
}
impl Shared for Lives {
    fn new(kinds: &Kinds<S>, at: &mut At<'_, Top>) -> Result<Self, TakeError> {
        Ok(Lives {
            nt: Nt::new(kinds, at)?,
            its: Mutex::new(None),
        })
    }
    fn does(&'static self, cx: &mut Cx<'_, S>, what: &[u8]) -> Result<(), StartError> {
        let mut its = self.its.lock().expect("nobody failed");
        if *what == [BEGINS] {
            let among = plenty(&mut cx.at)?;
            let (new, _) = self
                .nt
                .new_program(&mut cx.at, &among, PriorityClass::Normal)?;
            let early = used(cx, 1, 1);
            assert_eq!(
                new.times(&mut cx.at, early),
                Err(NtStatus::STATUS_INVALID_HANDLE),
                "it hasn't begun"
            );
            let kernel = cx.kernel();
            let process = cx.process().clone();
            assert_eq!(new.begins(&mut cx.at, kernel, process), None);
            *its = Some(new);
            return Ok(());
        }
        let object = its.as_ref().expect("it has begun").clone();
        let (at_first, later) = (used(cx, 3, 1), used(cx, 30, 10));
        let runs = ProgramTimes {
            began: BEGAN,
            ended: 0,
            kernel: 10_000,
            user: 30_000,
        };
        let ended = ProgramTimes {
            ended: BEGAN + 100_000,
            ..runs
        };
        match *what {
            [RUNS] => assert_eq!(
                object.times(&mut cx.at, at_first),
                Ok(runs),
                "while it runs"
            ),
            [ENDS] => object.is_over(&mut cx.at, NtStatus::from_raw(7), at_first),
            [IS_OVER] => {
                assert_eq!(object.times(&mut cx.at, later), Ok(ended), "it's over");
                *its = None
            }
            _ => unreachable!("no such byte"),
        }
        Ok(())
    }
}
#[test]
fn a_programs_times_stay_after_its_end() {
    alone("life::tests::a_programs_times_stay_after_its_end", || {
        let mut all = Processes::of::<Lives>(1);
        all.stop_the_clock();
        all.set_wall(WallTime(1_000_000_000));
        all.start(&[BEGINS]);
        all.time_passes(Ticks(10 * MILLISECOND));
        all.start(&[RUNS]);
        all.start(&[ENDS]);
        all.time_passes(Ticks(10 * MILLISECOND));
        all.start(&[IS_OVER]);
        all.stop()
    })
}

struct Threads;
impl Shared for Threads {
    fn new(_: &Kinds<S>, _: &mut At<'_, Top>) -> Result<Self, TakeError> {
        Ok(Threads)
    }
    /// The thread has counted for the last time, and before it says so, somebody else counts more and tells that.
    fn does(&'static self, cx: &mut Cx<'_, S>, _: &[u8]) -> Result<(), StartError> {
        let mut life = ThreadLife::NotYet;
        assert_eq!(life.times(None), Err(NtStatus::STATUS_INVALID_HANDLE));
        let its = ThreadLife::of(cx.kernel(), cx.thread().clone());
        drop(core::mem::replace(&mut life, its));
        let [last, more] = [used(cx, 3, 1), used(cx, 4, 2)];
        let told = life.times(Some(more)).expect("it runs");
        let cycles = 6 * MILLISECOND;
        let times = ProgramTimes {
            began: BEGAN,
            ended: 0,
            kernel: 20_000,
            user: 40_000,
        };
        assert_eq!(told, ThreadTimes { times, cycles });
        drop(life.ends(Some(last)));
        assert!(life.runs().is_none(), "it's over");
        let times = ProgramTimes {
            ended: BEGAN,
            ..times
        };
        for later in [None, Some(used(cx, 30, 10))] {
            let its = life.times(later);
            assert_eq!(
                its,
                Ok(ThreadTimes { times, cycles }),
                "nothing is taken back"
            )
        }
        Ok(())
    }
}
#[test]
fn a_thread_never_loses_time_that_was_told() {
    alone(
        "life::tests::a_thread_never_loses_time_that_was_told",
        || {
            let mut all = Processes::of::<Threads>(1);
            all.stop_the_clock();
            all.set_wall(WallTime(1_000_000_000));
            all.start(&[BEGINS]);
            all.stop()
        },
    )
}
