//! Who is asked about an exception. The program here has functions of the simplest kind, a stack that we fill, and handlers that only note
//! that somebody has asked them.
use carrick_nt_abi::{NtStatus, exception::ExceptionRecord};
use carrick_nt_user::{
    Another, Asked, BadUnwind, CodeVa, End, Exception, Functions, HowFar, Image, Landing, Left,
    List, Lost, Module, Program, Register, Registers, Rva, Says, StackRange, StackVa, Turn,
    Verdict, Way, called_first, dispatch, land, leave_all,
};
use carrick_wire::bytes_of;
use std::{collections::BTreeMap, ops::Bound};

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
        // For both passes.
        let flags = if number.is_multiple_of(2) { 3 } else { 0 };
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

/// A list as our kernel keeps it. `carrick-nt/tests/handlers.rs` asks the kernel's own.
#[derive(Default)]
struct Handlers(BTreeMap<Turn, CodeVa>);
impl Handlers {
    fn add(&mut self, handler: CodeVa, end: End) -> Turn {
        let at = |one: Option<(&Turn, _)>| one.map_or(Turn::NOBODY, |(turn, _)| *turn);
        let turn = match end {
            End::Front => at(self.0.first_key_value()).min(Turn::NOBODY).before(),
            End::Back => at(self.0.last_key_value()).max(Turn::NOBODY).after(),
        };
        let turn = turn.expect("few handlers");
        self.0.insert(turn, handler);
        turn
    }
    fn next(&self, after: Option<Turn>) -> Option<(Turn, CodeVa)> {
        let from = after.map_or(Bound::Unbounded, Bound::Excluded);
        let mut left = self.0.range((from, Bound::Unbounded));
        left.next().map(|(turn, handler)| (*turn, *handler))
    }
}

/// A program that notes who was asked.
struct Notes {
    stack: Vec<u64>,
    first: Handlers,
    after: Handlers,
    /// What a handler answers, if it isn't "ask the next one".
    says: BTreeMap<CodeVa, i32>,
    frame_says: BTreeMap<u32, i32>,
    /// The same for the first time only.
    once: BTreeMap<u32, i32>,
    /// An earlier second pass was asking a frame out of this one, and its handler had come so far.
    was_leaving: Option<(u32, Registers, HowFar)>,
    /// It left all of its frames, because it was ending.
    was_ending: bool,
    /// What each handler finds there when its frame is left.
    found: Vec<(u32, HowFar)>,
    /// It says the same after each exception that comes instead of another one.
    never_ends: bool,
    filter: Option<i32>,
    asked: Vec<Who>,
    /// So far is each word from where it should be.
    odd: u64,
    /// What the handlers see of the program.
    shown: Registers,
    /// What a handler does when it's asked.
    changes: Option<fn(&mut Notes)>,
    /// What the first handler answers to an exception that came instead of another one.
    then_says: i32,
    /// What the handler of the last frame leaves in this register.
    leaves_in_rbx: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Who {
    Listed(u32),
    Frame(u32),
    /// A frame that hears that the exception is nested.
    Nested(u32),
    Filter,
    /// A frame that the program leaves, and with which flags.
    Leaves(u32, u32),
    /// Not a person: from here on they are asked about another exception.
    Instead(Another),
}
use Who::{Filter, Frame, Instead, Leaves, Listed, Nested};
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
            first: Handlers::default(),
            after: Handlers::default(),
            says: BTreeMap::new(),
            frame_says: BTreeMap::new(),
            once: BTreeMap::new(),
            was_leaving: None,
            was_ending: false,
            found: vec![],
            never_ends: false,
            filter: None,
            asked: vec![],
            odd: 0,
            shown: registers.clone(),
            changes: None,
            then_says: ASKS_ON,
            leaves_in_rbx: 0,
        };
        (notes, registers)
    }
    /// What its handler answers. If this was the last frame below one that an earlier pass was asking, the dispatcher's own frame speaks instead.
    fn answers(&mut self, number: u32) -> Says<'_> {
        let is_below = |(from, ..): &(u32, _, _)| *from == number;
        if !self.was_leaving.as_ref().is_some_and(is_below) {
            let once = self.once.remove(&number);
            let always = self.frame_says.get(&number).copied();
            return Says::Answer(once.or(always).unwrap_or(FRAME_ASKS_ON));
        }
        let (_, there, how_far) = self.was_leaving.as_ref().expect("this one");
        if self.was_ending {
            Says::WasEnding(there, *how_far)
        } else {
            Says::WasUnwinding(there, *how_far)
        }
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
        list.add(handler(number), end)
    }
    fn run(&mut self, registers: &Registers) -> Verdict {
        self.run_one(registers, true)
    }
    fn run_one(&mut self, registers: &Registers, may_go_on: bool) -> Verdict {
        let memory = memory();
        self.shown.clone_from(registers);
        let exception = Exception { may_go_on };
        let from = &mut registers.clone();
        dispatch(exception, from, &[module(&memory)], self.range(), self)
    }
}
impl Program for Notes {
    fn registers(&self) -> Registers {
        self.shown.clone()
    }
    fn read(&mut self, StackVa(at): StackVa) -> Option<u64> {
        let at = at
            .checked_sub(STACK)
            .expect("it's asked about the stack only");
        assert_eq!(at % 8, self.odd, "it's asked about words");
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
    fn ask_frame(&mut self, its: &Asked<'_, '_>) -> Says<'_> {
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
        if its.flags() == 0x10 {
            *self.asked.last_mut().expect("this frame") = Nested(number)
        } else {
            assert_eq!(its.flags(), 0, "no search was there before");
        }
        self.found.push((number, its.how_far));
        self.answers(number)
    }
    fn ask_left(&mut self, its: &Left<'_, '_>, lands_with: &mut Registers) -> Says<'_> {
        let number = (its.function.begins.0 - CODE) / LONG;
        // Its own registers, and not those of its caller.
        assert_eq!(its.registers.pc, CodeVa(inside(number)));
        assert_eq!(its.registers.sp(), its.established);
        self.asked.push(Leaves(number, its.flags()));
        if its.lands_here {
            assert_eq!(lands_with, its.registers, "the frame's own");
            lands_with.set(Register::Rbx, self.leaves_in_rbx)
        }
        self.found.push((number, its.how_far));
        self.answers(number)
    }
    fn ask_filter(&mut self) -> Option<i32> {
        if let Some(change) = self.changes.take() {
            change(self)
        }
        self.filter.inspect(|_| self.asked.push(Filter))
    }
    fn instead(&mut self, what: Another, registers: &Registers) {
        self.shown.clone_from(registers);
        if self.never_ends {
            return;
        }
        // Whoever it was says so only once.
        self.frame_says.clear();
        self.says.values_mut().for_each(|says| *says = ASKS_ON);
        if let Some((_, first)) = self.first.next(None) {
            self.says.insert(first, self.then_says);
        }
        self.filter = None;
        self.asked.push(Instead(what))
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
/// If a frame or the filter says "go on" after such an exception, that's another one, and everybody is asked about it. If somebody out of the
/// list says so, the program just goes on (`handler_rules-final-list.json`).
#[test]
fn a_final_exception_stays_final() {
    let who: [fn(&mut Notes); 3] = [
        |notes| {
            notes.frame_says.insert(2, FRAME_GOES_ON);
        },
        |notes| {
            notes.says.insert(handler(7), GOES_ON);
        },
        |notes| notes.filter = Some(GOES_ON),
    ];
    for (goes_on, before) in who.into_iter().zip([
        &[Listed(7), Frame(2)][..],
        &[Listed(7)],
        &[Listed(7), Frame(2), Filter],
    ]) {
        for may_go_on in [false, true] {
            let (mut notes, registers) = Notes::with_frames(&[2]);
            notes.add(List::First, 7, End::Front, ASKS_ON);
            notes.add(List::Continue, 1, End::Front, ASKS_ON);
            goes_on(&mut notes);
            let mut expected = before.to_vec();
            let found = if may_go_on {
                expected.push(Listed(1));
                notes.run_one(&registers, true)
            } else if before.len() == 1 {
                expected.push(Listed(1));
                let found = notes.run_one(&registers, false);
                assert_eq!(notes.asked, expected, "asked in another order");
                found
            } else {
                expected.extend([Instead(Another::MayNotGoOn), Listed(7), Frame(2)]);
                notes.run_one(&registers, false)
            };
            assert_eq!(notes.asked, expected, "it went on after a final exception");
            let wanted = if may_go_on || before.len() == 1 {
                Verdict::GoesOn
            } else {
                Verdict::NobodyTookIt
            };
            assert_eq!(found, wanted);
        }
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
        notes.first.0.remove(&turn).expect("it's there");
    });
    assert_eq!(itself, [1, 2, 3].map(Listed));
    let the_next = ask(|notes| {
        let (turn, _) = notes.first.next(None).expect("the one that runs");
        let (turn, _) = notes.first.next(Some(turn)).expect("the second");
        notes.first.0.remove(&turn).expect("it's there");
    });
    assert_eq!(the_next, [1, 3].map(Listed));
    // In front of the one that runs is too late for this time.
    let more = ask(|notes| {
        notes.add(List::First, 8, End::Front, ASKS_ON);
        notes.add(List::First, 9, End::Back, ASKS_ON);
    });
    assert_eq!(more, [1, 2, 3, 9].map(Listed));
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
        // Whatever it says.
        notes.add(List::Continue, 1, End::Front, GOES_ON);
        registers.set(Register::Rbp, rbp);
        // It returns to itself, wherever its stack is.
        notes.stack.fill(inside(0));
        notes.shown = registers.clone();
        let exception = Exception { may_go_on: true };
        let range = notes.range();
        let from = &mut registers;
        let verdict = dispatch(exception, from, &[module(&memory)], range, &mut notes);
        let heard = notes.asked.pop_if(|last| *last == Listed(1));
        (verdict, notes.asked, heard.is_some())
    };
    // The first step goes up. The second one finds the same frame again.
    let (verdict, asked, heard) = search(STACK + 0x10);
    assert_eq!(
        asked,
        [Frame(0)],
        "a frame that isn't above the last one was asked"
    );
    assert_eq!(verdict, Verdict::Lost(Lost::Frame(StackVa(STACK + 0x20))));
    assert!(heard, "the continue handlers haven't heard");
    // Below the stack, and above it. The first one of these has its last word on the stack.
    let above = STACK + 0x1000;
    let nowhere = |at| Lost::Unwind(BadUnwind::Stack(StackVa(at)));
    for (rbp, why) in [
        (STACK - 8, Lost::Frame(StackVa(STACK - 8))),
        (STACK - 16, nowhere(STACK - 8)),
        (above, nowhere(above + 8)),
        (u64::MAX - 3, nowhere(4)),
    ] {
        let (verdict, asked, heard) = search(rbp);
        assert!(heard, "the continue handlers haven't heard");
        assert_eq!(asked, [], "a frame at {rbp:#x} was asked");
        assert_eq!(verdict, Verdict::Lost(why));
    }
}
/// "EXCEPTION_INVALID_DISPOSITION": "An exception handler returned an invalid disposition to the exception dispatcher".
#[test]
fn an_answer_that_nobody_knows_is_another_exception() {
    for answer in [-1, 4, i32::MAX] {
        let (mut notes, registers) = Notes::with_frames(&[2, 4]);
        notes.frame_says.insert(2, answer);
        assert_eq!(notes.run(&registers), Verdict::NobodyTookIt);
        let expected = [Frame(2), Instead(Another::BadAnswer), Frame(2), Frame(4)];
        assert_eq!(notes.asked, expected, "after the answer {answer}");
    }
}
/// A handler out of the first list says "go on" to the exception that came instead. That is as good as if it had said so to the first one.
#[test]
fn whoever_goes_on_after_another_exception_is_heard() {
    let (mut notes, registers) = Notes::with_frames(&[2, 4]);
    notes.add(List::First, 7, End::Front, ASKS_ON);
    notes.add(List::Continue, 1, End::Front, ASKS_ON);
    notes.frame_says.insert(2, 4);
    notes.then_says = GOES_ON;
    assert_eq!(notes.run(&registers), Verdict::GoesOn);
    let instead = Instead(Another::BadAnswer);
    let expected = [Listed(7), Frame(2), instead, Listed(7), Listed(1)];
    assert_eq!(notes.asked, expected, "nobody has heard that it goes on");
}
/// `handler_rules-answers-2.json`: each frame further up hears that the exception is nested, and the filter hears nothing.
#[test]
fn a_frame_says_that_it_is_nested() {
    let (mut notes, registers) = Notes::with_frames(&[2, 1, 4, 6]);
    notes.filter = Some(GOES_ON);
    notes.add(List::Continue, 1, End::Front, ASKS_ON);
    notes.frame_says.insert(2, 2);
    let found = notes.run(&registers);
    let expected = [Frame(2), Nested(4), Nested(6), Listed(1)];
    assert_eq!(notes.asked, expected, "after the answer 2");
    assert_eq!(found, Verdict::Lost(Lost::Nested));
}
/// `handler_rules-answers-3.json`: the same frame is asked again, and the one above it isn't.
#[test]
fn a_frame_says_that_two_searches_met() {
    for (frames, more) in [
        (&[2, 4, 6][..], &[Frame(6), Filter][..]),
        (&[2, 1, 4], &[Frame(4), Filter]),
        (&[2, 4], &[Filter]),
        (&[2], &[Filter]),
    ] {
        let (mut notes, registers) = Notes::with_frames(frames);
        notes.filter = Some(0);
        notes.once.insert(2, 3);
        assert_eq!(notes.run(&registers), Verdict::NobodyTookIt);
        let expected = [&[Frame(2), Frame(2)], more].concat();
        assert_eq!(notes.asked, expected, "after the answer 3");
    }
    // It never says anything else.
    let (mut notes, registers) = Notes::with_frames(&[2]);
    notes.frame_says.insert(2, 3);
    assert_eq!(notes.run(&registers), Verdict::Lost(Lost::TooLong));
}
/// `handler_rules.json`: a handler from the list moves the program to frame 1, and frame 2 is never asked.
#[test]
fn the_way_up_begins_where_the_list_has_left_the_program() {
    let (mut notes, registers) = Notes::with_frames(&[2, 4]);
    notes.add(List::First, 1, End::Front, ASKS_ON);
    notes.changes = Some(|notes| {
        let outer = STACK + 8 * (words(2) as u64 + 1);
        notes.shown = Registers::new(CodeVa(inside(4)));
        notes.shown.set(Register::Rsp, outer)
    });
    assert_eq!(notes.run(&registers), Verdict::NobodyTookIt);
    let expected = [Listed(1), Frame(4)];
    assert_eq!(notes.asked, expected, "another frame was asked first");
}
/// Frames and the filter can say "go on" for ever. The list is short enough for that to end before all steps are used up.
#[test]
fn a_program_has_room_for_so_many_exceptions() {
    let (mut notes, registers) = Notes::with_frames(&[2]);
    notes.frame_says.insert(2, FRAME_GOES_ON);
    notes.never_ends = true;
    let found = notes.run_one(&registers, false);
    assert_eq!(found, Verdict::Lost(Lost::TooMany));
    let count = notes.asked.iter().filter(|who| **who == Frame(2)).count();
    assert!((100..1000).contains(&count), "asked {count} times");
}
/// A program can move its stack pointer to any place. Real Windows then asks nobody but the lists (`handler_rules-odd.json`).
#[test]
fn a_stack_pointer_that_is_odd_ends_the_search() {
    let (mut notes, mut registers) = Notes::with_frames(&[2, 1, 4]);
    // The last frame ends with the stack, and then the stack needs a few bytes more.
    notes.odd = 3;
    notes.stack.push(0);
    registers.set(Register::Rsp, STACK + 3);
    notes.filter = Some(GOES_ON);
    let found = notes.run(&registers);
    assert_eq!(notes.asked, [], "a frame of an odd stack was asked");
    let first = STACK + 3 + 8 * (words(2) as u64 + 1);
    assert_eq!(found, Verdict::Lost(Lost::Frame(StackVa(first))));
}
/// A handler that puts a new one behind itself each time never lets the search end. So all steps are counted together.
#[test]
fn a_search_has_an_end() {
    struct Endless {
        asked: u32,
        /// So long is its list each time.
        list: u32,
        left: u32,
        /// Only the first list has somebody.
        only_first: bool,
        instead: u32,
    }
    impl Program for Endless {
        fn registers(&self) -> Registers {
            Registers::new(CodeVa(1))
        }
        fn read(&mut self, _: StackVa) -> Option<u64> {
            Some(0)
        }
        fn next(&mut self, list: List, after: Option<Turn>) -> Option<(Turn, CodeVa)> {
            if self.only_first && list == List::Continue {
                return None;
            }
            if after.is_none() {
                self.left = self.list
            }
            self.left = self.left.checked_sub(1)?;
            // A list that says the same one again and again is as long as one that grows for ever.
            let turn = after.or(Turn::NOBODY.after())?;
            Some((turn, handler(1)))
        }
        fn ask(&mut self, _: CodeVa) -> i32 {
            self.asked += 1;
            assert!(self.asked < 1 << 24, "the search has no end");
            ASKS_ON
        }
        fn ask_frame(&mut self, _: &Asked<'_, '_>) -> Says<'_> {
            Says::Answer(FRAME_ASKS_ON)
        }
        fn ask_left(&mut self, _: &Left<'_, '_>, _: &mut Registers) -> Says<'_> {
            Says::Answer(FRAME_ASKS_ON)
        }
        fn instead(&mut self, _: Another, _: &Registers) {
            self.instead += 1
        }
        fn ask_filter(&mut self) -> Option<i32> {
            Some(GOES_ON)
        }
    }
    let exception = |may_go_on| Exception { may_go_on };
    // Only a return address.
    let stack = StackRange {
        from: StackVa(0),
        to: StackVa(8),
    };
    let endless = |list| Endless {
        asked: 0,
        list,
        left: 0,
        only_first: false,
        instead: 0,
    };
    let mut asks_on = endless(u32::MAX);
    let from = &mut Registers::new(CodeVa(0));
    let verdict = dispatch(exception(true), from, &[], stack, &mut asks_on);
    assert_eq!(verdict, Verdict::Lost(Lost::TooLong));
    // Nobody can go on after this one, and the filter always says so. Each time that is another exception, and the list is long.
    let mut goes_on = endless(1 << 17);
    let verdict = dispatch(exception(false), from, &[], stack, &mut goes_on);
    assert_eq!(verdict, Verdict::Lost(Lost::TooLong));
    assert!(goes_on.instead > 0, "there was only one exception");
    // The first list uses up all steps but a few, and then all of them. Whatever comes after it has only what is left.
    const ALL: u32 = 1 << 22;
    for (list, wanted) in [
        (ALL - 100, Verdict::GoesOn),
        (ALL, Verdict::Lost(Lost::TooLong)),
    ] {
        let from = &mut Registers::new(CodeVa(0));
        let mut one = Endless {
            only_first: true,
            ..endless(list)
        };
        let verdict = dispatch(exception(true), from, &[], stack, &mut one);
        assert_eq!(
            verdict, wanted,
            "the steps began anew after {list} handlers"
        )
    }
    // A stack of 8 MiB that is full of the smallest frames isn't too long.
    let (mut notes, mut registers) = Notes::with_frames(&[1]);
    notes.stack = vec![1; 1 << 20];
    *notes.stack.last_mut().expect("a word") = 0;
    registers.pc = CodeVa(1);
    assert_eq!(notes.run(&registers), Verdict::NobodyTookIt);
}

/// The frame of each of these functions, from the innermost on.
fn frames(functions: &[u32]) -> Vec<StackVa> {
    let mut at = STACK;
    let mut one = |function: &u32| {
        let its = at;
        at += 8 * (words(*function) as u64 + 1);
        StackVa(its)
    };
    functions.iter().map(&mut one).collect()
}
#[test]
fn every_frame_on_the_way_is_left() {
    const LEFT_IN_RBX: u64 = 0xa2;
    let functions = [1, 4, 3, 6, 2, 0];
    let frames = frames(&functions);
    let memory = memory();
    let land_at = |frame| {
        let (mut notes, mut registers) = Notes::with_frames(&functions);
        notes.leaves_in_rbx = LEFT_IN_RBX;
        let to = Landing {
            frame,
            at: CodeVa(BASE + 0x1234),
            value: 0x77,
        };
        let range = notes.range();
        let found = land(
            &mut registers,
            Way::Lands(to),
            &[module(&memory)],
            range,
            &mut notes,
        );
        (found.map(|()| registers), notes.asked)
    };
    // The last one is told that it goes on there. Those further out hear nothing.
    let (found, asked) = land_at(frames[3]);
    assert_eq!(asked.len(), 2, "not every frame has heard");
    assert_eq!(asked[0], Leaves(4, 0x2));
    assert_eq!(asked[1], Leaves(6, 0x22), "nobody says that it's the last");
    let found = found.expect("the frame is there");
    assert_eq!(found.pc, CodeVa(inside(6)), "it's still where it was there");
    assert_eq!(found.sp(), frames[3]);
    let rbx = found.get(Register::Rbx);
    assert_eq!(rbx, LEFT_IN_RBX, "what its handler has changed");
    // It may have no handler, or be the first one.
    let (found, asked) = land_at(frames[2]);
    assert_eq!(asked, [Leaves(4, 0x2)]);
    assert_eq!(found.expect("it's there").sp(), frames[2]);
    let (found, asked) = land_at(frames[0]);
    assert_eq!(asked, []);
    assert_eq!(found.expect("it's there").sp(), frames[0]);
}
/// `handler_edges-nowhere.json`: nobody has taken an exception.
#[test]
fn every_frame_hears_of_the_end() {
    let functions = [1, 4, 3, 6, 2, 0];
    let memory = memory();
    let all = || {
        let (mut notes, registers) = Notes::with_frames(&functions);
        notes.frame_says.insert(6, FRAME_ASKS_ON);
        (notes, registers)
    };
    let (mut notes, registers) = all();
    let range = notes.range();
    let found = leave_all(registers, &[module(&memory)], range, &mut notes);
    let expected = [4, 6, 2, 0].map(|one| Leaves(one, 0x2));
    assert_eq!(notes.asked, expected, "not every frame has heard");
    assert_eq!(found, Ok(()));
    // One of them says what no page describes.
    let (mut notes, registers) = all();
    notes.frame_says.insert(6, 4);
    let found = leave_all(registers, &[module(&memory)], range, &mut notes);
    assert_eq!(notes.asked, expected[..2]);
    assert_eq!(found, Err(Lost::Answer(4)));
}
/// `handler_ends-leaves-all.json`: the program names no frame where it goes on.
#[test]
fn a_program_may_leave_all_of_its_frames() {
    let memory = memory();
    let (mut notes, mut registers) = Notes::with_frames(&[1, 4, 3, 6, 2, 0]);
    let range = notes.range();
    let found = land(
        &mut registers,
        Way::LeavesAll,
        &[module(&memory)],
        range,
        &mut notes,
    );
    let expected = [4, 6, 2, 0].map(|one| Leaves(one, 0x6));
    assert_eq!(notes.asked, expected, "nobody says that all are left");
    assert_eq!(found, Ok(()));
}
/// `odd_unwinds-nowhere.json`: a program calls the address 0. Its handlers run above our dispatcher's frame, and from there the way up comes to 0 again.
#[test]
fn a_call_of_nothing_isnt_the_end() {
    let mut memory = memory();
    // Function 1 is the dispatcher: the CPU has stopped the program in the next frame ("UWOP_PUSH_MACHFRAME").
    let data = (DATA + 0x20) as usize;
    memory[data..data + 6].copy_from_slice(&[1, 0, 1, 0, 0, 10]);
    let there = || {
        let (mut notes, mut registers) = Notes::with_frames(&[4, 2]);
        registers.pc = CodeVa(inside(1));
        // Where it was, and its stack. That has nothing but the address behind the call.
        let below = [0, 0x33, 0x202, STACK + 40, 0x2b, inside(4)];
        notes.stack.splice(0..0, below);
        notes.shown.clone_from(&registers);
        (notes, registers)
    };
    let modules = [module(&memory)];
    let (mut notes, mut registers) = there();
    let range = notes.range();
    let exception = Exception { may_go_on: true };
    let verdict = dispatch(exception, &mut registers, &modules, range, &mut notes);
    assert_eq!(notes.asked, [Frame(4), Frame(2)], "the frames above it");
    assert_eq!(verdict, Verdict::NobodyTookIt);
    let (mut notes, mut registers) = there();
    let frame = StackVa(STACK + 48 + 8 * (words(4) as u64 + 1));
    let to = Landing {
        frame,
        at: CodeVa(BASE),
        value: 0,
    };
    let found = land(&mut registers, Way::Lands(to), &modules, range, &mut notes);
    assert_eq!(notes.asked, [Leaves(4, 0x2), Leaves(2, 0x22)]);
    assert_eq!((found, registers.sp()), (Ok(()), frame));
}
/// A crash reporter goes up the stack with the registers that it's shown, up to the end, and then says "ask the next one".
#[test]
fn a_filter_may_change_the_registers() {
    let (mut notes, registers) = Notes::with_frames(&[1, 4, 6]);
    let memory = memory();
    notes.shown.clone_from(&registers);
    notes.filter = Some(ASKS_ON);
    notes.changes = Some(|notes| {
        notes.shown.pc = CodeVa(0);
        notes.shown.set(Register::Rsp, notes.range().to.0)
    });
    let (range, mut from) = (notes.range(), Registers::new(CodeVa(0)));
    let exception = Exception { may_go_on: true };
    let modules = [module(&memory)];
    let verdict = dispatch(exception, &mut from, &modules, range, &mut notes);
    assert_eq!(verdict, Verdict::NobodyTookIt);
    assert_eq!(notes.shown.pc, CodeVa(0), "the filter has changed nothing");
    let found = leave_all(from, &modules, range, &mut notes);
    let expected = [Frame(4), Frame(6), Filter, Leaves(4, 0x2), Leaves(6, 0x2)];
    assert_eq!(notes.asked, expected, "not every frame has heard");
    assert_eq!(found, Ok(()));
}
/// The same, but it says "go on", and nobody can after this one. The exception that comes instead begins where the first one did.
#[test]
fn a_filter_may_go_up_and_say_go_on() {
    let (mut notes, registers) = Notes::with_frames(&[1, 4, 6]);
    let memory = memory();
    notes.shown.clone_from(&registers);
    notes.filter = Some(GOES_ON);
    notes.changes = Some(|notes| {
        notes.shown.pc = CodeVa(0);
        notes.shown.set(Register::Rsp, notes.range().to.0)
    });
    let (range, mut from) = (notes.range(), Registers::new(CodeVa(0)));
    let exception = Exception { may_go_on: false };
    let modules = [module(&memory)];
    let verdict = dispatch(exception, &mut from, &modules, range, &mut notes);
    let instead = Instead(Another::MayNotGoOn);
    let expected = [Frame(4), Frame(6), Filter, instead, Frame(4), Frame(6)];
    assert_eq!(notes.asked, expected, "the frames below haven't heard");
    assert_eq!(verdict, Verdict::NobodyTookIt);
    notes.asked.clear();
    let found = leave_all(from, &modules, range, &mut notes);
    assert_eq!(notes.asked, [Leaves(4, 0x2), Leaves(6, 0x2)]);
    assert_eq!(found, Ok(()));
}
/// `handler_edges-left-3.json`.
#[test]
fn a_frame_that_is_left_is_asked_again() {
    let functions = [1, 4, 6, 2];
    let memory = memory();
    let to = Landing {
        frame: frames(&functions)[2],
        at: CodeVa(BASE + 0x1234),
        value: 0,
    };
    let (mut notes, mut registers) = Notes::with_frames(&functions);
    notes.once.insert(4, 3);
    let range = notes.range();
    let found = land(
        &mut registers,
        Way::Lands(to),
        &[module(&memory)],
        range,
        &mut notes,
    );
    let expected = [Leaves(4, 0x2), Leaves(4, 0x42), Leaves(6, 0x22)];
    assert_eq!(notes.asked, expected, "after the answer 3");
    assert_eq!(found, Ok(()));
    // It never says anything else.
    let (mut notes, mut registers) = Notes::with_frames(&functions);
    notes.frame_says.insert(4, 3);
    let found = land(
        &mut registers,
        Way::Lands(to),
        &[module(&memory)],
        range,
        &mut notes,
    );
    assert_eq!(found, Err(Lost::TooLong));
}
/// An exception came out of the handler of function 6, as its frame was left, and now the frame is left again. `left_twice.exe` asks Windows.
#[test]
fn a_handler_goes_on_where_it_was() {
    let functions = [4, 6, 2];
    let frames = frames(&functions);
    let memory = memory();
    let to = Landing {
        frame: frames[2],
        at: CodeVa(BASE + 0x1234),
        value: 0,
    };
    for was_ending in [false, true] {
        let (mut notes, mut registers) = Notes::with_frames(&functions);
        let mut there = Registers::new(CodeVa(inside(6)));
        there.set(Register::Rsp, frames[1].0);
        notes.was_leaving = Some((4, there, HowFar(12)));
        notes.was_ending = was_ending;
        // It may also say itself that it wants to be asked again.
        notes.once.insert(6, 3);
        let range = notes.range();
        let found = land(
            &mut registers,
            Way::Lands(to),
            &[module(&memory)],
            range,
            &mut notes,
        );
        assert_eq!(found, Ok(()));
        let [first, again, once_more, next] = notes.found[..] else {
            panic!("another way: {:?}", notes.asked)
        };
        assert_eq!(first, (4, HowFar(0)));
        let again_and = "it begins again, and was ending";
        assert_eq!(again, (6, HowFar(12)), "{again_and}: {was_ending}");
        assert_eq!(once_more, again, "it has said so itself");
        assert_eq!(next, (2, HowFar(0)), "the next one begins in the middle");
    }
}
/// The search for whoever takes that exception comes to the same frame first, and its handler finds the same number there (`left_twice.json`).
#[test]
fn a_search_finds_where_a_handler_was() {
    let functions = [4, 6, 2];
    for was_ending in [false, true] {
        let (mut notes, registers) = Notes::with_frames(&functions);
        let mut there = Registers::new(CodeVa(inside(6)));
        there.set(Register::Rsp, frames(&functions)[1].0);
        notes.was_leaving = Some((4, there, HowFar(12)));
        notes.was_ending = was_ending;
        notes.run(&registers);
        // If nobody takes it, a program that isn't ending already leaves its frames. That's another pass.
        let [first, again, next, ..] = notes.found[..] else {
            panic!("another way: {:?}", notes.asked)
        };
        assert_eq!(first, (4, HowFar(0)));
        assert_eq!(again, (6, HowFar(12)), "it's asked as if it were new");
        let or = "the next one has done nothing yet";
        assert_eq!(next, (2, HowFar(0)), "{or}");
    }
}
/// "RtlRestoreContext", and `calls_first.exe`.
#[test]
fn a_record_names_who_is_called_first() {
    let record = |code: NtStatus, count| ExceptionRecord {
        code: code.as_u32(),
        count,
        arguments: [BASE; 15],
        flags: 0,
        before: 0,
        address: BASE,
        unused: 0,
    };
    let calls = |code, count| called_first(&record(code, count));
    let its = NtStatus::STATUS_UNWIND_CONSOLIDATE;
    assert_eq!(calls(its, 1), Some(CodeVa(BASE)));
    assert_eq!(calls(its, 3), Some(CodeVa(BASE)));
    let ordinary = calls(NtStatus::STATUS_ACCESS_VIOLATION, 2);
    assert_eq!(ordinary, None, "an ordinary exception");
    assert_eq!(calls(its, 0), None, "there is no argument");
    let (target, frame) = (CodeVa(BASE + 1), StackVa(STACK));
    let there = CodeVa(BASE + 2);
    let at = |code, count| {
        let mut registers = Registers::new(there);
        let to = Landing {
            frame,
            at: target,
            value: 0x77,
        };
        to.lands(&record(code, count), &mut registers);
        assert_eq!(registers.get(Register::Rax), 0x77);
        registers.pc
    };
    assert_eq!(at(NtStatus::STATUS_UNWIND, 0), target);
    for count in [0, 1, 3] {
        assert_eq!(at(its, count), there, "it stays where it was");
    }
}
/// The number is for that one frame. The next one finds 0, however the search gets there.
#[test]
fn a_search_forgets_where_a_handler_was() {
    let finds = |functions: &[u32], once: Option<i32>| {
        let (mut notes, registers) = Notes::with_frames(functions);
        let mut there = Registers::new(CodeVa(inside(functions[1])));
        there.set(Register::Rsp, frames(functions)[1].0);
        notes.was_leaving = Some((4, there, HowFar(12)));
        // Then the program doesn't leave its frames afterwards.
        notes.was_ending = true;
        notes.once.extend(once.map(|says| (functions[1], says)));
        notes.run(&registers);
        notes.found
    };
    // A function with nothing but a `__finally` has a handler for the second pass alone.
    let between = "the frame between them has no handler";
    let found = finds(&[4, 5, 2], None);
    assert_eq!(found, [(4, HowFar(0)), (2, HowFar(0))], "{between}");
    // After an answer of 3 the same frame is asked again, and the one above it isn't.
    let [_, first, again, next] = finds(&[4, 6, 1, 2], Some(3))[..] else {
        panic!("another way")
    };
    assert_eq!(first, (6, HowFar(12)));
    assert_eq!(again, first, "it has asked for that itself");
    assert_eq!(next, (2, HowFar(0)));
}
#[test]
fn a_landing_that_isnt_there_is_refused() {
    let functions = [1, 4, 6, 2];
    let frames = frames(&functions);
    let memory = memory();
    let last = StackVa(frames[3].0 + 0x100);
    for (frame, heard) in [
        // Between two frames, above all of them, and below.
        (StackVa(frames[2].0 + 8), &[Leaves(4, 2), Leaves(6, 2)][..]),
        (last, &[Leaves(4, 2), Leaves(6, 2), Leaves(2, 2)]),
        (StackVa(STACK - 8), &[]),
    ] {
        let (mut notes, mut registers) = Notes::with_frames(&functions);
        let to = Landing {
            frame,
            at: CodeVa(0),
            value: 0,
        };
        let range = notes.range();
        let found = land(
            &mut registers,
            Way::Lands(to),
            &[module(&memory)],
            range,
            &mut notes,
        );
        assert_eq!(notes.asked, heard, "frames were left for nothing");
        assert_eq!(found, Err(Lost::Frame(frame)));
        let another = found.err().and_then(Lost::another);
        assert_eq!(another, Some(Another::NoSuchFrame), "no other exception");
    }
    // A handler can't say here that the program goes on.
    for answer in [0, 2, 4, -1] {
        let (mut notes, mut registers) = Notes::with_frames(&functions);
        notes.frame_says.insert(4, answer);
        let to = Landing {
            frame: frames[3],
            at: CodeVa(0),
            value: 0,
        };
        let range = notes.range();
        let found = land(
            &mut registers,
            Way::Lands(to),
            &[module(&memory)],
            range,
            &mut notes,
        );
        assert_eq!(found, Err(Lost::Answer(answer)));
        let another = found.err().and_then(Lost::another);
        assert_eq!(another, Some(Another::BadAnswer), "no other exception");
        assert_eq!(notes.asked, [Leaves(4, 2)]);
    }
}
