//! Who is asked about an exception. The program here has functions of the simplest kind, a stack that we fill, and handlers that only note
//! that somebody has asked them.
use carrick_nt_user::{
    Asked, BadUnwind, CodeVa, End, Exception, Functions, Handlers, Image, List, Lost, Module,
    Program, Register, Registers, Rva, StackRange, StackVa, Turn, Verdict, dispatch,
};
use carrick_wire::bytes_of;
use std::collections::BTreeMap;

const BASE: u64 = 0x1_4000_0000;
const LIST: u32 = 0x100;
const DATA: u32 = 0x400;
const CODE: u32 = 0x1000;
/// How long each function is.
const LONG: u32 = 0x40;
const FUNCTIONS: u32 = 8;
const STACK: u64 = 0x10_0000;
const GOES_ON: i32 = -1;
const ASKS_ON: i32 = 0;
const FRAME_GOES_ON: i32 = 0;
const FRAME_ASKS_ON: i32 = 1;

/// Handlers have addresses that lie nowhere near the program.
fn handler(number: u32) -> CodeVa {
    CodeVa(0x7ff0_0000 + u64::from(number))
}
/// A place inside of a function. Only the even ones have a handler.
fn inside(function: u32) -> u64 {
    BASE + u64::from(CODE + LONG * function + 0x20)
}
/// A frame of each of them is so many words, without the return address.
fn words(function: u32) -> usize {
    1 + function as usize
}
/// The program in memory.
fn memory() -> Vec<u8> {
    let mut memory = vec![0; 0x2000];
    let mut put = |at: u32, what: &[u8]| {
        let at = at as usize;
        memory[at..at + what.len()].copy_from_slice(what)
    };
    for number in 0..FUNCTIONS {
        let (begins, data) = (CODE + LONG * number, DATA + 0x20 * number);
        let entry = [begins, begins + LONG, data];
        put(LIST + 12 * number, bytes_of(&entry));
        let flags = u8::from(number.is_multiple_of(2));
        // Room of so many words, taken by its first instruction. What follows is the handler, if there is one, and its data.
        let room = u8::try_from(words(number) - 1).expect("small");
        put(data, &[1 | flags << 3, 4, 1, 0, 4, 2 | room << 4, 0, 0]);
        put(data + 8, bytes_of(&(CODE + LONG * number)));
        put(data + 12, bytes_of(&(0xda7a + number)))
    }
    memory
}
fn module(memory: &[u8]) -> Module<'_> {
    let list = Functions {
        at: Rva(LIST),
        len: 12 * FUNCTIONS,
    };
    Module::new(CodeVa(BASE), Image::in_memory(memory), list).expect("a list")
}

/// A program that notes who was asked.
struct Notes {
    stack: Vec<u64>,
    first: Handlers,
    after: Handlers,
    /// What a handler answers, if it isn't "ask the next one".
    says: BTreeMap<CodeVa, i32>,
    frame_says: BTreeMap<u32, i32>,
    filter: Option<i32>,
    asked: Vec<Who>,
    /// What a handler does with the lists when it's asked.
    changes: Option<fn(&mut Notes)>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Who {
    Listed(u32),
    Frame(u32),
    Filter,
}
use Who::{Filter, Frame, Listed};
impl Notes {
    /// The innermost function comes first. Nobody has called the last one.
    fn with_frames(functions: &[u32]) -> (Notes, Registers) {
        let mut stack = vec![];
        for (index, function) in functions.iter().enumerate() {
            stack.extend(vec![0x5555; words(*function)]);
            stack.push(functions.get(index + 1).map_or(0, |next| inside(*next)))
        }
        let mut registers = Registers::new(CodeVa(functions.first().map_or(0, |it| inside(*it))));
        registers.set(Register::Rsp, STACK);
        let notes = Notes {
            stack,
            first: Handlers::new(),
            after: Handlers::new(),
            says: BTreeMap::new(),
            frame_says: BTreeMap::new(),
            filter: None,
            asked: vec![],
            changes: None,
        };
        (notes, registers)
    }
    fn range(&self) -> StackRange {
        StackRange {
            from: StackVa(STACK),
            to: StackVa(STACK + 8 * self.stack.len() as u64),
        }
    }
    fn add(&mut self, list: List, number: u32, end: End, says: i32) -> Turn {
        self.says.insert(handler(number), says);
        let list = match list {
            List::First => &mut self.first,
            List::Continue => &mut self.after,
        };
        list.add(handler(number), end).expect("room for it")
    }
    fn run(&mut self, registers: &Registers) -> Verdict {
        self.run_one(registers, true)
    }
    fn run_one(&mut self, registers: &Registers, may_go_on: bool) -> Verdict {
        let memory = memory();
        let exception = Exception {
            registers,
            may_go_on,
        };
        dispatch(exception, &[module(&memory)], self.range(), self)
    }
}
impl Program for Notes {
    fn read(&mut self, StackVa(at): StackVa) -> Option<u64> {
        let at = at
            .checked_sub(STACK)
            .expect("it's asked about the stack only");
        assert!(at.is_multiple_of(8), "it's asked about words");
        let its = self.stack.get(at as usize / 8);
        Some(*its.expect("it's asked about the stack only"))
    }
    fn next(&mut self, list: List, after: Option<Turn>) -> Option<(Turn, CodeVa)> {
        match list {
            List::First => self.first.next(after),
            List::Continue => self.after.next(after),
        }
    }
    fn ask(&mut self, which: CodeVa) -> i32 {
        let number = which.0 - handler(0).0;
        self.asked.push(Listed(number as u32));
        if let Some(change) = self.changes.take() {
            change(self)
        }
        self.says[&which]
    }
    fn ask_frame(&mut self, its: &Asked<'_, '_>) -> i32 {
        let number = (its.at.0 - BASE) as u32 - CODE;
        let number = number / LONG;
        assert_eq!(its.at, CodeVa(inside(number)));
        assert_eq!(its.module.base(), CodeVa(BASE));
        assert_eq!(its.function.begins, Rva(CODE + LONG * number));
        assert_eq!(its.handler, CodeVa(BASE + u64::from(its.function.begins.0)));
        let data = BASE + u64::from(DATA + 0x20 * number + 12);
        assert_eq!(its.data, CodeVa(data), "another handler's data");
        let caller = its.established.0 + 8 * (words(number) as u64 + 1);
        assert_eq!(its.caller.sp(), StackVa(caller), "another frame");
        self.asked.push(Frame(number));
        *self.frame_says.get(&number).unwrap_or(&FRAME_ASKS_ON)
    }
    fn ask_filter(&mut self) -> Option<i32> {
        self.filter.inspect(|_| self.asked.push(Filter))
    }
}

/// `exceptions.exe` has asked real Windows: "asked, and the last one goes on" and "asked, and the frame goes on".
#[test]
fn everybody_is_asked_in_the_order_of_windows() {
    for frame_goes_on in [false, true] {
        let (mut notes, registers) = Notes::with_frames(&[1, 0, 3]);
        notes.add(List::First, 1, End::Front, ASKS_ON);
        notes.add(List::First, 2, End::Back, ASKS_ON);
        notes.add(List::Continue, 5, End::Front, ASKS_ON);
        notes.filter = Some(GOES_ON);
        let expected = if frame_goes_on {
            notes.frame_says.insert(0, FRAME_GOES_ON);
            &[Listed(1), Listed(2), Frame(0), Listed(5)][..]
        } else {
            &[Listed(1), Listed(2), Frame(0), Filter, Listed(5)]
        };
        assert_eq!(notes.run(&registers), Verdict::GoesOn);
        assert_eq!(notes.asked, expected, "asked in another order");
    }
}
/// The pages about both functions: "the first handler to be called until a subsequent call" says the same, or the last one.
#[test]
fn a_new_handler_is_the_first_or_the_last() {
    let (mut notes, registers) = Notes::with_frames(&[1]);
    for list in [List::First, List::Continue] {
        let more = if list == List::First { 0 } else { 10 };
        for (number, end) in [
            (3, End::Back),
            (2, End::Front),
            (4, End::Back),
            (1, End::Front),
        ] {
            notes.add(list, more + number, end, ASKS_ON);
        }
    }
    notes.filter = Some(GOES_ON);
    assert_eq!(notes.run(&registers), Verdict::GoesOn);
    let expected = [1, 2, 3, 4].map(Listed).into_iter().chain([Filter]);
    let expected: Vec<_> = expected.chain([11, 12, 13, 14].map(Listed)).collect();
    assert_eq!(notes.asked, expected, "asked in another order");
}
#[test]
fn whoever_goes_on_is_the_last_one_asked() {
    // One out of a list, and then nobody else but those who hear that it goes on.
    let (mut notes, registers) = Notes::with_frames(&[2]);
    for (number, says) in [(1, ASKS_ON), (2, GOES_ON), (3, ASKS_ON)] {
        notes.add(List::First, number, End::Back, says);
        notes.add(List::Continue, 10 + number, End::Back, says);
    }
    assert_eq!(notes.run(&registers), Verdict::GoesOn);
    assert_eq!(notes.asked, [1, 2, 11, 12].map(Listed));
    // The inner one of two frames.
    let (mut notes, registers) = Notes::with_frames(&[2, 3, 4]);
    notes.frame_says.insert(2, FRAME_GOES_ON);
    assert_eq!(notes.run(&registers), Verdict::GoesOn);
    assert_eq!(notes.asked, [Frame(2)]);
}
#[test]
fn nobody_takes_it() {
    // Each frame is asked, from the innermost on. One function is there twice.
    for (filter, asked) in [
        (None, None),
        (Some(0), Some(Filter)),
        (Some(1), Some(Filter)),
    ] {
        let (mut notes, registers) = Notes::with_frames(&[1, 4, 6, 3, 4, 0]);
        notes.add(List::Continue, 1, End::Front, ASKS_ON);
        notes.filter = filter;
        assert_eq!(notes.run(&registers), Verdict::NobodyTookIt);
        let frames = [4, 6, 4, 0].map(Frame).into_iter();
        assert_eq!(notes.asked, frames.chain(asked).collect::<Vec<_>>());
    }
}
#[test]
fn a_final_exception_stays_final() {
    for may_go_on in [false, true] {
        let (mut notes, registers) = Notes::with_frames(&[2]);
        notes.add(List::Continue, 1, End::Front, ASKS_ON);
        notes.frame_says.insert(2, FRAME_GOES_ON);
        let (verdict, asked) = if may_go_on {
            (Verdict::GoesOn, &[Frame(2), Listed(1)][..])
        } else {
            (Verdict::MayNotGoOn, &[Frame(2)][..])
        };
        let found = notes.run_one(&registers, may_go_on);
        assert_eq!(found, verdict, "it went on after a final exception");
        assert_eq!(notes.asked, asked);
    }
}
/// A call through a pointer that is 0. The program is nowhere then, but whoever called is still on the stack.
#[test]
fn a_call_to_nowhere_has_a_caller() {
    for nowhere in [0, 0x1234, BASE - 1] {
        let (mut notes, mut registers) = Notes::with_frames(&[2]);
        notes.stack.insert(0, inside(2));
        registers.pc = CodeVa(nowhere);
        assert_eq!(notes.run(&registers), Verdict::NobodyTookIt);
        assert_eq!(notes.asked, [Frame(2)], "called {nowhere:#x}");
    }
}
/// A handler may take itself out of the list, or put new ones in, while the others wait for their turn.
#[test]
fn a_list_may_change_while_it_is_asked() {
    let ask = |change: fn(&mut Notes)| {
        let (mut notes, registers) = Notes::with_frames(&[1]);
        for number in 1..=3 {
            notes.add(List::First, number, End::Back, ASKS_ON);
        }
        notes.changes = Some(change);
        assert_eq!(notes.run(&registers), Verdict::NobodyTookIt);
        notes.asked
    };
    let nothing = ask(|_| ());
    assert_eq!(nothing, [1, 2, 3].map(Listed));
    let itself = ask(|notes| {
        let (turn, _) = notes.first.next(None).expect("the one that runs");
        notes.first.remove(turn).expect("it's there");
        assert_eq!(notes.first.remove(turn), None, "it's gone");
    });
    assert_eq!(itself, [1, 2, 3].map(Listed));
    let the_next = ask(|notes| {
        let (turn, _) = notes.first.next(None).expect("the one that runs");
        let (turn, _) = notes.first.next(Some(turn)).expect("the second");
        notes.first.remove(turn).expect("it's there");
    });
    assert_eq!(the_next, [1, 3].map(Listed));
    // In front of the one that runs is too late for this time.
    let more = ask(|notes| {
        notes.add(List::First, 8, End::Front, ASKS_ON);
        notes.add(List::First, 9, End::Back, ASKS_ON);
    });
    assert_eq!(more, [1, 2, 3, 9].map(Listed));
}
#[test]
fn a_list_has_room_for_so_many() {
    let mut list = Handlers::new();
    let turns: Vec<_> = (0..)
        .map_while(|number| list.add(handler(number), End::Back))
        .collect();
    assert_eq!(turns.len(), Handlers::MOST);
    assert_eq!(list.remove(turns[5]), Some(()));
    // The new one gets the room, but not the turn. So whoever has the old turn can't take it out.
    let new = list.add(handler(99), End::Back).expect("room for one");
    assert_eq!(list.remove(turns[5]), None);
    assert_eq!(list.next(turns.last().copied()), Some((new, handler(99))));
}

/// The stack is the program's own, and it can write there whatever it likes.
#[test]
fn a_frame_that_goes_down_ends_the_search() {
    // This function has moved its stack pointer to where `rbp` says.
    let mut memory = memory();
    let data = DATA as usize;
    memory[data..data + 8].copy_from_slice(&[1 | 1 << 3, 4, 2, 5, 4, 3, 2, 2]);
    let search = |rbp: u64| {
        let (mut notes, mut registers) = Notes::with_frames(&[0, 0, 0, 0]);
        notes.filter = Some(GOES_ON);
        registers.set(Register::Rbp, rbp);
        // It returns to itself, wherever its stack is.
        notes.stack.fill(inside(0));
        let exception = Exception {
            registers: &registers,
            may_go_on: true,
        };
        let range = notes.range();
        let verdict = dispatch(exception, &[module(&memory)], range, &mut notes);
        (verdict, notes.asked)
    };
    // The first step goes up. The second one finds the same frame again.
    let (verdict, asked) = search(STACK + 0x10);
    assert_eq!(
        asked,
        [Frame(0)],
        "a frame that isn't above the last one was asked"
    );
    assert_eq!(verdict, Verdict::Lost(Lost::Frame(StackVa(STACK + 0x20))));
    // Below the stack, and above it. The first one of these has its last word on the stack.
    let above = STACK + 0x1000;
    let nowhere = |at| Lost::Unwind(BadUnwind::Stack(StackVa(at)));
    for (rbp, why) in [
        (STACK - 8, Lost::Frame(StackVa(STACK - 8))),
        (STACK - 16, nowhere(STACK - 8)),
        (above, nowhere(above + 8)),
        (u64::MAX - 3, nowhere(4)),
    ] {
        let (verdict, asked) = search(rbp);
        assert_eq!(asked, [], "a frame at {rbp:#x} was asked");
        assert_eq!(verdict, Verdict::Lost(why));
    }
}
#[test]
fn an_answer_that_nobody_knows_ends_the_search() {
    for answer in [-1, 2, 3, 4, i32::MAX] {
        let (mut notes, registers) = Notes::with_frames(&[2, 4]);
        notes.filter = Some(GOES_ON);
        notes.frame_says.insert(2, answer);
        let why = Verdict::Lost(Lost::Answer(answer));
        assert_eq!(notes.run(&registers), why);
        assert_eq!(notes.asked, [Frame(2)]);
    }
}
/// A handler that puts a new one behind itself each time never lets the search end. So all steps are counted together.
#[test]
fn a_search_has_an_end() {
    struct Endless {
        asked: u32,
    }
    impl Program for Endless {
        fn read(&mut self, _: StackVa) -> Option<u64> {
            None
        }
        fn next(&mut self, _: List, after: Option<Turn>) -> Option<(Turn, CodeVa)> {
            // A list that says the same one again and again is as long as one that grows for ever.
            let turn = after.or_else(|| Handlers::new().add(handler(1), End::Back))?;
            Some((turn, handler(1)))
        }
        fn ask(&mut self, _: CodeVa) -> i32 {
            self.asked += 1;
            assert!(self.asked < 1 << 24, "the search has no end");
            ASKS_ON
        }
        fn ask_frame(&mut self, _: &Asked<'_, '_>) -> i32 {
            FRAME_ASKS_ON
        }
        fn ask_filter(&mut self) -> Option<i32> {
            None
        }
    }
    let registers = Registers::new(CodeVa(1));
    let exception = Exception {
        registers: &registers,
        may_go_on: true,
    };
    let stack = StackRange {
        from: StackVa(0),
        to: StackVa(0),
    };
    let mut endless = Endless { asked: 0 };
    let verdict = dispatch(exception, &[], stack, &mut endless);
    assert_eq!(verdict, Verdict::Lost(Lost::TooLong));
    // A stack of 8 MiB that is full of the smallest frames isn't too long.
    let (mut notes, mut registers) = Notes::with_frames(&[1]);
    notes.stack = vec![1; 1 << 20];
    *notes.stack.last_mut().expect("a word") = 0;
    registers.pc = CodeVa(1);
    assert_eq!(notes.run(&registers), Verdict::NobodyTookIt);
}
