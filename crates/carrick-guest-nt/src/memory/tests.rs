//! What no program can make happen for certain: the memory has ended, or another thread has changed a page in the last moment.
extern crate std;
use super::*;
use crate::fake::{Processes, S, Shared, plenty};
use carrick_kernel::Kinds;
use carrick_ladder::alone::alone;
use carrick_mem::TakeError;
use carrick_sync::Top;
use carrick_wire::StartError;
use std::vec::Vec;

const WITHOUT_MEMORY: u8 = 0;
const TOUCHES: u8 = 1;
const COMMITS: u8 = 2;
const MANY_PARTS: u8 = 3;
const PLACE: u64 = 0x5000_0000;
const WRITE: Protection = Protection::of(PageKind::Write);

struct OneProcess(Kept<S>);
struct EachAlone;
fn said<T>(its: Result<T, Early>) -> Result<T, NtStatus> {
    its.map_err(|why| match why {
        Early::Refused(why) => why,
        Early::Unwritten | Early::Dying | Early::Moved => unreachable!("it says no with a status"),
    })
}
fn part(from: usize, pages: usize) -> VaRange {
    let start = UserVa::new(PLACE + (from * PAGE) as u64).expect("a place");
    let pages = Pages(pages);
    VaRange { start, pages }
}
impl OneProcess {
    fn comes(&self, cx: &mut Cx<'_, S>, at: VaRange, its: Protection) {
        put(cx, &self.0, (at, its), Some(Kind::Own)).expect("there is room")
    }
}
impl Shared for EachAlone {
    fn new(_: &Kinds<S>, _: &mut At<'_, Top>) -> Result<Self, TakeError> {
        Ok(EachAlone)
    }
    fn does(&'static self, cx: &mut Cx<'_, S>, what: &[u8]) -> Result<(), StartError> {
        let its = OneProcess(Kept::new(plenty(&mut cx.at)?));
        match what {
            [WITHOUT_MEMORY] => its.goes_without_memory(cx),
            [TOUCHES] => its.is_touched(cx),
            [COMMITS] => its.commits_all_in_halves(cx),
            [MANY_PARTS] => its.has_as_many_parts_as_there_is_room_for(cx),
            _ => unreachable!("no such byte"),
        }
        its.0.with(&mut cx.at, |all, _| *all = Regions::none());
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
        while let Ok(entry) = Room::<S>::new(&mut cx.at, &self.0) {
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
impl OneProcess {
    fn reserves(&self, cx: &mut Cx<'_, S>, its: VaRange) {
        let (place, bytes) = (its.start.get(), its.pages.bytes());
        let done = said(reserve(
            cx,
            &self.0,
            (place, bytes),
            (Kind::Own, Begins::Empty),
            WRITE,
        ));
        assert_eq!(done, Ok(its.start), "there are addresses enough")
    }
    /// Only what can't be there by itself is refused, and nothing has changed then.
    fn commits_all_in_halves(&self, cx: &mut Cx<'_, S>) {
        let Pages(all) = <S as Sys>::memory().frames.all();
        let whole = part(0, 2 * all);
        self.reserves(cx, whole);
        let refused = Err(NtStatus::STATUS_COMMITMENT_LIMIT);
        let mut commits = |its| said(commit(cx, &self.0, its, WRITE)).map(drop);
        assert_eq!(commits(whole), refused, "twice as many as there are");
        assert_eq!(commits(part(0, all + 1)), refused, "one page too many");
        assert_eq!(commits(part(0, all)), Ok(()), "as many as there are");
        // One page is there and the others aren't, so this is as many again.
        assert_eq!(commits(part(all - 1, all + 1)), Ok(()), "new ones count");
        assert_eq!(commits(whole), Ok(()), "all of them are there")
    }
    /// Each page is there and has another protection than the one before it, until the machine has no room for one more part. None of them is new, so the walk looks at all of them, and only what is behind
    /// the last one is too much. If it took more than 6,000 steps in one hold, the kernel would stop here ("too many steps in one hold"): it counts them in every test.
    fn has_as_many_parts_as_there_is_room_for(&self, cx: &mut Cx<'_, S>) {
        let Pages(all) = <S as Sys>::memory().frames.all();
        let whole = part(0, 256 * all);
        self.reserves(cx, whole);
        let read = Protection::of(PageKind::Read);
        let mut nth = 0;
        let full = loop {
            let its = if nth % 2 == 0 { WRITE } else { read };
            if let Err(why) = said(commit(cx, &self.0, part(nth, 1), its)) {
                break why;
            }
            nth += 1
        };
        assert_eq!(full, NtStatus::STATUS_NO_MEMORY, "no room");
        assert!(nth > 100_000, "only {nth} parts");
        let done = said(commit(cx, &self.0, whole, WRITE));
        let refused = Err(NtStatus::STATUS_COMMITMENT_LIMIT);
        assert_eq!(done, refused, "without memory it can still be refused")
    }
}
#[test]
fn only_new_pages_can_be_too_many() {
    alone("memory::tests::only_new_pages_can_be_too_many", || {
        let mut all = Processes::of::<EachAlone>(1);
        all.start(&[COMMITS]);
        all.stop()
    })
}
#[test]
fn a_commit_looks_at_very_many_parts() {
    alone("memory::tests::a_commit_looks_at_very_many_parts", || {
        let mut all = Processes::of::<EachAlone>(1);
        all.start(&[MANY_PARTS]);
        all.stop()
    })
}
#[test]
fn a_region_goes_without_memory() {
    alone("memory::tests::a_region_goes_without_memory", || {
        let mut all = Processes::of::<EachAlone>(1);
        all.start(&[WITHOUT_MEMORY]);
        all.stop()
    })
}
#[test]
fn a_page_may_have_changed_meanwhile() {
    alone("memory::tests::a_page_may_have_changed_meanwhile", || {
        let mut all = Processes::of::<EachAlone>(1);
        all.start(&[TOUCHES]);
        all.stop()
    })
}
