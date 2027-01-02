//! How long the table and each watch have their locks if very much is open and as many watch as may. Steps are entries of lists that a hold goes past, and they are the same on every machine. The kernel stops if a hold has more than 6,000, and that is what this waits for.
extern crate std;
use super::*;
use crate::{
    fake::{Processes, S, Shared},
    nt::Nt,
    open_names::{name_room, rooms},
};
use carrick_kernel::Kinds;
use carrick_ladder::alone::alone;
use carrick_mem::Vacant;
use carrick_nt_abi::FileShares;
use carrick_nt_user::{
    Claim,
    changes::{Leaves, What, Whole},
    open_names::{Empties, Entry as EntryNr, Meets, Opening, TheFile, news::is_found},
};
use carrick_sync::{Top, TreeL};
use carrick_wire::StartError;
use std::{string::String, vec::Vec};

/// Somebody has all of these open. A table may have a few more, and those are for the way down.
const OPEN: u32 = 65_000;
/// How many folders are above the one in which something happens.
const DEEP: u32 = 200;
/// As many as may watch one folder, and as many as may watch all below one.
const WATCHES: u32 = 64;
/// So many changes are told in one hold of the tree. In truth it's one, and the tree needs nearly all of the hold itself.
const AT_ONCE: usize = 20;
const LONG: UserLength = UserLength::new(4_096);

/// A hold that other trees would have around this.
struct ATree;
impl Law for ATree {
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}
fn nth(n: u32) -> TheName {
    TheName {
        file: TheFile {
            tree: 1,
            nr: u64::from(n.wrapping_mul(40_503) % 65_536) + 1,
        },
        entry: EntryNr(u64::from(n) + 1),
    }
}
fn folder(n: u32) -> TheName {
    TheName {
        file: TheFile {
            tree: 2,
            nr: u64::from(n) + 1,
        },
        entry: EntryNr(u64::from(100_000 + n)),
    }
}
fn watches(
    kind: &'static Nt<S>,
    cx: &mut Cx<'_, S>,
    session: &Ref<Session<S>>,
    (at, whole): (Option<TheName>, Whole),
) -> Result<Ref<Watched<S>>, StartError> {
    let watches = Watches::of(What::EmptyFolder, FileRights::TO_READ, 0x17f, whole);
    let watches = watches.expect("a program may ask for that");
    let place = Vacant::new(&mut cx.at)?;
    let log = a_log(cx, session).expect("there is memory");
    let table = &mut session.table(&mut cx.at);
    let reader = Reader::begins(table, at, whole, log);
    let reader = reader.expect("so many may watch");
    let key = reader.key();
    let taken = session.takes(Amount::ONE).expect("there is room");
    let of = ((reader, Above::Nothing), (watches, LONG));
    let new = Watched::new(session, of.0, of.1, taken);
    let new = Ref::new(&mut cx.at, &kind.news.watched, new)?;
    let by = &mut InCall { cx, session };
    if let Some(written) = is_found(by, key, place, new.clone()) {
        hears(by, &new, written)
    }
    Ok(new)
}
struct Many(Nt<S>);
impl Many {
    fn happens(
        &'static self,
        cx: &mut Cx<'_, S>,
        session: &Ref<Session<S>>,
    ) -> Result<(), StartError> {
        let story = Story {
            happens: Happens::Comes(What::File),
            its: Bytes::new(&mut cx.at, b"new")?,
            _taken: session.takes(Amount::ONE).expect("there is room"),
        };
        let story = Ref::new(&mut cx.at, &self.0.news.stories, story)?;
        let mut ready: Vec<_> = (0..AT_ONCE)
            .map(|_| Ready {
                folder: Some(folder(DEEP - 1)),
                tale: Tale {
                    story: Some(story.clone()),
                    up: 0,
                    way: None,
                },
                log: a_log(cx, session),
            })
            .collect();
        let tree = Locked::<_, TreeL, S>::new(ATree);
        let mut written = None;
        tree.with(&mut cx.at, |_, at| {
            for ready in &mut ready {
                let log = ready.log.take();
                let its = (ready.folder, ready.tale.clone());
                let [new, _] = news::writes(&mut session.table(at), [log, None], [Some(its), None]);
                written = new
            }
        });
        let written = written.expect("somebody watches");
        assert!(written.goes_further());
        news::goes_up(
            &mut InCall { cx, session },
            written,
            |_, _| None,
            |by| a_log(by.cx, session),
            |by, watched: Ref<Watched<S>>, its| hears(by, &watched, its),
        );
        Ok(())
    }
}
impl Shared for Many {
    fn new(kinds: &Kinds<S>, at: &mut At<'_, Top>) -> Result<Self, TakeError> {
        Nt::new(kinds, at).map(Many)
    }
    fn does(&'static self, cx: &mut Cx<'_, S>, _: &[u8]) -> Result<(), StartError> {
        let session = Session::new(&self.0, &mut cx.at)?;
        let mut open = Vec::new();
        let mut opens = |cx: &mut Cx<'_, S>, name: TheName, stands: &Stands| {
            let claim = Claim::of(FileRights::READ, FileShares::READING);
            let room = rooms(&mut cx.at).expect("there is memory");
            let mut opening = Opening::new(claim, Leaves::AsItIs, Empties::No, room);
            let table = &mut session.table(&mut cx.at);
            let meets = Meets::There(name.file, Some(name.entry));
            let _ = opening.looks(table, meets, stands);
            let done = opening.done(table).expect("there was a look");
            open.push(done.expect("there is room"))
        };
        for n in 0..OPEN {
            opens(cx, nth(n), &Stands::AtTheTop)
        }
        let mut stands = Stands::AtTheTop;
        for n in 0..DEEP {
            let mut room = name_room(&mut cx.at)?;
            let went = stands.goes_on(&mut session.table(&mut cx.at), &mut room, folder(n));
            assert_eq!(went, Ok(()))
        }
        opens(cx, folder(DEEP), &stands);
        let mut all = Vec::new();
        for _ in 0..WATCHES {
            for of in [(Some(folder(DEEP - 1)), Whole::No), (None, Whole::Yes)] {
                all.push(watches(&self.0, cx, &session, of)?)
            }
        }
        // More than a log has room for.
        for _ in 0..news::IN_A_LOG + 4 {
            self.happens(cx, &session)?
        }
        for watched in all {
            watched.closes(&mut cx.at.lend())
        }
        stands.ends(&mut session.table(&mut cx.at));
        for open in open {
            let table = &mut session.table(&mut cx.at);
            let left = carrick_nt_user::open_names::Closing::begins(table, open);
            assert!(left.is_none(), "no name goes")
        }
        Ok(())
    }
}
#[test]
fn news_take_short_holds_also_if_the_table_is_full() {
    alone(
        "files::news::tests::news_take_short_holds_also_if_the_table_is_full",
        || {
            let mut all = Processes::with_memory::<Many>(1, 128);
            all.start(&[]);
            all.stop()
        },
    )
}

/// Two files are new, one in a folder and one above that. Whoever made the first takes both up, because the other one isn't on its way yet.
struct Two(Nt<S>);
impl Shared for Two {
    fn new(kinds: &Kinds<S>, at: &mut At<'_, Top>) -> Result<Self, TakeError> {
        Nt::new(kinds, at).map(Two)
    }
    fn does(&'static self, cx: &mut Cx<'_, S>, _: &[u8]) -> Result<(), StartError> {
        let session = &Session::new(&self.0, &mut cx.at)?;
        let taken = || session.takes(Amount::ONE).expect("there is room");
        let mut stands = Stands::AtTheTop;
        for n in 0..3 {
            let mut room = name_room(&mut cx.at)?;
            let went = stands.goes_on(&mut session.table(&mut cx.at), &mut room, folder(n));
            assert_eq!(went, Ok(()))
        }
        let watched = watches(&self.0, cx, session, (None, Whole::Yes))?;
        let mut all = Array::new();
        all.reserve(&mut cx.at, 3)?;
        for name in [&b"c"[..], b"b", b"a"] {
            all.push(Bytes::new(&mut cx.at, name)?).ok().expect("room")
        }
        let names = Names::new(all, session).expect("there is room");
        let names = Ref::new(&mut cx.at, &self.0.news.names, names)?;
        let comes = |cx: &mut Cx<'_, S>, to: u32, its: &[u8]| {
            let story = Story {
                happens: Happens::Comes(What::File),
                its: Bytes::new(&mut cx.at, its)?,
                _taken: taken(),
            };
            let tale = Tale {
                story: Some(Ref::new(&mut cx.at, &self.0.news.stories, story)?),
                ..Tale::without_memory()
            };
            let log = a_log(cx, session);
            let table = &mut session.table(&mut cx.at);
            let [its, _] = news::writes(table, [log, None], [Some((Some(folder(to)), tale)), None]);
            Ok::<_, StartError>(its.expect("somebody watches"))
        };
        let _still_to_go_up = comes(cx, 1, b"other")?;
        let first = comes(cx, 2, b"one")?;
        climbs(&mut InCall { cx, session }, Some(&names), first);
        let (reader, mut news) = (watched.its).with(&mut cx.at, |its, _| its.watch.closes());
        let mut heard = Vec::new();
        while let Some(Piece(one)) = news.pop() {
            let name: Vec<u16> = one.name.iter().rev().copied().collect();
            heard.push(String::from_utf16(&name).expect("letters"))
        }
        // The last one comes first. Each of the two has changed its folder too.
        let all = [r"a\b\c", r"a\b\c\one", r"a\b", r"a\b\other"];
        assert_eq!(heard, all, "each by its own way");
        // And they count by how long they are.
        let mut long = Array::new();
        long.reserve(&mut cx.at, 200)?;
        for _ in 0..200 {
            long.push(Bytes::new(&mut cx.at, &[b'n'; 255])?)
                .ok()
                .expect("room")
        }
        let before = session.records.now();
        let long = Names::new(long, session).expect("there is room");
        let more = session.records.now() - before;
        assert_eq!(more, 50, "51,000 bytes of names");
        drop(long);
        let reader = reader.expect("it's open");
        reader.ends(&mut session.table(&mut cx.at));
        stands.ends(&mut session.table(&mut cx.at));
        Ok(())
    }
}
#[test]
fn whoever_takes_news_along_says_their_way() {
    alone(
        "files::news::tests::whoever_takes_news_along_says_their_way",
        || {
            let mut all = Processes::of::<Two>(1);
            all.start(&[]);
            all.stop()
        },
    )
}
