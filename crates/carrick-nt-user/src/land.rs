//! The second pass: a frame has taken an exception, and the program goes on there. "x64 exception handling" and "RtlUnwindEx".
//!
//! Each frame on the way hears that the program leaves it, so that it can clean up. The one that has taken the exception hears it, too.
use crate::{
    CodeVa, Function, Handles, HowFar, Lost, Module, Modules, Program, Register, Registers, Says,
    StackRange, StackVa, Steps, VectorRegister,
    dispatch::{FRAME_ASKS_THE_NEXT, FRAME_SAYS_COLLIDED, Up},
};
use carrick_nt_abi::{
    GuestVa, NtStatus,
    exception::{Context, ExceptionRecord},
};
use carrick_wire::{record, wrong};

/// Where a program goes on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Landing {
    /// The frame that has taken the exception.
    pub frame: StackVa,
    /// The place in its function.
    pub at: CodeVa,
    /// What it finds in `rax`.
    ///
    /// Bare: whatever the program wants there.
    pub value: u64,
}

/// With such a record the program goes where a function of its own says (`calls_first.json`).
fn asks_a_function(record: &ExceptionRecord) -> bool {
    record.code == NtStatus::STATUS_UNWIND_CONSOLIDATE.as_u32()
}
impl Landing {
    /// All frames have heard, and `registers` are those of the one that has taken the exception. Afterwards the program goes on with them.
    ///
    /// If a function of the program's says where it goes on, `at` counts for nothing: until then the program is where it was in that frame. That's what
    /// another exception finds if it comes out of that function, and there the program stays if the record names none.
    ///
    /// **The record counts as it is now.** A frame on the way may have changed it (`odd_unwinds-takes.json`, `odd_unwinds-puts.json`).
    pub fn lands(&self, record: &ExceptionRecord, registers: &mut Registers) {
        if !asks_a_function(record) || wrong!(ItsAlreadyWhereItGoes) {
            registers.pc = self.at
        }
        registers.set(Register::Rax, self.value)
    }
}

/// Why the program leaves its frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// One of them has taken an exception, and the program goes on there.
    Lands(Landing),
    /// Nobody has, and the program ends.
    Ends,
    /// It wants to leave all of them, and has named none where it goes on (`RtlUnwindEx`).
    LeavesAll,
}
/// A frame that the program leaves, as its handler has to hear of it.
#[derive(Clone, Copy, Debug)]
pub struct Left<'a, 'm> {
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
    /// The registers of this frame, and not of its caller. In the first pass it's the other way round, and real Windows does the same.
    pub registers: &'m Registers,
    /// Why it's left.
    pub way: Way,
    /// It's the frame where the program goes on.
    pub lands_here: bool,
    /// An earlier second pass was asking this frame as something went wrong in there. The new pass goes on in its place.
    pub collided: bool,
    /// How far its handler had come then. An exception may come out of one of its parts, and that part isn't run again (`left_twice.exe`).
    pub how_far: HowFar,
}
impl Left<'_, '_> {
    /// Bare: what the handler finds in the record's flags. What the exception had there is gone, and real Windows does the same.
    pub fn flags(&self) -> u32 {
        // `EXCEPTION_UNWINDING`, `EXCEPTION_EXIT_UNWIND`, `EXCEPTION_TARGET_UNWIND` and `EXCEPTION_COLLIDED_UNWIND`.
        let mut flags = 0x2;
        if self.way == Way::LeavesAll && !wrong!(NobodySaysThatAllAreLeft) {
            flags |= 0x4
        }
        if self.lands_here && !wrong!(NobodySaysWhereItLands) {
            flags |= 0x20
        }
        if self.collided && !wrong!(NobodySaysCollided) {
            flags |= 0x40
        }
        flags
    }
}

/// "RtlRestoreContext": with this code, the record's first argument is a function. The program calls it after all frames have heard, and before it goes on. It
/// says where that is.
///
/// Without arguments nobody is called. The page doesn't say so, but `calls_first.json` does.
pub fn called_first(record: &ExceptionRecord) -> Option<CodeVa> {
    let [function, ..] = record.arguments;
    let wants = asks_a_function(record) || wrong!(AnyCodeCallsAFunction);
    let names_it = record.count != 0 || wrong!(ARecordWithoutArgumentsHasOne);
    (wants && names_it).then_some(CodeVa(function))
}

record! {
    /// The frame from which our `ntdll` calls that function. It looks as if the CPU had stopped the program where it lands, so whoever goes up from here
    /// comes there: "UWOP_PUSH_MACHFRAME" has the five last words, as the CPU writes them when an instruction fails. The unwind data of the function that
    /// calls says where each of the others is.
    ///
    /// Bare: registers, as the frame in which the program lands has them, and an address.
    #[derive(Default)]
    pub struct LandingFrame {
        /// Of whoever is called.
        pub home: [u64; 4],
        /// Our own: with what the program goes on afterwards.
        pub told: u64,
        /// Nothing.
        pub nothing: u64,
        /// `rbx`, `rbp`, `rsi`, `rdi`, and `r12` to `r15`.
        pub kept: [u64; 8],
        /// `xmm6` to `xmm15`.
        pub vectors: [[u64; 2]; 10],
        /// Where the program lands.
        pub rip: u64,
        /// Its segment.
        pub cs: u64,
        /// Its flags.
        pub eflags: u64,
        /// Its stack.
        pub rsp: u64,
        /// And the segment of that.
        pub ss: u64,
    }
}
/// "x64 calling convention": what a function gives back as it was, with the vector registers from `xmm6` on.
const KEPT_REGISTERS: [Register; 8] = [
    Register::Rbx,
    Register::Rbp,
    Register::Rsi,
    Register::Rdi,
    Register::R12,
    Register::R13,
    Register::R14,
    Register::R15,
];
impl LandingFrame {
    /// `lands` are the registers of the frame in which the program lands, and `context` has its flags and segments.
    pub fn new(lands: &Registers, context: &Context, GuestVa(told): GuestVa) -> LandingFrame {
        let mut vectors = [[0; 2]; 10];
        let first = if wrong!(ALandingKeepsTheWrongVectors) {
            5
        } else {
            6
        };
        for (to, number) in vectors.iter_mut().zip(first..) {
            if let Some(which) = VectorRegister::new(number) {
                let its = lands.vector(which);
                *to = [its.low, its.high]
            }
        }
        let its = &context.registers;
        LandingFrame {
            told,
            kept: KEPT_REGISTERS.map(|which| lands.get(which)),
            vectors,
            rip: lands.pc.0,
            cs: its.cs.into(),
            eflags: its.eflags.into(),
            rsp: lands.sp().0,
            ss: its.ss.into(),
            ..LandingFrame::default()
        }
    }
}

/// Goes up from `registers` to the frame that has taken the exception. Afterwards they are those of that frame, and [`Landing::lands`] is next.
///
/// Without a landing it goes up to the thread's first function, and there is nowhere to go on. The program hears that as
/// [`Another::NoFrameLeft`](crate::Another::NoFrameLeft) (`handler_ends-leaves-all.json`).
///
/// If it fails, they are good for nothing. Some of the frames may have heard already that the program leaves them, so there is no way back.
pub fn land<'a>(
    registers: &mut Registers,
    way: Way,
    modules: &impl Modules<'a>,
    stack: StackRange,
    program: &mut impl Program,
) -> Result<(), Lost> {
    leaves(registers, way, modules, stack, program)
}
/// Nobody has taken the exception, and the program ends. Before that each frame hears that it's left, up to the thread's first function
/// (`handler_edges-nowhere.json`). `registers` are where the way up of [`dispatch`](crate::dispatch) has begun.
///
/// If it fails, the program ends all the same, and the other frames hear nothing.
pub fn leave_all<'a>(
    mut registers: Registers,
    modules: &impl Modules<'a>,
    stack: StackRange,
    program: &mut impl Program,
) -> Result<(), Lost> {
    if wrong!(NobodyHearsOfTheEnd) {
        return Ok(());
    }
    leaves(&mut registers, Way::Ends, modules, stack, program)
}
fn leaves<'a>(
    registers: &mut Registers,
    way: Way,
    modules: &impl Modules<'a>,
    stack: StackRange,
    program: &mut impl Program,
) -> Result<(), Lost> {
    let to = match &way {
        Way::Lands(to) => Some(to),
        Way::Ends | Way::LeavesAll => None,
    };
    let mut steps = Steps::for_a_search();
    let mut caller = registers.clone();
    let mut collided = false;
    let mut how_far = HowFar::default();
    loop {
        caller.clone_from(registers);
        let up = Up::go(
            &mut caller,
            Handles::Unwinding,
            modules,
            stack,
            program,
            &mut steps,
        )?;
        let missed = to.filter(|to| up.established > to.frame);
        // It isn't there, and all of these frames would be left for nothing.
        if let Some(to) = missed
            && !wrong!(TheLandingIsMissed)
        {
            return Err(Lost::Frame(to.frame));
        }
        let lands = to.filter(|to| up.established == to.frame);
        let lands_here = lands.is_some();
        let asked = up.handler.is_some();
        if let Some((module, (function, handler, data))) = up.handler
            && !(lands_here && wrong!(TheLastFrameHearsNothing))
        {
            let its = Left {
                module: &module,
                function,
                established: up.established,
                handler,
                data: module.address(data),
                registers,
                way,
                lands_here,
                collided,
                how_far,
            };
            if lands_here {
                caller.clone_from(registers)
            }
            match program.ask_left(&its, &mut caller) {
                // An earlier search went through here, and nobody waits for its end any more.
                Says::Answer(FRAME_ASKS_THE_NEXT) | Says::WasAsking(_) => {}
                // It's asked once more (`handler_edges-left-3.json`). Each time is a step, so this ends.
                Says::Answer(FRAME_SAYS_COLLIDED) if !wrong!(NobodyMayMeetInTheSecondPass) => {
                    collided = true;
                    continue;
                }
                Says::Answer(answer) => return Err(Lost::Answer(answer)),
                #[cfg(carrick_planted)]
                Says::WasEnding(there, _) if wrong!(AnEndBeginsItAgain) => {
                    up.jump(there, registers, stack)?;
                    collided = true;
                    continue;
                }
                Says::WasUnwinding(there, its) | Says::WasEnding(there, its) => {
                    up.jump(there, registers, stack)?;
                    if !wrong!(AHandlerBeginsAgain) {
                        how_far = its
                    }
                    collided = true;
                    continue;
                }
            }
        }
        if lands_here {
            if asked && !wrong!(AChangedRegisterIsLost) {
                registers.clone_from(&caller)
            }
            return Ok(());
        }
        collided = false;
        if !wrong!(TheNextHandlerGoesOnThere) {
            how_far = HowFar::default()
        }
        if wrong!(ARegisterIsLostOnTheWay) {
            registers.pc = caller.pc;
            registers.set(Register::Rsp, caller.sp().0)
        } else {
            registers.clone_from(&caller)
        }
        if up.was_the_first(registers) {
            return to.map_or(Ok(()), |to| Err(Lost::Frame(to.frame)));
        }
    }
}
