//! What no program can make happen for certain: somebody stops it while it loads. And what it can't see: when a bad file is noticed.
extern crate std;
use super::*;
use crate::{
    fake::{Processes, S, Shared},
    memory::Regions,
};
use carrick_arch::{PAGE, Pages, VaRange};
use carrick_kernel::{Kill, Kinds};
use carrick_ladder::{
    alone::alone,
    run::{image_of, runs},
};
use carrick_mem::{ImageBytes, TakeError};
use carrick_nt_payload::{Lie, Start};
use carrick_sync::{At, Locked, Top};
use std::{vec, vec::Vec};

/// So long is a long program, but not always its file.
const LEN: u64 = 3 * IN_A_STEP;

/// One process, so its regions may as well be here.
struct Loads(Kept<S>);
impl Shared for Loads {
    fn new(_: &Kinds<S>, _: &mut At<'_, Top>) -> Result<Self, TakeError> {
        Ok(Loads(Locked::new(Regions::none())))
    }
    fn does(&'static self, _: &mut Cx<'_, S>, _: &[u8]) -> Result<(), StartError> {
        unreachable!("it comes with an image")
    }
    /// It has to end already as the first byte comes.
    fn does_with(
        &'static self,
        cx: &mut Cx<'_, S>,
        what: &[u8],
        image: Option<ImageBytes>,
    ) -> Result<(), StartError> {
        let root = Node::root_of(image.expect("an image")).expect("a root");
        let image = Image::read(what).expect("a list");
        let file = file(cx, &root, &image)?;
        let part = image.parts().next().expect("a part");
        memory::put(cx, &self.0, (part.pages, WRITE), Some(Kind::Own)).expect("there is room");
        cx.process().end(&mut cx.at, Kill::Asked);
        let end = fill(cx, &file, (&image, &part));
        assert_eq!(
            end,
            Err(StartError::Killed),
            "all of it came, and nobody wants it"
        );
        self.0.with(&mut cx.at, |all, _| *all = Regions::none());
        end
    }
}
/// It reads a list of more parts than anybody looks at in one step, and has to end already.
struct Reads;
impl Shared for Reads {
    fn new(_: &Kinds<S>, _: &mut At<'_, Top>) -> Result<Self, TakeError> {
        Ok(Reads)
    }
    fn does(&'static self, cx: &mut Cx<'_, S>, what: &[u8]) -> Result<(), StartError> {
        assert!(list_of(cx, what).is_ok(), "it's a good list");
        cx.process().end(&mut cx.at, Kill::Asked);
        let end = list_of(cx, what).map(|_| ());
        assert_eq!(
            end,
            Err(StartError::Killed),
            "all of it was read, and nobody wants it"
        );
        end
    }
}
#[test]
fn a_long_list_is_more_than_one_step() {
    alone("load::tests::a_long_list_is_more_than_one_step", || {
        let one = |nth| Part {
            pages: VaRange {
                start: UserVa::new(0x5000_0000 + nth * PAGE as u64).expect("a place"),
                pages: Pages(1),
            },
            rights: None,
            begins: Some(Region::Own),
            bytes: Stretch::NOTHING,
            lie: Lie::InTheFile,
        };
        let parts: Vec<_> = (0..=PORTION).map(one).collect();
        let mut list = vec![0; Image::len(&parts, &[]).expect("a length")];
        Image::write(START, &parts, &[], &mut list).expect("a list");
        let mut all = Processes::of::<Reads>(1);
        let nothing = image_of(vec![runs(PROGRAM, vec![])]);
        assert_eq!(
            all.start_with(nothing.file(), &list),
            Some(StartError::Killed)
        );
        all.stop()
    })
}
/// One process with a program of `len` bytes, and a file with `file`.
fn loads(len: u64, file: u64) -> Option<StartError> {
    loads_a_part(len, file, Lie::InTheFile)
}
const START: Start = {
    let at = UserVa::LOWEST;
    Start {
        pc: at,
        sp: at,
        entry: at,
        thread: at,
        exceptions: at,
    }
};
/// Its only part has `len` bytes, and they lie there.
fn loads_a_part(len: u64, file: u64, lie: Lie) -> Option<StartError> {
    let at = START.pc;
    let part = Part {
        pages: VaRange {
            start: at,
            pages: Pages((index(len) / PAGE).max(1)),
        },
        rights: Some(Rights {
            write: true,
            execute: false,
        }),
        begins: Some(Region::Own),
        bytes: Stretch::new(0, len).expect("a place in a file"),
        lie,
    };
    let own = match lie {
        Lie::InTheFile => vec![],
        Lie::InTheLaunch => vec![7; index(len)],
    };
    let mut list = vec![0; Image::len(&[part], &own).expect("a length")];
    Image::write(START, &[part], &own, &mut list).expect("a list");
    let image = image_of(vec![runs(PROGRAM, vec![7; index(file)])]);
    let mut all = Processes::of::<Loads>(1);
    let end = all.start_with(image.file(), &list);
    all.stop();
    end
}
#[test]
fn a_long_program_can_be_stopped() {
    alone("load::tests::a_long_program_can_be_stopped", || {
        assert_eq!(loads(LEN, LEN), Some(StartError::Killed))
    })
}
/// A program may have many short parts, and each is a step.
#[test]
fn a_short_part_is_a_step_too() {
    alone("load::tests::a_short_part_is_a_step_too", || {
        let short = PAGE as u64;
        assert_eq!(loads(short, short), Some(StartError::Killed))
    })
}
/// There can be many of these too: each hole between two sections is one.
#[test]
fn an_empty_part_is_a_step_too() {
    alone("load::tests::an_empty_part_is_a_step_too", || {
        assert_eq!(loads(0, 1), Some(StartError::Killed))
    })
}
#[test]
fn a_launchs_own_bytes_are_steps_too() {
    alone("load::tests::a_launchs_own_bytes_are_steps_too", || {
        let its = loads_a_part(LEN, 1, Lie::InTheLaunch);
        assert_eq!(its, Some(StartError::Killed))
    })
}
#[test]
fn a_cut_file_is_refused_first() {
    alone("load::tests::a_cut_file_is_refused_first", || {
        assert_eq!(
            loads(LEN, LEN - 1),
            Some(StartError::BadProgram),
            "nobody has looked how long the file is"
        )
    })
}
