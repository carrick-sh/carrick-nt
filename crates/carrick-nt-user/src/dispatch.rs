//! Who is asked about an exception, and in which order: "Vectored Exception Handling", "x64 exception handling" and
//! "SetUnhandledExceptionFilter".
//!
//! This is the first pass. Whoever takes the exception starts the second one, which is [`land`](crate::land).
//!
//! The handlers are a program's own, and so are its stack and its unwind data. Whatever they say, the search ends.
use crate::{
    BadUnwind, CodeVa, Frame, Function, Handles, Left, LeftBy, Module, Modules, Registers, Rva,
    StackVa,
};
use carrick_nt_abi::{List, Turn};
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
    /// The program was leaving this frame as the new exception came out of its handler, and that had come so far (`left_twice.exe`).
    pub how_far: HowFar,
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
    WasUnwinding(&'p Registers, HowFar),
    /// The same, and the program was leaving all of its frames because nobody had taken an exception.
    WasEnding(&'p Registers, HowFar),
}
/// What a frame's handler has written down for itself, about which of its parts have run (`ScopeIndex`). Nobody else knows what it means.
///
/// Bare: the handler's own number. It's 0 when a frame is asked for the first time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HowFar(pub u32);
/// Another exception, because somebody has answered what can't be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Another {
    /// Somebody said that the program goes on, and it can't: `EXCEPTION_NONCONTINUABLE_EXCEPTION`.
    MayNotGoOn,
    /// The handler of a frame has said something that no page describes: `EXCEPTION_INVALID_DISPOSITION`.
    BadAnswer,
    /// Somebody wants to land in a frame that isn't there: `STATUS_BAD_STACK`.
    NoSuchFrame,
    /// The program has left all of its frames, and then nothing is left where it could go on: `STATUS_BAD_FUNCTION_TABLE`.
    NoFrameLeft,
}

/// The program that has the exception. Whoever calls [`dispatch`] knows how to call a function of it, and has the record and the registers
/// that the handlers are shown.
///
/// A handler that raises an exception itself has the dispatcher's own frames above it, and a new search goes through them. Those from which
/// [`ask_frame`](Program::ask_frame) and [`ask_left`](Program::ask_left) call a handler have to say so, with [`Says::WasAsking`] and
/// [`Says::WasUnwinding`]. The one from which [`ask_filter`](Program::ask_filter) calls the filter says that it was asking the
/// [`WHOLE_STACK`]. For a handler out of a list there is nothing to say, so that frame needs no handler.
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
    /// Calls the handler of a frame that the program leaves. If the program goes on there ([`Left::lands_here`]), the handler may have changed the
    /// frame's registers. They go to `lands_with`, and the program goes on with them (`step_edges-changes.json`).
    fn ask_left(&mut self, its: &Left<'_, '_>, lands_with: &mut Registers) -> Says<'_>;
    /// Calls the filter for what nobody handles. `None` if the program has set none.
    fn ask_filter(&mut self) -> Option<i32>;
    /// From now on the handlers hear of this exception instead, and nobody can go on after it. It's a new one: its place isn't the program's,
    /// and its record doesn't lead to the first (`handler_edges-instead.json`). They are shown `registers` for it, whatever somebody has done to
    /// those of the last one.
    fn instead(&mut self, what: Another, registers: &Registers);
}

/// While the filter is asked, every frame has been. So an exception that comes then is nested for each of them, and nobody asks the filter
/// again (`handler_edges-filter-raises.json`).
pub const WHOLE_STACK: StackVa = StackVa(u64::MAX);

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
pub(crate) const FRAME_SAYS_COLLIDED: i32 = 3;

/// What came out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The program goes on, with the registers as the handlers left them.
    GoesOn,
    /// Everybody was asked. The program ends with the exception's code, or with that of the last one that came [`instead`](Program::instead).
    /// Before that, all frames [are left](crate::leave_all).
    NobodyTookIt,
    /// The program was ending already for want of somebody to take the first exception, and a frame raised another one as it was left. Everybody
    /// was asked about that one too. It ends with that one's code, and no frame hears of it (`handler_ends-raises-when-left.json`).
    NobodyTookItAgain,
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
impl Lost {
    /// If the second pass can't go on, everybody may hear of another exception (`handler_edges-left-0.json` and `-lands-nowhere.json`).
    pub fn another(self) -> Option<Another> {
        match self {
            _ if wrong!(ALostWayIsNoException) => None,
            Lost::Answer(_) => Some(Another::BadAnswer),
            Lost::Frame(_) => Some(Another::NoSuchFrame),
            Lost::Unwind(_) | Lost::Nested | Lost::TooLong | Lost::TooMany => None,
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
    GoesOn,
    Nobody,
    /// And the program was ending already.
    NobodyAgain,
    Instead(Another),
}

/// Asks everybody about an exception, one after the other.
///
/// If a frame or the filter says that the program goes on after an exception that is final, that's another exception, and everybody is asked
/// about that. A program can answer so each time. On real Windows each of them takes more of the stack, and in the end none is left. Here they
/// take none, so they are counted. All of these searches also share their steps.
///
/// Afterwards `from` is where the last way up through the frames has begun. Whoever is asked can change the registers that they are shown, and
/// a filter that looks through the stack with them leaves them at its end. All frames are there all the same.
pub fn dispatch<'a>(
    exception: Exception,
    from: &mut Registers,
    modules: &impl Modules<'a>,
    stack: StackRange,
    program: &mut impl Program,
) -> Verdict {
    let came = match ask_the_list(exception, program) {
        Ok(came) => came,
        Err(rest) => rest.goes_up(from, modules, stack, program),
    };
    came.heard_by(program)
}
/// What is left of a search after the first list.
#[derive(Debug)]
pub struct Rest {
    steps: Steps,
    may_go_on: bool,
}
/// What came of a search. The continue handlers haven't heard of it yet.
#[derive(Debug)]
#[must_use]
pub struct Came {
    verdict: Verdict,
    steps: Steps,
}
/// The first part of [`dispatch`]: the first list. If nobody there takes the exception, [`Rest::goes_up`] is next. If one says that the program goes
/// on, that holds even if the exception is final.
///
/// These handlers run on the stack of whoever has the exception, and that may be short. Whoever looks for frames needs much more of it, so that is
/// a function of its own. It has to be back before the last part, [`Came::heard_by`], for the same reason.
pub fn ask_the_list(exception: Exception, program: &mut impl Program) -> Result<Came, Rest> {
    let mut steps = Steps::for_a_search();
    let may_go_on = exception.may_go_on;
    let verdict = match asks_a_list(List::First, program, &mut steps) {
        Ok(true) if !may_go_on && wrong!(TheListMayNotGoOn) => {
            let there = program.registers();
            program.instead(Another::MayNotGoOn, &there);
            None
        }
        Ok(true) => Some(Verdict::GoesOn),
        Ok(false) => None,
        Err(why) => Some(Verdict::Lost(why)),
    };
    if verdict.is_none() && wrong!(TheFramesHaveTheirOwnSteps) {
        steps = Steps::for_a_search()
    }
    match verdict {
        Some(verdict) => Ok(Came { verdict, steps }),
        None => Err(Rest { steps, may_go_on }),
    }
}
impl Came {
    /// What it is, before anybody has heard.
    pub fn verdict(&self) -> Verdict {
        self.verdict
    }
    /// The last part of [`dispatch`]. The continue handlers hear that the program goes on, and on real Windows also that a search can't go on
    /// (`handler_rules-outside.json`). If one says "go on", the others aren't asked, and that changes nothing for the program.
    pub fn heard_by(self, program: &mut impl Program) -> Verdict {
        let Came { verdict, mut steps } = self;
        let hear = match verdict {
            Verdict::GoesOn => !wrong!(ContinueHandlersAreForgotten),
            // The program has no room for a handler then.
            Verdict::NobodyTookIt | Verdict::NobodyTookItAgain | Verdict::Lost(Lost::TooMany) => {
                false
            }
            Verdict::Lost(_) => !wrong!(NobodyHearsOfALostWay),
        };
        if !hear {
            return verdict;
        }
        match (verdict, asks_a_list(List::Continue, program, &mut steps)) {
            (Verdict::GoesOn, Err(why)) => Verdict::Lost(why),
            _ => verdict,
        }
    }
}
impl Rest {
    /// The frames, and the filter. If somebody makes another exception of it, everybody is asked about that, from the first list on.
    pub fn goes_up<'a>(
        self,
        from: &mut Registers,
        modules: &impl Modules<'a>,
        stack: StackRange,
        program: &mut impl Program,
    ) -> Came {
        let Rest {
            mut steps,
            mut may_go_on,
        } = self;
        let mut said = Ok(false);
        let mut room = MOST_INSTEAD;
        let verdict = loop {
            let found = match said {
                Ok(true) => break Verdict::GoesOn,
                Ok(false) => search(from, modules, stack, program, &mut steps),
                Err(why) => Err(why),
            };
            let another = match found {
                Err(why) => break Verdict::Lost(why),
                Ok(Found::Nobody) => break Verdict::NobodyTookIt,
                Ok(Found::NobodyAgain) => break Verdict::NobodyTookItAgain,
                Ok(Found::GoesOn) if may_go_on || wrong!(EveryExceptionIsOver) => {
                    break Verdict::GoesOn;
                }
                Ok(Found::GoesOn) => Another::MayNotGoOn,
                Ok(Found::Instead(another)) => another,
            };
            // It costs something of its own, because maybe nobody else was asked.
            if steps.spend(1).is_none() {
                break Verdict::Lost(Lost::TooLong);
            }
            let Some(less) = room.checked_sub(1) else {
                break Verdict::Lost(Lost::TooMany);
            };
            room = less;
            // Whoever was asked may have gone up the stack with the registers of the last one. The frames below are there all the same.
            if wrong!(AnotherBeginsWhereTheFilterWas) {
                *from = program.registers()
            }
            program.instead(another, from);
            may_go_on = false;
            if wrong!(EachExceptionHasItsOwnSteps) {
                steps = Steps::for_a_search()
            }
            said = asks_a_list(List::First, program, &mut steps)
        };
        Came { verdict, steps }
    }
}
/// So many exceptions may come instead of the first one. Each `CONTEXT` alone has more than 1 KiB, so a stack of 1 MiB doesn't have room for
/// a thousand. Where exactly it ends on Windows depends on the frames of its dispatcher, which are its own business.
const MOST_INSTEAD: u32 = 256;
fn search<'a>(
    from: &mut Registers,
    modules: &impl Modules<'a>,
    stack: StackRange,
    program: &mut impl Program,
    steps: &mut Steps,
) -> Result<Found, Lost> {
    // The way up begins where those handlers have left the program.
    if !wrong!(TheWayUpBeginsAtTheFault) {
        *from = program.registers()
    }
    let mut registers = from.clone();
    let found = way_up(&mut registers, modules, stack, program, steps);
    if wrong!(TheEndBeginsWhereTheFilterWas) {
        *from = program.registers()
    }
    found
}
/// Asks the frames from there on, and then the filter.
fn way_up<'a>(
    registers: &mut Registers,
    modules: &impl Modules<'a>,
    stack: StackRange,
    program: &mut impl Program,
    steps: &mut Steps,
) -> Result<Found, Lost> {
    let mut caller = registers.clone();
    // An earlier search was asking the frame there as this exception came.
    let mut was_asking = None;
    let mut asked_again = false;
    let mut was_ending = false;
    let mut how_far = HowFar::default();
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
        let goes_past = wrong!(ItGoesPastAFrame) && up.handler.is_none();
        if let Some(says) = up.asks(registers.pc, &caller, (was_asking, how_far), program) {
            match says {
                Says::Answer(FRAME_GOES_ON) => return Ok(Found::GoesOn),
                Says::Answer(FRAME_ASKS_THE_NEXT) => {}
                Says::Answer(FRAME_SAYS_NESTED) if !wrong!(NobodyMaySayNested) => {
                    was_asking = Some(WHOLE_STACK)
                }
                Says::Answer(FRAME_SAYS_COLLIDED) if !wrong!(NobodyMaySayCollided) => {
                    asked_again = true;
                    if wrong!(ASecondLookBeginsItAgain) {
                        how_far = HowFar::default()
                    }
                    continue;
                }
                Says::Answer(_) => return Ok(Found::Instead(Another::BadAnswer)),
                Says::WasAsking(there) => was_asking = was_asking.max(Some(there)),
                Says::WasUnwinding(there, its) => {
                    up.jump(there, registers, stack)?;
                    how_far = its;
                    continue;
                }
                Says::WasEnding(there, its) => {
                    was_ending = !wrong!(TheEndIsToldTwice);
                    up.jump(there, registers, stack)?;
                    how_far = its;
                    continue;
                }
            }
        }
        registers.clone_from(&caller);
        // Also after a frame that wasn't asked, because its handler is only for the second pass.
        if !wrong!(TheSearchGoesOnInTheMiddle) && !goes_past {
            how_far = HowFar::default()
        }
        let mut is_over = up.was_the_first(registers);
        if asked_again && !is_over {
            is_over = leaves_out(registers, modules, stack, program, steps)?
        }
        asked_again = false;
        if is_over {
            if was_asking.is_some_and(|there| registers.sp() <= there) {
                return Err(Lost::Nested);
            }
            return Ok(if program.ask_filter() == Some(GOES_ON) {
                Found::GoesOn
            } else if was_ending {
                Found::NobodyAgain
            } else {
                Found::Nobody
            });
        }
    }
}
/// One frame up, and nobody asks that frame. Says whether it was the thread's first one. A function of its own, so that this step isn't on the stack below a program's handlers.
fn leaves_out<'a>(
    registers: &mut Registers,
    modules: &impl Modules<'a>,
    stack: StackRange,
    program: &mut impl Program,
    steps: &mut Steps,
) -> Result<bool, Lost> {
    let kind = Handles::Exceptions;
    let up = Up::go(registers, kind, modules, stack, program, steps)?;
    Ok(up.was_the_first(registers))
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
pub(crate) struct Up<'a> {
    pub(crate) established: StackVa,
    /// The frame's handler, if it has one that wants to hear of this pass.
    pub(crate) handler: Option<(Module<'a>, (Function, CodeVa, Rva))>,
    before: StackVa,
    left_by: LeftBy,
}
impl<'a> Up<'a> {
    /// Whether that was the thread's first function. A program can also call the address 0, and then the CPU stops it there: that's a frame like any
    /// other (`odd_unwinds-nowhere.json`). `caller` is what [`go`](Up::go) has left.
    pub(crate) fn was_the_first(&self, caller: &Registers) -> bool {
        let by_a_call = self.left_by == LeftBy::ACall || wrong!(ACallOfNothingIsTheEnd);
        caller.pc == CodeVa(0) && by_a_call
    }
    /// `registers` are those of the caller afterwards.
    pub(crate) fn go(
        registers: &mut Registers,
        handles: Handles,
        modules: &impl Modules<'a>,
        stack: StackRange,
        program: &mut impl Program,
        steps: &mut Steps,
    ) -> Result<Up<'a>, Lost> {
        let (at, before) = (registers.pc, registers.sp());
        let mut read = |at| stack.has_word(at).then(|| program.read(at))?;
        let its = modules.with(at);
        let Frame {
            established,
            handler,
            left_by,
        } = match &its {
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
            left_by,
        })
    }
    /// Asks the frame's handler, if it has one.
    ///
    /// **A function of its own keeps what is asked off the stack while the search goes on:** a program's handler runs on top of that.
    fn asks<'p, P: Program>(
        &self,
        at: CodeVa,
        caller: &Registers,
        (was_asking, how_far): (Option<StackVa>, HowFar),
        program: &'p mut P,
    ) -> Option<Says<'p>> {
        let (module, (function, handler, data)) = self.handler.as_ref()?;
        Some(program.ask_frame(&Asked {
            at,
            module,
            function: *function,
            established: self.established,
            handler: *handler,
            data: module.address(*data),
            caller,
            nested: was_asking.is_some_and(|there| self.established <= there),
            how_far: if wrong!(TheSearchBeginsAHandlerAgain) {
                HowFar::default()
            } else {
                how_far
            },
        }))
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
