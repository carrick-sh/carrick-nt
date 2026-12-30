//! What no program can make happen for certain: the memory has ended, or another thread has changed a page in the last moment.
extern crate std;
use super::*;
use crate::fake::{Processes, S, Shared};
use carrick_kernel::Kinds;
use carrick_ladder::alone::alone;
use carrick_mem::TakeError;
use carrick_sync::Top;
use carrick_wire::StartError;
use std::vec::Vec;

const WITHOUT_MEMORY: u8 = 0;
const TOUCHES: u8 = 1;
const PLACE: u64 = 0x5000_0000;
const WRITE: Protection = Protection::of(PageKind::Write);

/// One process at a time, so its regions may as well be here.
struct OneProcess(Kept<S>);
fn part(from: u64, pages: usize) -> VaRange {
    let start = UserVa::new(PLACE + from * PAGE as u64).expect("a place");
    let pages = Pages(pages);
    VaRange { start, pages }
}
impl OneProcess {
    fn comes(&self, cx: &mut Cx<'_, S>, at: VaRange, its: Protection) {
        put(cx, &self.0, (at, its), Some(Kind::Own)).expect("there is room")
    }
}
impl Shared for OneProcess {
    fn new(_: &Kinds<S>, _: &mut At<'_, Top>) -> Result<Self, TakeError> {
        Ok(OneProcess(Locked::new(Regions::none())))
    }
    fn does(&'static self, cx: &mut Cx<'_, S>, what: &[u8]) -> Result<(), StartError> {
        match what {
            [WITHOUT_MEMORY] => self.goes_without_memory(cx),
            [TOUCHES] => self.is_touched(cx),
            _ => unreachable!("no such byte"),
        }
        self.0.with(&mut cx.at, |all, _| *all = Regions::none());
        Ok(())
    }
}
impl OneProcess {
    /// Three regions that touch and allow the same. The one in the middle goes when there is no memory at all.
    fn goes_without_memory(&self, cx: &mut Cx<'_, S>) {
        for nth in 0..3 {
            self.comes(cx, part(nth * 16, 16), WRITE)
        }
        let memory = <S as Sys>::memory();
        let mut frames = Vec::new();
        while let Ok(frame) = memory.frames.take(&mut cx.at) {
            frames.push(frame)
        }
        let mut entries = Vec::new();
        while let Ok(entry) = Room::<S>::new(&mut cx.at) {
            entries.push(entry)
        }
        let (at, me) = (&mut cx.at, &cx.me);
        // The core's list has entries of its own. Each page here is alone, so it needs one.
        let mut alone = (100..).step_by(2).map(|nth| part(nth, 1));
        let full = (cx.space).change(at, me, |all, at| {
            alone.try_for_each(|page| all.map(at, me, page, only_addresses(Mark::default())))
        });
        assert_eq!(full, Err(MapError::NoMemory));
        let middle = part(16, 16);
        let gone = (cx.space).change(at, me, |all, at| goes((all, &self.0), at, me, middle));
        let gone = gone.map(drop);
        assert_eq!(gone, Ok(()), "to give memory back needs memory");
        drop((frames, entries))
    }
    /// An instruction fails, and by the time that somebody looks why, the page may allow it.
    fn is_touched(&self, cx: &mut Cx<'_, S>) {
        let its = part(0, 1);
        let mut guard = Protection::of(PageKind::Read);
        guard.is_guard = true;
        self.comes(cx, its, guard);
        let mut touch =
            |access| touched(cx, its.start, access).expect("it's no question of memory");
        assert!(matches!(touch(Access::Write), Touched::AGuard));
        assert!(
            matches!(touch(Access::Read), Touched::ItMayNow),
            "the program hears of a page that it may touch"
        );
        assert!(matches!(touch(Access::Write), Touched::Never));
        assert!(matches!(touch(Access::Execute), Touched::Never));
        let nowhere = touched(cx, part(1, 1).start, Access::Read);
        assert!(matches!(nowhere, Ok(Touched::Never)))
    }
}
#[test]
fn a_region_goes_without_memory() {
    alone("memory::tests::a_region_goes_without_memory", || {
        let mut all = Processes::of::<OneProcess>(1);
        all.start(&[WITHOUT_MEMORY]);
        all.stop()
    })
}
#[test]
fn a_page_may_have_changed_meanwhile() {
    alone("memory::tests::a_page_may_have_changed_meanwhile", || {
        let mut all = Processes::of::<OneProcess>(1);
        all.start(&[TOUCHES]);
        all.stop()
    })
}
