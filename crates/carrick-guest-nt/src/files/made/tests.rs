//! What no program can make happen yet, or not for certain: a file that goes to another folder while it's open, somebody who ends in the middle of a long search for a name, and how much all of it takes.
extern crate std;
use super::{super::bytes::OneWrite, *};
use crate::{
    fake::{MIDDLE, Processes, S, Shared, nobody_stops, plenty},
    memory::{self, Kept as KeptPages, Kind as Region, Regions},
    objects,
    threads::ThreadNr,
};
use carrick_arch::{PAGE, Pages, UserVa, VaRange};
use carrick_files::{IfThere, Target, WriteAt, WriteTo};
use carrick_kernel::{CpuSet, Kill, Kinds, Process};
use carrick_ladder::alone::alone;
use carrick_mem::TakeError;
use carrick_nt_abi::{FileShares, PageKind, Protection};
use carrick_nt_user::{
    changes::{Leaves, Writes},
    file_locks::{Holds, Part},
};
use carrick_sync::{Gate, SizeL, State, Top};
use carrick_wire::CpuId;
use std::{format, string::String, sync::Mutex, vec, vec::Vec};

const AT: u64 = 0x5000_0000;
/// So many pages of a program are there, from `AT` on.
const MAPPED: usize = 4;
const PATH: PathOf = PathOf {
    letter: b'a' as u16,
    names: 5,
    deep: 1,
};
/// Where a program ends in the middle of its write: with so many pages in, or as it has to give one more.
#[derive(Clone, Copy, PartialEq, Eq)]
enum When {
    /// It still has to give the page, and hears there that it has been ended.
    Before,
    /// The page is there, and the file asks before the next one.
    After,
}
/// How many such moments there are until then.
static ENDS: Mutex<Option<(When, usize)>> = Mutex::new(None);
type Both = (Ref<Process<S>>, Ref<File<S>>);
/// Whoever ends in the middle, and the open that another program has too.
static SHARED: Mutex<Option<Both>> = Mutex::new(None);
/// It has all its turns, and another one waits for them. Whether it's here that it ends.
fn ends_here(at: &mut At<'_, SizeL>, when: When) -> bool {
    let mut ends = ENDS.lock().expect("nobody failed");
    match &mut *ends {
        Some((its, left)) if *its == when => {
            *left -= 1;
            if *left > 0 {
                return false;
            }
        }
        _ => return false,
    }
    *ends = None;
    drop(ends);
    MIDDLE.is_reached();
    let shared = SHARED.lock().expect("nobody failed");
    let (process, _) = shared.as_ref().expect("it has said who it is");
    process.end(at, Kill::Asked);
    true
}
/// The next page of a program should go into its write, and isn't there: another of its threads is changing the program's memory. So it waits for that, and hears there that it has been ended. Here
/// nobody changes anything, and the end comes all the same.
pub(in crate::files) fn ends_before_a_page<S: Sys>(
    at: &mut At<'_, SizeL>,
    me: &Current<'_, S>,
) -> Result<(), AccessError> {
    if ends_here(at, When::Before) {
        me.word().alive().map_err(AccessError::Killed)?
    }
    Ok(())
}
/// A page is in, and the file asks before the next one whether the program goes on.
pub(in crate::files) fn ends_after_a_page(at: &mut At<'_, SizeL>) {
    ends_here(at, When::After);
}
/// The one that has the open too may go on. It sleeps until then, so it never has the CPU that the other one needs to come so far.
struct IsOpen(bool);
impl State for IsOpen {
    type Shared = ();
    type Want = ();
    type Got = ();
    const NAME: &'static str = "a file that another one opens";
    fn ready(&self, _: &(), _: &()) -> bool {
        self.0
    }
    fn take(&mut self, _: &(), _: &()) {}
}
struct Names(Nt<S>, Gate<IsOpen, ObjectL, S>);
impl Names {
    fn tree(&'static self, cx: &mut Cx<'_, S>) -> Result<Node<S>, StartError> {
        grown(
            cx,
            &self.0,
            Limits {
                files: None,
                bytes: None,
            },
        )
    }
    fn makes(cx: &mut Cx<'_, S>, folder: &Node<S>, its: &str, kind: NewKind<'_>) -> Node<S> {
        let new = New {
            name: Name::new(its.as_bytes()).expect("a name"),
            kind,
            runnable: false,
            owner: OwnerBytes::ZERO,
            stamps: Stamps::default(),
        };
        let by = &us(&cx.me);
        let made = folder.make(&mut cx.at, by, new, Until::default(), &mut |_, _| Ok(()));
        match made {
            Ok(Made::New(its)) => its,
            _ => unreachable!("nobody has made {its}"),
        }
    }
    /// The path of an open file, or why there is none.
    fn path(cx: &mut Cx<'_, S>, file: &Node<S>, above: &Node<S>) -> Result<String, Early> {
        let listed = Listed {
            above: above.clone(),
            place: Lies::ByItsNumber,
        };
        let len = PATH.names as usize * 2;
        let to = range(AT, len).expect("a place");
        goes_up(cx, &nobody_stops(), (file, Some(&listed), None), PATH, to)?;
        let mut all = vec![0u8; len];
        let mut from = Transfer::new(&cx.space, range(AT, len).expect("a place"));
        let got = from.get(&mut cx.at, &cx.me, &Racy::of(&mut all));
        got.expect("it's there");
        let mut units = Cursor::new(&all);
        let units: Vec<_> = iter::from_fn(|| units.take::<u16>()).collect();
        Ok(String::from_utf16(&units).expect("a text"))
    }
    /// Its name is found wherever it lies in the list, and as it's called now.
    fn moves(&'static self, cx: &mut Cx<'_, S>) -> Result<(), StartError> {
        let root = self.tree(cx)?;
        let other = Self::makes(cx, &root, "other", NewKind::Folder);
        for nth in 0..3 * IN_ONE_STRETCH {
            Self::makes(cx, &root, &format!("n{nth}"), NewKind::File);
        }
        let file = Self::makes(cx, &root, "last", NewKind::File);
        let path = Self::path(cx, &file, &root);
        assert_eq!(path.ok().as_deref(), Some(r"\last"), "behind all others");
        let goes = |cx: &mut Cx<'_, S>, folder: &Node<S>, from: &str, to: &str| {
            let to = Target {
                folder,
                name: Name::new(to.as_bytes()).expect("a name"),
                there: IfThere::Refuse,
                stamps: Stamps::default(),
            };
            let from = Name::new(from.as_bytes()).ok();
            let by = &us(&cx.me);
            let done = root.rename(&mut cx.at, by, from, to, Until::default(), &mut |_, _| {
                Ok(())
            });
            done.expect("nobody is in the way")
        };
        goes(cx, &root, "last", "news");
        let path = Self::path(cx, &file, &root);
        assert_eq!(path.ok().as_deref(), Some(r"\news"), "its new name");
        Self::makes(cx, &root, "last", NewKind::File);
        goes(cx, &other, "news", "away");
        let path = Self::path(cx, &file, &root);
        let gone = Err(NtStatus::STATUS_OBJECT_NAME_NOT_FOUND);
        let is = path.map_err(|why| match why {
            Early::Refused(why) => why,
            Early::Unwritten | Early::Dying | Early::Moved => unreachable!("nobody ends it"),
        });
        assert_eq!(
            is, gone,
            "it lies in another folder, and hears of a name in this one"
        );
        cx.process().end(&mut cx.at, Kill::Asked);
        let over = matches!(Self::path(cx, &file, &root), Err(Early::Dying));
        assert!(over, "it has looked at all names, and nobody wants one");
        Ok(())
    }
    /// Somebody writes to a file that another one has open, and makes it shorter in the middle of a read.
    fn grows(&'static self, cx: &mut Cx<'_, S>) -> Result<(), StartError> {
        let root = self.tree(cx)?;
        let node = Self::makes(cx, &root, "f", NewKind::File);
        let mine = nobody_stops();
        let session = Session::new(&self.0, &mut cx.at)?;
        let (rights, shares) = (FileRights::TO_READ, FileShares::ALL);
        let asked = FileAsked::to_open(rights, shares, OpenOptions::WAITS);
        let here = begins_at(cx, &mine, node.clone(), None);
        let file =
            here.and_then(|here| asked::is_open(cx, (&self.0, &session), &here, (rights, asked)));
        let Ok(file) = file else {
            unreachable!("nobody else has it")
        };
        let handle = Object::File(file.clone());
        handle.one_more(&mut cx.at).expect("its first handle");
        let empty = file.takes(cx, &mine, None, (None, 8));
        assert!(matches!(empty, Ok((0, 0))), "it's empty");
        let text = b"0123456789";
        let room = range(AT, text.len()).expect("a place");
        let mut to = Transfer::new(&cx.space, room);
        let put = to.put_bytes(&mut cx.at, &cx.me, text);
        put.expect("it's there");
        let to = WriteTo {
            at: WriteAt::End,
            most: u64::MAX,
            times: &NewTimes::default,
        };
        let mut from = Transfer::new(&cx.space, room);
        let by = &us(&cx.me);
        let wrote = node.write(&mut cx.at, by, to, &mut from, Until::default());
        assert_eq!(wrote.expect("there is room").count, text.len());
        let (from, some) = file
            .takes(cx, &mine, None, (None, 8))
            .ok()
            .expect("it's open");
        assert_eq!(
            (from, some),
            (0, 8),
            "somebody has written since it was opened"
        );
        let cut = node.cut(
            &mut cx.at,
            &us(&cx.me),
            (3, &NewTimes::default),
            Until::default(),
            &mut |_, _| Ok(()),
        );
        cut.expect("nobody has it mapped");
        let to = range(AT + 64, some).expect("a place");
        let came = bytes::copy(cx, &mine, &node, from, to).ok();
        assert_eq!(came, Some(3), "somebody has made it shorter meanwhile");
        // The place counts from where it is, also behind the end.
        let next = file.takes(cx, &mine, None, (None, 8));
        assert!(matches!(next, Ok((8, 0))), "nothing is there any more");
        assert!(objects::let_go(cx, handle).is_ok(), "it closes");
        Ok(())
    }
    /// A new file that is open for reads and writes, and the handle that keeps it so.
    fn opens(&'static self, cx: &mut Cx<'_, S>) -> Result<Ref<File<S>>, StartError> {
        let root = self.tree(cx)?;
        let node = Self::makes(cx, &root, "f", NewKind::File);
        let session = Session::new(&self.0, &mut cx.at)?;
        let (rights, shares) = (FileRights::READ.with(FileRights::WRITE), FileShares::ALL);
        let asked = FileAsked::to_open(rights, shares, OpenOptions::WAITS);
        let here = begins_at(cx, &nobody_stops(), node, None);
        let file =
            here.and_then(|here| asked::is_open(cx, (&self.0, &session), &here, (rights, asked)));
        let Ok(file) = file else {
            unreachable!("nobody else has it")
        };
        let handle = Object::File(file.clone());
        handle.one_more(&mut cx.at).expect("its first handle");
        Ok(file)
    }
    /// A thread is in a call for a lock as another one closes the last handle.
    fn locks(&'static self, cx: &mut Cx<'_, S>) -> Result<(), StartError> {
        let file = self.opens(cx)?;
        let here = Part::new(0, 1).expect("it has a last byte");
        let wants = |cx: &mut Cx<'_, S>, its: &File<S>| {
            let done = its.locks(&mut cx.at, ThreadNr::FIRST, (here, Holds::Shared));
            done.map_err(|why| match why {
                Early::Refused(why) => why,
                Early::Unwritten | Early::Dying | Early::Moved => unreachable!("nobody ends it"),
            })
        };
        assert_eq!(wants(cx, &file), Ok(()), "nobody has it");
        // The call has found the open, and the last handle goes before the lock is there.
        locks::tests::closes_it_in_the_next_call();
        let closed = Err(NtStatus::STATUS_INVALID_HANDLE);
        assert_eq!(wants(cx, &file), closed, "its handle has gone");
        let is_empty = (file.session.locks).with(&mut cx.at, |all, _| all.is_empty());
        assert!(is_empty, "nobody has a handle, and the file is locked");
        Ok(())
    }
    fn writes(cx: &mut Cx<'_, S>, file: &File<S>, pages: usize) -> Result<usize, Early> {
        let its = OneWrite {
            file,
            what: Writes::AtTheHandle,
            whose: None,
            from: range(AT, pages * PAGE).expect("a place"),
            times: &NewTimes::default,
        };
        bytes::writes(cx, &nobody_stops(), &its)
    }
    fn is(cx: &mut Cx<'_, S>, file: &File<S>) -> (u64, u64) {
        let attr = file.node.attr(&mut cx.at, &us(&cx.me), Until::default());
        let len = attr.expect("it's there").size;
        let place = file.place(cx, &nobody_stops());
        (len, place.ok().expect("nobody has the turn"))
    }
    /// Another thread takes the last pages away in the middle of a write.
    fn loses(&'static self, cx: &mut Cx<'_, S>) -> Result<(), StartError> {
        let file = self.opens(cx)?;
        let page = PAGE as u64;
        assert_eq!(Self::writes(cx, &file, 1).ok(), Some(PAGE));
        let half = Self::writes(cx, &file, MAPPED + 2);
        let wrong = NtStatus::STATUS_INVALID_USER_BUFFER;
        assert!(matches!(half, Err(Early::Refused(why)) if why == wrong));
        let in_it = 1 + MAPPED as u64;
        let now = Self::is(cx, &file);
        assert_eq!(
            now,
            (in_it * page, page),
            "what was there is in, and no handle moves"
        );
        assert!(objects::let_go(cx, Object::File(file)).is_ok(), "it closes");
        Ok(())
    }
    /// It ends after it has entered the table, and before the file is empty.
    fn empties(&'static self, cx: &mut Cx<'_, S>) -> Result<(), StartError> {
        let file = self.opens(cx)?;
        assert_eq!(Self::writes(cx, &file, 1).ok(), Some(PAGE));
        let session = Session::new(&self.0, &mut cx.at)?;
        let attr = file.node.attr(&mut cx.at, &us(&cx.me), Until::default());
        let attr = attr.expect("it's there");
        let asked = FileAsked::to_open(FileRights::TO_READ, FileShares::ALL, OpenOptions::WAITS);
        let rooms = rooms(&mut cx.at)?;
        let mut opening = Opening::new(asked.claims(), Leaves::AsItIs, Empties::Yes, rooms);
        let meets = Meets::There(the_file(attr.id), None);
        let looked = opening.looks(&mut session.table(&mut cx.at), meets, &Stands::AtTheTop);
        assert!(looked.is_ok(), "nobody else is there");
        let open = opening.done(&mut session.table(&mut cx.at));
        let open = open.and_then(Result::ok).expect("nobody else is there");
        cx.process().end(&mut cx.at, Kill::Asked);
        let with = (&*session, &nobody_stops());
        let emptied = is_written_over(cx, with, &file.node, open, asked);
        assert!(matches!(emptied, Err(Early::Dying)), "it has been ended");
        let after = file.node.attr(&mut cx.at, &us(&cx.me), Until::default());
        let len = after.expect("it's there").size;
        assert_eq!(len, PAGE as u64, "the file is as it was");
        let alone = (FileRights::TO_READ, FileShares::NOTHING);
        let comes = session.may_come(cx, (&file.node, attr.id), alone);
        assert_eq!(comes, Ok(()), "nobody has it open any more");
        assert!(objects::let_go(cx, Object::File(file)).is_ok(), "it closes");
        Ok(())
    }
    /// It ends in the middle of its write, and another one has the same open.
    fn ends_midway(
        &'static self,
        cx: &mut Cx<'_, S>,
        ends: (When, usize),
    ) -> Result<(), StartError> {
        assert!(cx.may_run_on(CpuSet::only(CpuId(0))), "there is this CPU");
        let file = self.opens(cx)?;
        *SHARED.lock().expect("nobody failed") = Some((cx.process().clone(), file.clone()));
        *ENDS.lock().expect("nobody failed") = Some(ends);
        MIDDLE.holds_the_next();
        self.1.with(&mut cx.at, |its, _| its.0 = true);
        let end = Self::writes(cx, &file, MAPPED);
        if ends.0 == When::Before {
            let hears = matches!(end, Err(Early::Dying));
            assert!(hears, "it hears of its end as it gives a page")
        }
        assert!(cx.me.word().alive().is_err(), "it has been ended");
        Ok(())
    }
    fn goes_on(&'static self, cx: &mut Cx<'_, S>) -> Result<(), StartError> {
        assert!(cx.may_run_on(CpuSet::only(CpuId(1))), "there is this CPU");
        let came = (self.1).wait(&mut cx.at, &cx.me, (), Until::default());
        assert!(came.is_ok(), "nobody ends this one");
        MIDDLE.has_one();
        let shared = || SHARED.lock().expect("nobody failed");
        let theirs = shared().as_ref().map(|(_, file)| file.clone());
        let file = theirs.expect("the other one has opened it");
        MIDDLE.lets_go();
        assert_eq!(
            Self::writes(cx, &file, 1).ok(),
            Some(PAGE),
            "its turn comes"
        );
        // Here, because a file goes in parts.
        let gone = shared().take();
        drop(gone);
        let three = 3 * PAGE as u64;
        let now = Self::is(cx, &file);
        assert_eq!(
            now,
            (three, three),
            "two pages were in, and this one is behind them"
        );
        assert!(objects::let_go(cx, Object::File(file)).is_ok(), "it closes");
        Ok(())
    }
    /// What a container has of names and files is its own memory, and goes with them.
    fn counts(&'static self, cx: &mut Cx<'_, S>) -> Result<(), StartError> {
        let held = |cx: &Cx<'_, S>| cx.process().container().tally().held();
        let before = held(cx);
        let root = self.tree(cx)?;
        for nth in 0..200 {
            Self::makes(cx, &root, &format!("{nth:0200}"), NewKind::File);
        }
        let now = held(cx).0 - before.0;
        // Each name alone has 200 bytes.
        assert!(
            now >= 200 * 200 / 4096,
            "200 files take {now} pages of the container"
        );
        drop(root);
        // It goes in parts, as at the end of each call.
        carrick_kernel::finishes::<S>(&mut cx.at.lend());
        assert_eq!(held(cx), before, "a folder has gone, and still counts");
        Ok(())
    }
}
impl Shared for Names {
    fn new(kinds: &Kinds<S>, at: &mut At<'_, Top>) -> Result<Self, TakeError> {
        Ok(Names(Nt::new(kinds, at)?, Gate::new(IsOpen(false))))
    }
    fn does(&'static self, cx: &mut Cx<'_, S>, what: &[u8]) -> Result<(), StartError> {
        let start = UserVa::new(AT).expect("a place");
        let pages = Pages(MAPPED);
        let there = (VaRange { start, pages }, Protection::of(PageKind::Write));
        let regions = KeptPages::new(plenty(&mut cx.at)?);
        memory::put(cx, &regions, there, Some(Region::Own))?;
        let end = match what {
            b"moves" => self.moves(cx),
            b"grows" => self.grows(cx),
            b"loses" => self.loses(cx),
            b"locks" => self.locks(cx),
            b"empties" => self.empties(cx),
            b"ends after a page" => self.ends_midway(cx, (When::After, 2)),
            b"ends before a page" => self.ends_midway(cx, (When::Before, 3)),
            b"goes on" => self.goes_on(cx),
            _ => self.counts(cx),
        };
        regions.with(&mut cx.at, |all, _| *all = Regions::none());
        end
    }
}
fn does(what: &[u8]) {
    let mut all = Processes::of::<Names>(1);
    all.start(what);
    all.stop();
}
/// Nobody can rename anything yet. Whoever builds that reads here what an open file says of its name then: the truth or nothing.
#[test]
fn a_file_that_has_moved_says_no_wrong_name() {
    let name = "files::made::tests::a_file_that_has_moved_says_no_wrong_name";
    alone(name, || does(b"moves"))
}
#[test]
fn a_read_finds_what_is_there_by_then() {
    let name = "files::made::tests::a_read_finds_what_is_there_by_then";
    alone(name, || does(b"grows"))
}
/// A program is ended while it opens a file to empty it.
#[test]
fn a_file_that_isnt_emptied_is_closed() {
    let name = "files::made::tests::a_file_that_isnt_emptied_is_closed";
    alone(name, || does(b"empties"))
}
/// Nothing of it goes again, and the program hears that its buffer is wrong.
#[test]
fn a_write_whose_bytes_go_away_moves_no_handle() {
    let name = "files::made::tests::a_write_whose_bytes_go_away_moves_no_handle";
    alone(name, || does(b"loses"))
}
/// Nobody could ever unlock it then.
#[test]
fn a_lock_never_comes_behind_the_close() {
    let name = "files::made::tests::a_lock_never_comes_behind_the_close";
    alone(name, || does(b"locks"))
}
/// What is in stays in, and the handle is behind it. Whoever else has the handle waits for the turn, and gets it.
fn a_write_ends(name: &str, how: &'static [u8]) {
    alone(name, || {
        let mut all = Processes::of::<Names>(2);
        all.start(b"goes on");
        all.start(how);
        all.stop();
    })
}
#[test]
fn a_write_that_is_cut_off_leaves_the_turn() {
    let name = "files::made::tests::a_write_that_is_cut_off_leaves_the_turn";
    a_write_ends(name, b"ends after a page")
}
/// The program hears of its end while it waits for its own memory.
#[test]
fn a_write_that_ends_at_its_own_bytes_leaves_the_place_behind_them() {
    let name =
        "files::made::tests::a_write_that_ends_at_its_own_bytes_leaves_the_place_behind_them";
    a_write_ends(name, b"ends before a page")
}
#[test]
fn names_count_for_their_container() {
    let name = "files::made::tests::names_count_for_their_container";
    alone(name, || does(b"counts"))
}
/// A name of a program is a text for the core, and not longer than any there.
#[test]
fn a_name_is_a_text() {
    let units = |its: &str| -> Vec<u16> { its.encode_utf16().collect() };
    let mut to = [0; Name::LONGEST];
    let long = "n".repeat(255);
    // Three bytes each.
    let wide = "\u{20ac}".repeat(85);
    for its in ["a", "\u{e4}\u{20ac}\u{1f600}", &long, &wide] {
        let name = in_bytes(&units(its), &mut to);
        assert_eq!(name.map(|its| its.bytes()), Some(its.as_bytes()), "{its}")
    }
    for its in [
        units(&format!("{long}n")),
        units(&format!("{wide}n")),
        vec![0xd83d],
        vec![0xde00, 0x61],
        vec![],
    ] {
        assert!(in_bytes(&its, &mut to).is_none(), "{its:x?}")
    }
}
