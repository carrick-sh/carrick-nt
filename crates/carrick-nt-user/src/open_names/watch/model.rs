//! This file's watch in every order that loom finds for two threads. What the core's operation does is played by [`Waiting`]: the first reason ends it, and its program's hidden thread hears of it then.
extern crate std;
use super::super::{
    OpenNames, TheName,
    model::{Plain, Says, Std, Story},
    news::{self, IN_A_LOG},
};
use super::*;
use crate::changes::{Action, Called, Kinds, News, Stands, What, Whole};
use carrick_nt_abi::FileRights;
use loom::{
    model::Builder,
    sync::{Condvar, Mutex},
    thread,
};
use std::{boxed::Box, cell::Cell, collections::BTreeMap, string::String, sync::Arc, vec::Vec};

/// Why the core says that an operation is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Why {
    TheDoorIsOpen,
    Cancelled,
    TheLastHandleHasGone,
}
struct Waiting {
    why: Mutex<Option<Why>>,
    hears: Condvar,
}
impl Waiting {
    fn new() -> Arc<Waiting> {
        Arc::new(Waiting {
            why: Mutex::new(None),
            hears: Condvar::new(),
        })
    }
    fn ends(&self, why: Why) {
        self.why.lock().expect("nobody fails").get_or_insert(why);
        self.hears.notify_one()
    }
    fn waits(&self) -> Why {
        let mut why = self.why.lock().expect("nobody fails");
        loop {
            match *why {
                Some(why) => return why,
                None => why = self.hears.wait(why).expect("nobody fails"),
            }
        }
    }
}
loom::thread_local! {
    /// This thread has the watch's lock.
    static HAS_THE_LOCK: Cell<bool> = Cell::new(false);
}
/// A door wakes somebody as it goes, and news give back memory. Neither belongs into a hold for which others wait.
fn goes_behind_the_hold() {
    let has_it = HAS_THE_LOCK.try_with(Cell::get).unwrap_or(false);
    assert!(
        !has_it || std::thread::panicking(),
        "something goes in the watch's hold"
    )
}
/// What a program hears of one change.
pub(in super::super) struct Told(String);
impl Drop for Told {
    fn drop(&mut self) {
        goes_behind_the_hold()
    }
}
/// It's opened by being dropped, as the core's are closed.
pub(in super::super) struct Door(Arc<Waiting>);
impl Drop for Door {
    fn drop(&mut self) {
        goes_behind_the_hold();
        // Out of the watch, and not open yet: anything may happen here.
        thread::yield_now();
        self.0.ends(Why::TheDoorIsOpen)
    }
}
pub(in super::super) struct Plays;
impl Watching for Plays {
    type Door = Door;
    /// The way to a new file, and with `-` before it to one that has gone.
    type Piece = Told;
    type Pieces = Vec<Told>;
    fn puts(all: &mut Vec<Told>, piece: Told) {
        all.push(piece)
    }
    fn puts_before(all: &mut Vec<Told>, mut first: Vec<Told>) {
        first.append(all);
        *all = first
    }
}
/// A watch, for all who have it.
#[derive(Clone)]
pub(in super::super) struct AWatch(Arc<Mutex<Watch<Plays>>>);
impl AWatch {
    fn with<R>(&self, run: impl FnOnce(&mut Watch<Plays>) -> R) -> R {
        let mut watch = self.0.lock().expect("nobody fails");
        HAS_THE_LOCK.with(|has| has.set(true));
        let said = run(&mut watch);
        HAS_THE_LOCK.with(|has| has.set(false));
        said
    }
}
impl<T> HasWatch<T> for AWatch {
    type Kind = Plays;
    fn with<R>(&self, _: &mut T, run: impl FnOnce(&mut Watch<Plays>) -> R) -> R {
        AWatch::with(self, run)
    }
}
struct World {
    table: Mutex<OpenNames<Std>>,
    watch: AWatch,
}
struct Names<'a>(&'a World);
impl Table for Names<'_> {
    type Lists = Std;
    fn with<R>(&mut self, run: impl FnOnce(&mut OpenNames<Std>) -> R) -> R {
        run(&mut self.0.table.lock().expect("nobody fails"))
    }
}
const ROOM: UserLength = UserLength::new(64);
/// So long are the news of one file here: three of them fit.
const LEN: NewsLen = NewsLen(20);
fn all_kinds(whole: Whole) -> Watches {
    let kinds = 0x17f;
    let watches = Watches::of(What::EmptyFolder, FileRights::READ, kinds, whole);
    watches.expect("anybody may watch this")
}
/// What a program hears of one read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in super::super) enum Hears {
    These(Vec<String>),
    Ends(ReadEnds),
}
impl Hears {
    fn these(all: &[&str]) -> Hears {
        Hears::These(all.iter().map(|it| String::from(*it)).collect())
    }
    fn of(end: End<Plays>) -> Hears {
        match end.how {
            ReadEnds::With(_) => Hears::These(end.news.iter().map(|it| it.0.clone()).collect()),
            how @ (ReadEnds::WithoutNews
            | ReadEnds::TakenBack
            | ReadEnds::Closed
            | ReadEnds::TheFolderGoes) => {
                assert!(end.news.is_empty(), "{how:?}, and there are news");
                Hears::Ends(how)
            }
        }
    }
}
impl AWatch {
    pub(in super::super) fn new(reader: Reader, whole: Whole) -> AWatch {
        let watch = Watch::new(reader, all_kinds(whole), ROOM);
        AWatch(Arc::new(Mutex::new(watch)))
    }
    /// Somebody has written these.
    pub(in super::super) fn hears(&self, table: &mut impl Table<Lists = Std>, its: Written) {
        brings(self, table, its, |_, tale, watches| {
            let (before, called, action) = match tale.says {
                Says::New(called) => ("", called, Action::New),
                Says::Gone(called) => ("-", called, Action::Gone),
                Says::Is { .. } => panic!("nobody is called otherwise here"),
            };
            let news = News {
                action,
                called: Called::Its,
                kinds: Kinds::FILE_NAMES,
            };
            let stands = if tale.way.is_empty() {
                Stands::Here
            } else {
                Stands::Below
            };
            let piece = || (LEN, Told(std::format!("{before}{}{called}", tale.way)));
            let first = watches.hears(news, stands).then(piece);
            Spelt::These([first, None, None, None, None, None])
        })
    }
    /// Nothing is left for it in the log of its folder.
    pub(in super::super) fn has_all(
        &self,
        table: &mut impl Table<Lists = Std>,
        folder: Option<TheName>,
    ) -> bool {
        let all = table.with(|all| all.all_of(folder));
        let at = self.with(|its| its.at()).expect("it's open");
        at.looks(table, all.expect("there is a log")).is_none()
    }
    /// The last handle goes.
    pub(in super::super) fn closes(&self, table: &mut impl Table) {
        let (reader, _news) = self.with(Watch::closes);
        reader.expect("it's the last one").ends(table)
    }
    /// `Err` is a read that waits.
    fn asks(&self) -> Result<Hears, Arc<Waiting>> {
        self.asks_with(ROOM)
    }
    fn asks_with(&self, room: UserLength) -> Result<Hears, Arc<Waiting>> {
        let waiting = Waiting::new();
        let door = Door(waiting.clone());
        let asked = self.with(|its| its.asks(all_kinds(Whole::Yes), room, door));
        match asked {
            Asks::Begins(behind) => drop(behind),
            Asks::SomebodyWaits(_) => panic!("nobody else waits"),
        }
        // The operation's first try, in the call itself.
        let first_try = *waiting.why.lock().expect("nobody fails");
        match first_try {
            Some(why) => Ok(self.is_over(why)),
            None => Err(waiting),
        }
    }
    /// As the hidden thread does it.
    fn is_over(&self, why: Why) -> Hears {
        let otherwise = match why {
            Why::TheDoorIsOpen => None,
            Why::Cancelled => Some(ReadEnds::TakenBack),
            Why::TheLastHandleHasGone => Some(ReadEnds::Closed),
        };
        let (end, _behind) = self.with(|its| its.is_over(otherwise));
        Hears::of(end)
    }
    pub(in super::super) fn reads(&self) -> Hears {
        match self.asks() {
            Ok(hears) => hears,
            Err(waiting) => self.is_over(waiting.waits()),
        }
    }
    /// So many files, by as many reads as it takes.
    pub(in super::super) fn hears_of(&self, many: usize) -> Vec<String> {
        let mut all = Vec::new();
        while all.len() < many {
            match self.reads() {
                Hears::These(mut news) => all.append(&mut news),
                Hears::Ends(how) => {
                    panic!("each comes once, in order, and not {how:?} after {all:?}")
                }
            }
        }
        all
    }
    /// A read finds nothing, and nobody is left behind.
    pub(in super::super) fn has_no_news(&self) {
        let waiting = match self.asks() {
            Err(waiting) => waiting,
            Ok(hears) => panic!("each comes once, in order, and there is more: {hears:?}"),
        };
        waiting.ends(Why::Cancelled);
        let why = waiting.waits();
        assert_eq!(self.is_over(why), Hears::Ends(ReadEnds::TakenBack))
    }
}
impl World {
    /// Somebody watches the top, and has read once.
    fn new() -> World {
        let none = OpenNames::none(
            Plain(BTreeMap::new()),
            Plain(BTreeMap::new()),
            Plain(BTreeMap::new()),
            Plain(BTreeMap::new()),
            8,
        );
        let table = Mutex::new(none);
        struct Only<'a>(&'a Mutex<OpenNames<Std>>);
        impl Table for Only<'_> {
            type Lists = Std;
            fn with<R>(&mut self, run: impl FnOnce(&mut OpenNames<Std>) -> R) -> R {
                run(&mut self.0.lock().expect("nobody fails"))
            }
        }
        let reader = Reader::begins(&mut Only(&table), None, Whole::Yes, Box::default());
        let watch = AWatch::new(reader.expect("there is room"), Whole::Yes);
        World { table, watch }
    }
    /// `None` if nobody watches.
    fn may_write(&self, called: char) -> Option<Written> {
        let story = Story {
            way: String::new(),
            says: Says::New(called),
        };
        let rooms = [Some(Box::default()), None];
        let [written, _] = news::writes(&mut Names(self), rooms, [Some((None, story)), None]);
        written
    }
    fn writes(&self, called: char) -> Written {
        self.may_write(called).expect("somebody watches")
    }
    fn brings(&self, its: Written) {
        self.watch.hears(&mut Names(self), its)
    }
    fn is_new(&self, called: char) {
        self.brings(self.writes(called))
    }
}
/// One thread does this, and another one that.
fn two(one: fn(&World), other: fn(&World), then: fn(&World)) {
    let mut builder = Builder::new();
    builder.preemption_bound = Some(3);
    builder.check(move || {
        let world = Arc::new(World::new());
        let there = {
            let world = world.clone();
            thread::spawn(move || one(&world))
        };
        other(&world);
        there.join().expect("it ends");
        then(&world)
    })
}
/// A file is new while somebody begins to wait. They hear of it, whoever was first.
#[test]
fn no_read_sleeps_past_its_news() {
    two(
        |world| world.is_new('x'),
        |world| assert_eq!(world.watch.hears_of(1), ["x"]),
        |world| world.watch.has_no_news(),
    )
}
/// Two files are new, and a third one is after the second. Each of the two threads takes along what it finds.
#[test]
fn two_who_bring_news_bring_each_once() {
    two(
        |world| world.is_new('x'),
        |world| {
            world.is_new('y');
            world.is_new('z')
        },
        |world| {
            let heard = world.watch.hears_of(3);
            let at = |called| heard.iter().position(|it| *it == called);
            let all = [at("x"), at("y"), at("z")];
            assert!(
                all.iter().all(Option::is_some) && at("y") < at("z") && heard.len() == 3,
                "each comes once, in order: {heard:?}"
            );
            world.watch.has_no_news()
        },
    )
}
/// A read is taken back as a file is new. The program hears one end, and the next read hears of the file if this one hasn't.
#[test]
fn a_read_that_is_taken_back_loses_nothing() {
    two(
        |world| world.is_new('x'),
        |world| {
            let heard = match world.watch.asks() {
                Ok(heard) => heard,
                Err(waiting) => {
                    waiting.ends(Why::Cancelled);
                    world.watch.is_over(waiting.waits())
                }
            };
            match heard {
                Hears::These(news) => {
                    assert_eq!(news, ["x"]);
                    world.is_new('y')
                }
                Hears::Ends(how) => assert_eq!(how, ReadEnds::TakenBack),
            }
        },
        |world| {
            let heard = match world.watch.asks() {
                Ok(heard) => heard,
                Err(_) => panic!("there is news, and the next read hears it"),
            };
            assert!(
                matches!(&heard, Hears::These(news) if news.len() == 1),
                "the next read hears it: {heard:?}"
            );
            world.watch.has_no_news()
        },
    )
}
/// The folder goes as somebody begins to wait, and nobody waits for it ever after.
#[test]
fn a_folder_that_goes_ends_the_read() {
    two(
        |world| drop(world.watch.with(Watch::goes)),
        |world| assert_eq!(world.watch.reads(), Hears::Ends(ReadEnds::TheFolderGoes)),
        |world| assert_eq!(world.watch.reads(), Hears::Ends(ReadEnds::TheFolderGoes)),
    )
}
/// The news that end a read, and then the folder goes. The read has its news, or hears that the folder goes, but never both and never nothing.
#[test]
fn the_last_news_meet_the_end_of_the_folder() {
    two(
        |world| {
            world.is_new('x');
            drop(world.watch.with(Watch::goes))
        },
        |world| {
            let heard = world.watch.reads();
            let is_news = heard == Hears::these(&["x"]);
            assert!(
                is_news || heard == Hears::Ends(ReadEnds::TheFolderGoes),
                "{heard:?}"
            )
        },
        |world| assert_eq!(world.watch.reads(), Hears::Ends(ReadEnds::TheFolderGoes)),
    )
}
/// Whoever makes a file is ended, and has no memory for its news. Whoever waits hears that something is lost, and never nothing.
#[test]
fn an_ended_program_still_opens_the_door() {
    two(
        |world| {
            let written = world.writes('x');
            brings(&world.watch, &mut Names(world), written, |_, _, _| {
                Spelt::SomeAreLost
            })
        },
        |world| assert_eq!(world.watch.reads(), Hears::Ends(ReadEnds::WithoutNews)),
        |world| world.watch.has_no_news(),
    )
}
/// The last handle goes as somebody brings news. The read has one end, nobody is counted any more, and whoever is late with news finds nobody.
#[test]
fn the_last_handle_goes_as_news_come() {
    two(
        |world| {
            if let Some(written) = world.may_write('x') {
                world.brings(written)
            }
        },
        |world| {
            let asked = world.watch.asks();
            if let Err(waiting) = &asked {
                waiting.ends(Why::TheLastHandleHasGone)
            }
            let (reader, _news) = world.watch.with(Watch::closes);
            reader.expect("it's the last one").ends(&mut Names(world));
            let heard = match asked {
                Ok(heard) => heard,
                Err(waiting) => world.watch.is_over(waiting.waits()),
            };
            let is_news = heard == Hears::these(&["x"]);
            assert!(
                is_news || heard == Hears::Ends(ReadEnds::Closed),
                "{heard:?}"
            )
        },
        |world| {
            assert!(world.may_write('y').is_none(), "nobody watches any more");
            let is_empty = world.watch.with(|its| its.news.is_empty());
            assert!(is_empty, "news have come after the last handle")
        },
    )
}
/// A second read doesn't get in line.
#[test]
fn only_one_read_waits() {
    loom::model(|| {
        let world = World::new();
        let Err(waiting) = world.watch.asks() else {
            panic!("there is nothing yet")
        };
        let door = Door(Waiting::new());
        let second = world
            .watch
            .with(|its| its.asks(all_kinds(Whole::Yes), ROOM, door));
        assert!(
            matches!(second, Asks::SomebodyWaits(_)),
            "a second read waits"
        );
        drop(second);
        world.is_new('x');
        assert_eq!(world.watch.is_over(waiting.waits()), Hears::these(&["x"]));
        world.watch.has_no_news()
    })
}
/// More is new than fits into the log before anybody brings it, and then more than may be kept. Each time the next read hears that something is lost, and the one after that hears what is new.
#[test]
fn a_slow_reader_hears_that_news_are_lost() {
    loom::model(|| {
        let world = World::new();
        let lost = Hears::Ends(ReadEnds::WithoutNews);
        let last = (0..=IN_A_LOG).map(|_| world.writes('x')).last();
        world.brings(last.expect("there are some"));
        assert_eq!(world.watch.reads(), lost);
        for called in ['a', 'b', 'c', 'd'] {
            world.is_new(called)
        }
        assert_eq!(world.watch.reads(), lost);
        world.is_new('y');
        assert_eq!(world.watch.hears_of(1), ["y"]);
        // A waiting read is ended by it too.
        let Err(waiting) = world.watch.asks() else {
            panic!("nothing is left")
        };
        let last = (0..=IN_A_LOG).map(|_| world.writes('x')).last();
        world.brings(last.expect("there are some"));
        assert_eq!(world.watch.is_over(waiting.waits()), lost)
    })
}
/// News that come back lie before those that came later, and if all together are too much, all are lost.
#[test]
fn news_that_come_back_are_the_first_ones() {
    fn comes_back(later: &'static [char], heard: Hears) {
        loom::model(move || {
            let world = World::new();
            let Err(waiting) = world.watch.asks() else {
                panic!("there is nothing yet")
            };
            waiting.ends(Why::Cancelled);
            world.is_new('x');
            later.iter().for_each(|called| world.is_new(*called));
            let why = waiting.waits();
            assert_eq!(world.watch.is_over(why), Hears::Ends(ReadEnds::TakenBack));
            assert_eq!(
                world.watch.asks_with(UserLength::new(1_024)).ok(),
                Some(heard.clone()),
                "that is more than may be kept, or less"
            );
            world.watch.has_no_news()
        })
    }
    comes_back(&['y', 'z'], Hears::these(&["x", "y", "z"]));
    comes_back(&['y', 'z', 'w'], Hears::Ends(ReadEnds::WithoutNews))
}
/// More is kept than the next read has room for. It hears that something is lost, and the one after that waits.
#[test]
fn a_read_with_less_room_hears_that_news_are_lost() {
    loom::model(|| {
        let world = World::new();
        world.is_new('x');
        world.is_new('y');
        let Ok(heard) = world.watch.asks_with(UserLength::new(LEN.0)) else {
            panic!("news are kept, and a read waits")
        };
        assert_eq!(heard, Hears::Ends(ReadEnds::WithoutNews));
        world.watch.has_no_news()
    })
}
/// A read has found news, and is taken back before its call has tried the door. The next one hears them.
#[test]
fn a_read_that_finds_news_and_is_taken_back_loses_nothing() {
    loom::model(|| {
        let world = World::new();
        world.is_new('x');
        let door = Door(Waiting::new());
        let asked = world
            .watch
            .with(|its| its.asks(all_kinds(Whole::Yes), ROOM, door));
        assert!(matches!(asked, Asks::Begins(_)), "nobody else waits");
        drop(asked);
        let heard = world.watch.is_over(Why::Cancelled);
        assert_eq!(heard, Hears::Ends(ReadEnds::TakenBack));
        assert_eq!(world.watch.hears_of(1), ["x"])
    })
}
