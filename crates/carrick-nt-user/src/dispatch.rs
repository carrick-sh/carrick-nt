//! Who is asked about an exception, and in which order: "Vectored Exception Handling", "x64 exception handling" and
//! "SetUnhandledExceptionFilter".
//!
//! This is the first pass. Whoever takes the exception starts the second one, which is [`land`](crate::land).
//!
//! The handlers are a program's own, and so are its stack and its unwind data. Whatever they say, the search ends.
use crate::{BadUnwind, CodeVa, Frame, Function, Handles, Left, Module, Registers, Rva, StackVa};
use carrick_wire::wrong;
use core::fmt;

/// How much one search may still do. Everything that a program can make longer costs something: a handler, a frame, an unwind code.
#[derive(Debug)]
pub struct Steps(u32);
impl Steps {
    /// Bare: a count. A full stack of 8 MiB with nothing but return addresses has a quarter of that.
    const MOST: u32 = 1 << 22;
    /// For a whole search.
    pub fn for_a_search() -> Steps {
        Steps(Self::MOST)
    }
    /// Bare: a count.
    pub(crate) fn spend(&mut self, count: u32) -> Option<()> {
        if !wrong!(ASearchHasNoEnd) {
            self.0 = self.0.checked_sub(count)?;
        }
        Some(())
    }
}

/// The stack of the thread that has the exception.
#[derive(Clone, Copy, Debug)]
pub struct StackRange {
    /// Its lowest address.
    pub from: StackVa,
    /// The first one above it.
    pub to: StackVa,
}
impl StackRange {
    /// Whether a word of 64 bits lies there. It may lie anywhere, also at an address that isn't a multiple of 8.
    pub(crate) fn has_word(&self, StackVa(at): StackVa) -> bool {
        at >= self.from.0 && at.checked_add(8).is_some_and(|end| end <= self.to.0)
    }
    /// A frame can begin at the very end, if nothing is left in it. It never begins at an address that isn't a multiple of 8, and real Windows
    /// asks no frame of such a stack either (`handler_rules-odd.json`).
    pub(crate) fn has(&self, at: StackVa) -> bool {
        (self.from..=self.to).contains(&at) && (at.0.is_multiple_of(8) || wrong!(AStackMayBeOdd))
    }
}

/// Which list of handlers a program has made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum List {
    /// `AddVectoredExceptionHandler`: they are asked before anybody else.
    First,
    /// `AddVectoredContinueHandler`: they hear that the program goes on.
    Continue,
}
/// Where a program wants to have a new handler in a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// In front of all others.
    Front,
    /// Behind them.
    Back,
}
/// Where a handler has its turn in its list. The next one has a higher number, so a list may change while somebody goes through it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Turn(i64);
impl Turn {
    /// What a program gets for its handler. It's never 0, because the turns begin with 1 and -1.
    ///
    /// Bare: the program only gives it back.
    pub fn handle(self) -> u64 {
        self.0.cast_unsigned()
    }
    /// Bare: whatever the program gives back.
    pub fn of(handle: u64) -> Turn {
        Turn(handle.cast_signed())
    }
}

/// A frame that has a handler, as the handler has to hear of it.
#[derive(Clone, Copy, Debug)]
pub struct Asked<'a, 'm> {
    /// Where the program was in this frame.
    pub at: CodeVa,
    /// The program or the library that it was in.
    pub module: &'m Module<'a>,
    /// And the function.
    pub function: Function,
    /// The frame itself.
    pub established: StackVa,
    /// Its handler.
    pub handler: CodeVa,
    /// The handler's own data.
    pub data: CodeVa,
    /// The registers of the frame's caller.
    pub caller: &'m Registers,
    /// An earlier exception was asking this frame, or one below it, as the new one came. So this one happened inside a handler.
    pub nested: bool,
}
impl Asked<'_, '_> {
    /// Bare: what the handler finds in the record's flags beside its own: `EXCEPTION_NESTED_CALL`.
    pub fn flags(&self) -> u32 {
        if self.nested && !wrong!(NobodySaysNested) {
            0x10
        } else {
            0
        }
    }
}

/// What the handler of a frame has said.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Says<'p> {
    /// Bare: a number, until [`dispatch`] or [`land`](crate::land) has read it.
    Answer(i32),
    /// It's no frame of the program's. An earlier search was asking a handler from there as the new exception came.
    WasAsking(StackVa),
    /// The same for the second pass. These are the registers of the frame that it was asking, and all below it are done with.
    WasUnwinding(&'p Registers),
}
/// Another exception, because somebody has answered what can't be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Another {
    /// Somebody said that the program goes on, and it can't: `EXCEPTION_NONCONTINUABLE_EXCEPTION`.
    MayNotGoOn,
    /// The handler of a frame has said something that no page describes: `EXCEPTION_INVALID_DISPOSITION`.
    BadAnswer,
}

/// The program that has the exception. Whoever calls [`dispatch`] knows how to call a function of it, and has the record and the registers
/// that the handlers are shown.
///
/// A handler that raises an exception itself has the dispatcher's own frames above it, and a new search goes through them. Those from which
/// [`ask_frame`](Program::ask_frame) and [`ask_left`](Program::ask_left) call a handler have to say so, with [`Says::WasAsking`] and
/// [`Says::WasUnwinding`]. For a handler out of a list and for the filter there is nothing to say, so those frames need no handler.
///
/// Bare: what a handler answers is a number until [`dispatch`] has read it.
pub trait Program {
    /// The registers that the handlers are shown. Each of them may have changed them.
    fn registers(&self) -> Registers;
    /// Reads the stack. `None` if nobody can. It's only asked about words inside the [`StackRange`]. Such a word may lie anywhere there:
    /// a program can set its stack pointer to a place that isn't a multiple of 8.
    fn read(&mut self, at: StackVa) -> Option<u64>;
    /// The handler that has its turn after that one, or the first. The program may change its lists whenever a handler runs.
    fn next(&mut self, list: List, after: Option<Turn>) -> Option<(Turn, CodeVa)>;
    /// Calls a handler out of a list.
    fn ask(&mut self, handler: CodeVa) -> i32;
    /// Calls the handler of a frame.
    fn ask_frame(&mut self, its: &Asked<'_, '_>) -> Says<'_>;
    /// Calls the handler of a frame that the program leaves.
    fn ask_left(&mut self, its: &Left<'_, '_>) -> Says<'_>;
    /// Calls the filter for what nobody handles. `None` if the program has set none.
    fn ask_filter(&mut self) -> Option<i32>;
    /// From now on the handlers hear of this exception instead. It happened at the same place, and nobody can go on after it.
    fn instead(&mut self, what: Another);
}

/// `EXCEPTION_CONTINUE_EXECUTION`, which handlers out of a list and the filter say.
const GOES_ON: i32 = -1;
/// What the handler of a frame says: `EXCEPTION_DISPOSITION`.
const FRAME_GOES_ON: i32 = 0;
pub(crate) const FRAME_ASKS_THE_NEXT: i32 = 1;
/// `ExceptionNestedException` and `ExceptionCollidedUnwind`. They are meant for the frames of Windows' own dispatcher. Ours say
/// [`Says::WasAsking`] and [`Says::WasUnwinding`] instead. A program can say them too, and then this happens on real Windows
/// (`handler_rules-answers-2.json` and `-3.json`):
///
/// - After the first one, all frames further up hear that the exception is nested, and the filter isn't asked.
/// - After the second one, the same frame is asked once more. If it then asks the next one, the frame above it is left out.
const FRAME_SAYS_NESTED: i32 = 2;
const FRAME_SAYS_COLLIDED: i32 = 3;

/// What came out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The program goes on, with the registers as the handlers left them.
    GoesOn,
    /// Everybody was asked. The program ends with the exception's code, or with that of the last one that came [`instead`](Program::instead).
    NobodyTookIt,
    /// The search can't go on, so the filter isn't asked. The program ends with the exception's code too, unless there were
    /// [too many](Lost::TooMany).
    Lost(Lost),
}
/// Why a search can't go on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lost {
    /// There is no way up from a frame.
    Unwind(BadUnwind),
    /// A frame lies outside of the stack, or not above the one before it.
    Frame(StackVa),
    /// While the program left a frame, its handler has said something that no page describes.
    ///
    /// Bare: whatever it said.
    Answer(i32),
    /// A frame has said that the exception is nested, and nobody knows in which other one. So that's true up to the end.
    Nested,
    /// It took more steps than one search may take, with all exceptions that came instead of the first one.
    TooLong,
    /// Each exception led to another one, until the program had no room for more: it ends with `EXCEPTION_ACCESS_VIOLATION`.
    TooMany,
}
impl fmt::Display for Lost {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Lost::Unwind(why) => why.fmt(f),
            Lost::Frame(StackVa(at)) => write!(f, "there can't be a frame at {at:#x}"),
            Lost::Answer(answer) => write!(f, "no handler can answer {answer}"),
            Lost::Nested => f.write_str("the exception is nested in another one that isn't there"),
            Lost::TooMany => f.write_str("each exception leads to another one"),
            Lost::TooLong => f.write_str("the search for a handler takes too long"),
        }
    }
}
impl From<BadUnwind> for Lost {
    fn from(why: BadUnwind) -> Lost {
        match why {
            BadUnwind::TooLong => Lost::TooLong,
            BadUnwind::Stack(_)
            | BadUnwind::Data(_)
            | BadUnwind::Version
            | BadUnwind::Code
            | BadUnwind::Chain => Lost::Unwind(why),
        }
    }
}

/// What a program says of an exception that it raises.
#[derive(Clone, Copy, Debug)]
pub struct Exception {
    /// Whether it can go on after it.
    pub may_go_on: bool,
}

/// How far a search has come.
enum Found {
    /// Somebody out of the list has said so. That holds even if the exception is final.
    ListGoesOn,
    GoesOn,
    Nobody,
    Instead(Another),
}

/// Asks everybody about an exception, one after the other.
///
/// If a frame or the filter says that the program goes on after an exception that is final, that's another exception, and everybody is asked
/// about that. A program can answer so each time. On real Windows each of them takes more of the stack, and in the end none is left. Here they
/// take none, so they are counted. All of these searches also share their steps.
pub fn dispatch(
    exception: Exception,
    modules: &[Module<'_>],
    stack: StackRange,
    program: &mut impl Program,
) -> Verdict {
    let mut steps = Steps::for_a_search();
    let mut may_go_on = exception.may_go_on;
    let mut room = MOST_INSTEAD;
    loop {
        if wrong!(EachExceptionHasItsOwnSteps) {
            steps = Steps::for_a_search()
        }
        let another = match search(modules, stack, program, &mut steps) {
            Err(why) => {
                if wrong!(NobodyHearsOfALostWay) {
                    return Verdict::Lost(why);
                }
                // Those who want to hear that the program goes on hear this too, on real Windows (`handler_rules-outside.json`).
                return match asks_a_list(List::Continue, program, &mut steps) {
                    // It ends all the same, whatever they say.
                    Ok(_) | Err(_) => Verdict::Lost(why),
                };
            }
            Ok(Found::Nobody) => return Verdict::NobodyTookIt,
            Ok(Found::ListGoesOn) if may_go_on || !wrong!(TheListMayNotGoOn) => break,
            Ok(Found::ListGoesOn) => Another::MayNotGoOn,
            Ok(Found::GoesOn) if may_go_on || wrong!(EveryExceptionIsOver) => break,
            Ok(Found::GoesOn) => Another::MayNotGoOn,
            Ok(Found::Instead(another)) => another,
        };
        // It costs something of its own, because maybe nobody else was asked.
        if steps.spend(1).is_none() {
            return Verdict::Lost(Lost::TooLong);
        }
        let Some(less) = room.checked_sub(1) else {
            return Verdict::Lost(Lost::TooMany);
        };
        room = less;
        program.instead(another);
        may_go_on = false
    }
    if wrong!(ContinueHandlersAreForgotten) {
        return Verdict::GoesOn;
    }
    // If one says "go on", the others aren't asked. That changes nothing for the program.
    match asks_a_list(List::Continue, program, &mut steps) {
        Ok(_) => Verdict::GoesOn,
        Err(why) => Verdict::Lost(why),
    }
}
/// So many exceptions may come instead of the first one. Each `CONTEXT` alone has more than 1 KiB, so a stack of 1 MiB doesn't have room for
/// a thousand. Where exactly it ends on Windows depends on the frames of its dispatcher, which are its own business.
const MOST_INSTEAD: u32 = 256;
fn search(
    modules: &[Module<'_>],
    stack: StackRange,
    program: &mut impl Program,
    steps: &mut Steps,
) -> Result<Found, Lost> {
    let before = wrong!(TheWayUpBeginsAtTheFault).then(|| program.registers());
    if asks_a_list(List::First, program, steps)? {
        return Ok(Found::ListGoesOn);
    }
    // The way up begins where those handlers have left the program.
    let mut from = before.unwrap_or_else(|| program.registers());
    way_up(&mut from, modules, stack, program, steps)
}
/// Asks the frames from there on, and then the filter.
fn way_up(
    registers: &mut Registers,
    modules: &[Module<'_>],
    stack: StackRange,
    program: &mut impl Program,
    steps: &mut Steps,
) -> Result<Found, Lost> {
    let mut caller = registers.clone();
    // An earlier search was asking the frame there as this exception came.
    let mut was_asking = None;
    let mut asked_again = false;
    loop {
        caller.clone_from(registers);
        let up = Up::go(
            &mut caller,
            Handles::Exceptions,
            modules,
            stack,
            program,
            steps,
        )?;
        if let Some((module, (function, handler, data))) = up.handler {
            let established = up.established;
            let its = Asked {
                at: registers.pc,
                module,
                function,
                established,
                handler,
                data: module.address(data),
                caller: &caller,
                nested: was_asking.is_some_and(|there| established <= there),
            };
            match program.ask_frame(&its) {
                Says::Answer(FRAME_GOES_ON) => return Ok(Found::GoesOn),
                Says::Answer(FRAME_ASKS_THE_NEXT) => {}
                Says::Answer(FRAME_SAYS_NESTED) if !wrong!(NobodyMaySayNested) => {
                    was_asking = Some(StackVa(u64::MAX))
                }
                Says::Answer(FRAME_SAYS_COLLIDED) if !wrong!(NobodyMaySayCollided) => {
                    asked_again = true;
                    continue;
                }
                Says::Answer(_) => return Ok(Found::Instead(Another::BadAnswer)),
                Says::WasAsking(there) => was_asking = was_asking.max(Some(there)),
                Says::WasUnwinding(there) => {
                    up.jump(there, registers, stack)?;
                    continue;
                }
            }
        }
        registers.clone_from(&caller);
        if asked_again && registers.pc != CodeVa(0) {
            let kind = Handles::Exceptions;
            Up::go(registers, kind, modules, stack, program, steps)?;
        }
        asked_again = false;
        // Nobody has called a thread's first function. Only here, because a program can also call this address.
        if registers.pc == CodeVa(0) {
            if was_asking.is_some_and(|there| registers.sp() <= there) {
                return Err(Lost::Nested);
            }
            return Ok(if program.ask_filter() == Some(GOES_ON) {
                Found::GoesOn
            } else {
                Found::Nobody
            });
        }
    }
}
fn asks_a_list(list: List, program: &mut impl Program, steps: &mut Steps) -> Result<bool, Lost> {
    let mut last = None;
    while let Some((turn, handler)) = program.next(list, last) {
        steps.spend(1).ok_or(Lost::TooLong)?;
        if program.ask(handler) == GOES_ON {
            return Ok(true);
        }
        last = Some(turn)
    }
    Ok(false)
}
/// One step up, as both passes take it.
pub(crate) struct Up<'a, 'm> {
    pub(crate) established: StackVa,
    /// The frame's handler, if it has one that wants to hear of this pass.
    pub(crate) handler: Option<(&'m Module<'a>, (Function, CodeVa, Rva))>,
    before: StackVa,
}
impl<'a, 'm> Up<'a, 'm> {
    /// `registers` are those of the caller afterwards.
    pub(crate) fn go(
        registers: &mut Registers,
        handles: Handles,
        modules: &'m [Module<'a>],
        stack: StackRange,
        program: &mut impl Program,
        steps: &mut Steps,
    ) -> Result<Up<'a, 'm>, Lost> {
        let (at, before) = (registers.pc, registers.sp());
        let mut read = |at| stack.has_word(at).then(|| program.read(at))?;
        let its = modules.iter().find(|module| module.place(at).is_some());
        let Frame {
            established,
            handler,
        } = match its {
            Some(module) => module.unwind(registers, handles, steps, &mut read)?,
            None => Frame::without_a_module(registers, steps, &mut read)?,
        };
        is_above(before, registers.sp(), stack)?;
        let handler = its.zip(handler);
        if handler.is_some() {
            if !stack.has(established) {
                return Err(Lost::Frame(established));
            }
            steps.spend(1).ok_or(Lost::TooLong)?
        }
        Ok(Up {
            established,
            handler,
            before,
        })
    }
    /// To the frame that an earlier second pass was asking. What lies between is done with.
    pub(crate) fn jump(
        &self,
        there: &Registers,
        registers: &mut Registers,
        stack: StackRange,
    ) -> Result<(), Lost> {
        is_above(self.before, there.sp(), stack)?;
        registers.clone_from(there);
        Ok(())
    }
}
/// Each frame is above the one before, or this would never end.
fn is_above(before: StackVa, now: StackVa, stack: StackRange) -> Result<(), Lost> {
    if (now <= before && !wrong!(AFrameMayGoDown)) || !stack.has(now) {
        return Err(Lost::Frame(now));
    }
    Ok(())
}

/// The handlers that a program has put in one [`List`]. Whoever has it sees to it that only one thread changes it at a time.
#[derive(Debug)]
pub struct Handlers {
    entries: [Option<(Turn, CodeVa)>; Handlers::MOST],
    /// The turns that were given last at both ends. None is given twice, so a turn means one handler for ever.
    lowest: i64,
    highest: i64,
}
impl Default for Handlers {
    fn default() -> Self {
        Self::new()
    }
}
impl Handlers {
    /// How many a program can have in one list.
    pub const MOST: usize = 32;
    /// An empty list.
    pub const fn new() -> Handlers {
        Handlers {
            entries: [None; Self::MOST],
            lowest: 0,
            highest: 0,
        }
    }
    /// Puts a new handler in. `None` if there is no room.
    pub fn add(&mut self, handler: CodeVa, end: End) -> Option<Turn> {
        let room = self.entries.iter_mut().find(|entry| entry.is_none())?;
        let turn = if end == End::Front && !wrong!(TheLastHandlerIsFirst) {
            self.lowest = self.lowest.checked_sub(1)?;
            self.lowest
        } else {
            self.highest = self.highest.checked_add(1)?;
            self.highest
        };
        *room = Some((Turn(turn), handler));
        Some(Turn(turn))
    }
    /// Takes one out. `None` if it isn't there.
    pub fn remove(&mut self, turn: Turn) -> Option<()> {
        let is_it = |entry: &&mut Option<(Turn, CodeVa)>| entry.is_some_and(|(its, _)| its == turn);
        *self.entries.iter_mut().find(is_it)? = None;
        Some(())
    }
    /// The one that has its turn after that one, or the first.
    pub fn next(&self, after: Option<Turn>) -> Option<(Turn, CodeVa)> {
        let all = self.entries.iter().flatten().copied();
        all.filter(|(turn, _)| after.is_none_or(|after| *turn > after))
            .min_by_key(|(turn, _)| *turn)
    }
}
