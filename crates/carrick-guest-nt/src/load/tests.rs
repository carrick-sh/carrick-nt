//! What no program can make happen for certain: somebody stops it while it loads. And what it can't see: when a bad file is noticed.
extern crate std;
use super::*;
use crate::{
    fake::{Processes, S, Shared},
    memory::Regions,
};
use carrick_arch::{PAGE, Pages, VaRange};
use carrick_kernel::Kill;
use carrick_ladder::{
    alone::alone,
    run::{image_of, runs},
};
use carrick_mem::NoMemory;
use carrick_nt_payload::Start;
use carrick_sync::{At, Locked, Top};
use std::vec;

/// So long is the program, but not always its file.
const LEN: u64 = 3 * IN_A_STEP;

/// One process, so its regions may as well be here.
struct Loads(Kept<S>);
impl Shared for Loads {
    fn new(_: &mut At<'_, Top>) -> Result<Self, NoMemory> {
        Ok(Loads(Locked::new(Regions::none())))
    }
    fn does(&'static self, _: &mut Cx<'_, S>, _: &[u8]) -> Result<(), StartError> {
        unreachable!("it comes with an image")
    }
    /// It has to end already as the first byte comes.
    fn does_with(&'static self, cx: &mut Cx<'_, S>, what: &Launch<S>) -> Result<(), StartError> {
        let image = Image::read(&what.payload).expect("a list");
        let file = file(cx, what, &image)?;
        let part = image.parts().next().expect("a part");
        memory::put(cx, &self.0, (part.pages, WRITE), Some(Kind::Own)).expect("there is room");
        cx.process().end(&mut cx.at, Kill::Asked);
        let end = copy(cx, &file, part.bytes, part.pages.start);
        assert_eq!(
            end,
            Err(StartError::Killed),
            "all of it came, and nobody wants it"
        );
        self.0.with(&mut cx.at, |all, _| *all = Regions::none());
        end
    }
}
/// One process with a program that is [`LEN`] bytes long, and a file with this many.
fn loads(file: u64) -> Option<StartError> {
    let at = UserVa::new(0x5000_0000).expect("a place");
    let start = Start {
        pc: at,
        sp: at,
        entry: at,
        thread: at,
        exceptions: at,
    };
    let part = Part {
        pages: VaRange {
            start: at,
            pages: Pages(index(LEN) / PAGE),
        },
        rights: Some(Rights {
            write: true,
            execute: false,
        }),
        begins: Some(Region::Own),
        bytes: Stretch::new(0, LEN).expect("a place in a file"),
    };
    let mut list = vec![0; Image::len(&[part]).expect("a length")];
    Image::write(start, &[part], &mut list).expect("a list");
    let image = image_of(vec![runs(PROGRAM, vec![7; index(file)])]);
    let mut all = Processes::of::<Loads>(1);
    let end = all.start_with(image.file(), &list);
    all.stop();
    end
}
#[test]
fn a_long_program_can_be_stopped() {
    alone("load::tests::a_long_program_can_be_stopped", || {
        assert_eq!(loads(LEN), Some(StartError::Killed))
    })
}
#[test]
fn a_cut_file_is_refused_first() {
    alone("load::tests::a_cut_file_is_refused_first", || {
        assert_eq!(
            loads(LEN - 1),
            Some(StartError::BadProgram),
            "nobody has looked how long the file is"
        )
    })
}
