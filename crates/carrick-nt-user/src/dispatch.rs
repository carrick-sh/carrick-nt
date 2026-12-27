//! Who is asked about an exception, and in which order: "Vectored Exception Handling", "x64 exception handling" and
//! "SetUnhandledExceptionFilter".
//!
//! The handlers are a program's own, and so are its stack and its unwind data. Whatever they say, the search ends.
use crate::{BadUnwind, CodeVa, Frame, Function, Handles, Module, Registers, StackVa};
use carrick_wire::wrong;
use core::{fmt, ops::ControlFlow};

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
    /// Whether a word of 64 bits lies there.
    fn has_word(&self, StackVa(at): StackVa) -> bool {
        at >= self.from.0 && at.checked_add(8).is_some_and(|end| end <= self.to.0)
    }
    /// A frame can begin at the very end, if nothing is left in it.
    fn has(&self, at: StackVa) -> bool {
        (self.from..=self.to).contains(&at)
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
}

/// The program that has the exception. Whoever calls [`dispatch`] knows how to call a function of it, and has the record and the registers
/// that the handlers are shown.
///
/// Bare: what a handler answers is a number until [`dispatch`] has read it.
pub trait Program {
    /// Reads the stack. `None` if nobody can. It's only asked about places inside the [`StackRange`].
    fn read(&mut self, at: StackVa) -> Option<u64>;
    /// The handler that has its turn after that one, or the first. The program may change its lists whenever a handler runs.
    fn next(&mut self, list: List, after: Option<Turn>) -> Option<(Turn, CodeVa)>;
    /// Calls a handler out of a list.
    fn ask(&mut self, handler: CodeVa) -> i32;
    /// Calls the handler of a frame.
    fn ask_frame(&mut self, its: &Asked<'_, '_>) -> i32;
    /// Calls the filter for what nobody handles. `None` if the program has set none.
    fn ask_filter(&mut self) -> Option<i32>;
}

/// `EXCEPTION_CONTINUE_EXECUTION`, which handlers out of a list and the filter say.
const GOES_ON: i32 = -1;
/// What the handler of a frame says: `EXCEPTION_DISPOSITION`.
enum Answer {
    GoesOn,
    AsksTheNext,
}
impl Answer {
    fn read(answer: i32) -> Option<Answer> {
        match answer {
            0 => Some(Answer::GoesOn),
            1 => Some(Answer::AsksTheNext),
            _ => None,
        }
    }
}

/// What came out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The program goes on, with the registers as the handlers left them.
    GoesOn,
    /// Somebody said so, but this exception doesn't allow it. That is a new exception, `EXCEPTION_NONCONTINUABLE_EXCEPTION`.
    MayNotGoOn,
    /// Everybody was asked. The program ends with the exception's code.
    NobodyTookIt,
    /// The search can't go on, so the program ends with the exception's code too, and the filter isn't asked.
    Lost(Lost),
}
/// Why a search can't go on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lost {
    /// There is no way up from a frame.
    Unwind(BadUnwind),
    /// A frame lies outside of the stack, or not above the one before it.
    Frame(StackVa),
    /// A frame's handler has said something that no page describes, or that we can't do yet.
    ///
    /// Bare: whatever it said.
    Answer(i32),
    /// It took more steps than one search may take.
    TooLong,
}
impl fmt::Display for Lost {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Lost::Unwind(why) => why.fmt(f),
            Lost::Frame(StackVa(at)) => write!(f, "there can't be a frame at {at:#x}"),
            Lost::Answer(answer) => write!(f, "no handler can answer {answer}"),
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

/// What a program did when an exception came.
#[derive(Clone, Copy, Debug)]
pub struct Exception<'a> {
    /// Its registers at that moment.
    pub registers: &'a Registers,
    /// Whether it can go on after it. A program that raises one says so.
    pub may_go_on: bool,
}

/// Asks everybody about an exception, one after the other.
pub fn dispatch(
    exception: Exception<'_>,
    modules: &[Module<'_>],
    stack: StackRange,
    program: &mut impl Program,
) -> Verdict {
    let mut steps = Steps::for_a_search();
    let found = search(exception.registers, modules, stack, program, &mut steps);
    let found = found.and_then(|goes_on| {
        if !goes_on {
            return Ok(Verdict::NobodyTookIt);
        }
        if !exception.may_go_on && !wrong!(EveryExceptionIsOver) {
            return Ok(Verdict::MayNotGoOn);
        }
        if !wrong!(ContinueHandlersAreForgotten) {
            // If one says "go on", the others aren't asked. That changes nothing for the program.
            asks_a_list(List::Continue, program, &mut steps)?;
        }
        Ok(Verdict::GoesOn)
    });
    found.unwrap_or_else(Verdict::Lost)
}
/// Whether somebody said that the program goes on.
fn search(
    registers: &Registers,
    modules: &[Module<'_>],
    stack: StackRange,
    program: &mut impl Program,
    steps: &mut Steps,
) -> Result<bool, Lost> {
    if asks_a_list(List::First, program, steps)? {
        return Ok(true);
    }
    // The handlers may change the registers that they are shown. The way up begins where the exception was.
    let mut registers = registers.clone();
    loop {
        if let ControlFlow::Break(()) =
            asks_a_frame(&mut registers, modules, stack, program, steps)?
        {
            return Ok(true);
        }
        // Nobody has called a thread's first function. Only here, because a program can also call this address.
        if registers.pc == CodeVa(0) {
            return Ok(program.ask_filter() == Some(GOES_ON));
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
/// Asks the handler of a frame, if it has one, and goes on to the frame's caller.
fn asks_a_frame(
    registers: &mut Registers,
    modules: &[Module<'_>],
    stack: StackRange,
    program: &mut impl Program,
    steps: &mut Steps,
) -> Result<ControlFlow<()>, Lost> {
    let (at, before) = (registers.pc, registers.sp());
    let mut read = |at| stack.has_word(at).then(|| program.read(at))?;
    let its = modules.iter().find(|module| module.place(at).is_some());
    let Frame {
        established,
        handler,
    } = match its {
        Some(module) => module.unwind(registers, Handles::Exceptions, steps, &mut read)?,
        None => Frame::without_a_module(registers, steps, &mut read)?,
    };
    // Each frame is above the one before, or this would never end.
    let now = registers.sp();
    if (now <= before && !wrong!(AFrameMayGoDown)) || !stack.has(now) {
        return Err(Lost::Frame(now));
    }
    let Some((module, (function, handler, data))) = its.zip(handler) else {
        return Ok(ControlFlow::Continue(()));
    };
    if !stack.has(established) {
        return Err(Lost::Frame(established));
    }
    steps.spend(1).ok_or(Lost::TooLong)?;
    let answer = program.ask_frame(&Asked {
        at,
        module,
        function,
        established,
        handler,
        data: module.address(data),
        caller: registers,
    });
    match Answer::read(answer).ok_or(Lost::Answer(answer))? {
        Answer::GoesOn => Ok(ControlFlow::Break(())),
        Answer::AsksTheNext => Ok(ControlFlow::Continue(())),
    }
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
