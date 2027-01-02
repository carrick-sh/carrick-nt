//! The parts that get in each other's way as Windows recorded them, and what the table does with many locks. The guest's own tests run the whole program.
extern crate std;
use super::*;
use std::{collections::BTreeMap, string::ToString, vec::Vec};

const RECORDED: &str = include_str!("../../../../tests/oracle/receipts/file_locks.json");
#[derive(Default)]
struct Plain(BTreeMap<BlockKey, Block>);
impl Records<BlockKey, Block> for Plain {
    type Room = ();
    type Left = Block;
    fn find(&mut self, key: &BlockKey) -> Option<&mut Block> {
        self.0.get_mut(key)
    }
    fn starting_at(&self, key: &BlockKey) -> Option<(&BlockKey, &Block)> {
        self.0.range(key..).next()
    }
    fn put(&mut self, (): (), key: BlockKey, its: Block) {
        assert!(self.0.insert(key, its).is_none(), "a block is there twice")
    }
    fn take(&mut self, key: &BlockKey) -> Option<Block> {
        self.0.remove(key)
    }
}
type All = FileLocks<Plain>;
fn none() -> All {
    All::none(Plain::default())
}
fn file(nr: u64) -> TheFile {
    TheFile { tree: 1, nr }
}
const FILE: TheFile = TheFile { tree: 1, nr: 1 };
fn whose(open: u64, program: u32) -> Whose {
    Whose {
        open: OpenNr::nth(open),
        program: TheProgram(program),
    }
}
fn part(first: u64, len: u64) -> Part {
    Part::new(first, len).expect("it has a last byte")
}
fn locks(all: &mut All, whose: Whose, part: Part, holds: Holds) -> Result<(), NtStatus> {
    all.comes(FILE, Lock { part, holds, whose }, &mut Some(()))
}
fn error(said: Result<(), NtStatus>) -> u32 {
    let error = said.err().and_then(carrick_nt_abi::Win32Error::of);
    error.map_or(0, |its| its.as_u32())
}
/// Such as `10+10`.
fn said_part(text: &str) -> Result<Part, NtStatus> {
    let (first, len) = text.split_once('+').expect("a part");
    let [first, len] = [first, len].map(|its| its.parse().expect("a number"));
    Part::new(first, len)
}
/// An unlock. What it gives back is dropped at once.
fn goes(all: &mut All, file: TheFile, part: Part, whose: Whose) -> Result<(), NtStatus> {
    all.goes(file, part, whose, &mut None)
}
#[test]
fn parts_meet_as_on_windows() {
    let (one, two) = (whose(1, 4), whose(2, 4));
    let lines = RECORDED.split("\\r\\n");
    let lines = lines.skip_while(|line| !line.starts_with("beside 10+10"));
    let lines = lines.take_while(|line| !line.starts_with("the file is"));
    let mut all = none();
    let mut first = part(10, 10);
    locks(&mut all, one, first, Holds::Alone).expect("nobody has it");
    let mut asked = 0;
    for line in lines {
        let (what, theirs) = line.rsplit_once(": ").expect("an answer");
        let words: Vec<_> = what.split(' ').collect();
        let ours = match *words.last().expect("a word") {
            "unlocked" => error(goes(&mut all, FILE, first, one)),
            // A part that the first one has from here on.
            "alone" => {
                if asked == 15 {
                    goes(&mut all, FILE, first, one).expect("it has the part");
                }
                let new = said_part(words[0]);
                first = new.unwrap_or(first);
                error(new.and_then(|new| locks(&mut all, one, new, Holds::Alone)))
            }
            wanted => {
                let wanted = said_part(wanted).expect("it has a last byte");
                let said = error(locks(&mut all, two, wanted, Holds::Alone));
                if said == 0 {
                    goes(&mut all, FILE, wanted, two).expect("it has just got it");
                }
                said
            }
        };
        assert_eq!(ours.to_string(), theirs, "{line}");
        asked += 1
    }
    assert!(asked > 80, "only {asked} lines");
    assert!(all.is_empty() && all.blocks.0.is_empty(), "all have gone")
}
/// Whose locks they are, for each of the four who can ask.
#[test]
fn a_lock_is_of_an_open_and_a_program() {
    let has = whose(1, 4);
    let here = part(10, 10);
    for (holds, [same, other]) in [
        (Holds::Shared, [(0, 33), (0, 33)]),
        (Holds::Alone, [(0, 0), (33, 33)]),
    ] {
        let mut all = none();
        locks(&mut all, has, here, holds).expect("nobody has it");
        let who = [
            (Some(has), same, "itself"),
            (Some(whose(2, 4)), other, "another open of the program"),
            (Some(whose(1, 8)), other, "another program with the open"),
            (None, other, "one whose handle has gone"),
        ];
        for (who, (reads, writes), called) in who {
            let may = |uses| error(all.may(FILE, Some(part(15, 20)), (who, uses)));
            let ours = (may(Uses::Reads), may(Uses::Writes));
            assert_eq!(ours, (reads, writes), "{called}, beside {holds:?}");
            assert_eq!(all.may(FILE, None, (who, Uses::Writes)), Ok(()), "no byte");
        }
        for (who, holds_then, wanted) in [
            (has, Holds::Shared, 0),
            (has, Holds::Alone, 33),
            (whose(2, 4), Holds::Alone, 33),
            (whose(1, 8), Holds::Alone, 33),
        ] {
            let mut all = none();
            locks(&mut all, has, here, holds).expect("nobody has it");
            let said = error(locks(&mut all, who, here, holds_then));
            assert_eq!(said, wanted, "{who:?} wants it {holds_then:?}, {holds:?}")
        }
    }
}
/// An unlock names the very part, and the one that is alone goes before the shared one.
#[test]
fn an_unlock_names_the_part() {
    let (one, here) = (whose(1, 4), part(10, 10));
    let mut all = none();
    let nobody = Err(NtStatus::STATUS_RANGE_NOT_LOCKED);
    // The place of this one is free by the time the shared lock comes. So that lies before the other one, and is found first.
    let before = part(90, 1);
    locks(&mut all, one, before, Holds::Shared).expect("nobody has it");
    locks(&mut all, one, here, Holds::Alone).expect("nobody has it");
    goes(&mut all, FILE, before, one).expect("it's locked");
    locks(&mut all, one, here, Holds::Shared).expect("it's the same one");
    for wrong in [part(10, 5), part(11, 9), part(0, 100), part(10, 0)] {
        let said = goes(&mut all, FILE, wrong, one);
        assert_eq!(said, nobody, "{wrong:?} isn't what was locked")
    }
    for wrong in [whose(2, 4), whose(1, 8)] {
        let said = goes(&mut all, FILE, here, wrong);
        assert_eq!(said, nobody, "{wrong:?} has locked nothing")
    }
    goes(&mut all, FILE, here, one).expect("it has the part");
    let other = locks(&mut all, whose(2, 4), here, Holds::Shared);
    assert_eq!(other, Ok(()), "the one that is left is shared");
    goes(&mut all, FILE, here, one).expect("it has shared it too");
    assert_eq!(goes(&mut all, FILE, here, one), nobody, "a third time")
}
#[test]
fn there_is_a_limit_for_a_file_and_for_all() {
    let mut all = none();
    let full = Err(NtStatus::STATUS_INSUFFICIENT_RESOURCES);
    let locks = |all: &mut All, of: u64, nth: u32| {
        let lock = Lock {
            part: part(u64::from(nth) * 2, 1),
            holds: Holds::Shared,
            whose: whose(of, 4),
        };
        all.comes(file(of), lock, &mut Some(()))
    };
    let files = MOST_OF_A_CONTAINER / MOST_OF_A_FILE;
    for of in 0..u64::from(files) {
        for nth in 0..MOST_OF_A_FILE {
            assert_eq!(locks(&mut all, of, nth), Ok(()), "{nth} of the file {of}")
        }
        assert_eq!(locks(&mut all, of, MOST_OF_A_FILE), full, "one too many")
    }
    assert_eq!(
        all.blocks.0.len() * IN_A_BLOCK,
        MOST_OF_A_CONTAINER as usize
    );
    assert_eq!(locks(&mut all, 99, 0), full, "another file");
    // One place in each block is free, and the next ones come there.
    for nth in (0..MOST_OF_A_FILE).step_by(IN_A_BLOCK) {
        let its = part(u64::from(nth) * 2, 1);
        goes(&mut all, file(0), its, whose(0, 4)).expect("it's locked");
    }
    for nth in (0..MOST_OF_A_FILE).step_by(IN_A_BLOCK) {
        assert_eq!(locks(&mut all, 0, nth), Ok(()), "there is room again")
    }
    assert_eq!(
        all.blocks.0.len() * IN_A_BLOCK,
        MOST_OF_A_CONTAINER as usize
    );
    for of in 0..u64::from(files) {
        let mut next = NextBlock::of(file(of));
        while let Some((then, _)) = all.leaves(Leaves::TheOpen(OpenNr::nth(of)), next) {
            next = then
        }
    }
    assert!(all.is_empty() && all.blocks.0.is_empty(), "all have gone")
}
/// A program ends, and its parent has the same open and another lock.
#[test]
fn whoever_ends_takes_its_own_locks_along() {
    let (parent, child) = (whose(1, 4), whose(1, 8));
    let mut all = none();
    let (one, two) = (part(0, 1), part(1, 1));
    locks(&mut all, parent, one, Holds::Alone).expect("nobody has it");
    locks(&mut all, child, two, Holds::Alone).expect("nobody has it");
    let mut next = NextBlock::of(FILE);
    while let Some((then, _)) = all.leaves(Leaves::TheProgram(child), next) {
        next = then
    }
    let wants = |all: &mut All, part| error(locks(all, whose(2, 4), part, Holds::Alone));
    assert_eq!(wants(&mut all, one), 33, "its parent's lock stays");
    assert_eq!(wants(&mut all, two), 0, "its own has gone")
}
