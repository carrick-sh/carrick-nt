//! One step up from a frame: "x64 exception handling", with its parts "Unwind procedure" and "struct UNWIND_INFO".
//!
//! The data is a program's own, so whatever it says, there is an answer.
use crate::{Register, Registers, Steps, Vector, VectorRegister};
use carrick_nt_abi::{Bytes, FunctionTable, GuestVa, Image, Part, Rva};
use carrick_wire::{Cursor, bytes_of, laid_out, record, wrong};
use core::fmt;

/// An address in a program's code.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct CodeVa(pub u64);
/// An address on a program's stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct StackVa(pub u64);
impl StackVa {
    /// Nobody checks here whether that is still on the stack: whoever reads there does.
    ///
    /// Bare: a count of bytes.
    fn above(self, bytes: u64) -> StackVa {
        StackVa(self.0.wrapping_add(bytes))
    }
    fn below(self, bytes: u64) -> StackVa {
        StackVa(self.0.wrapping_sub(bytes))
    }
}
record! {
    /// "struct RUNTIME_FUNCTION": where a function lies, and where its unwind data does.
    pub struct Function {
        /// Its first byte.
        pub begins: Rva,
        /// The first byte behind it.
        pub ends: Rva,
        unwinds: Rva,
    }
    /// "struct UNWIND_INFO", as far as every one has it.
    ///
    /// Bare: two fields share a byte, and the methods take them apart.
    struct Head {
        version_and_flags: u8,
        prologue: u8,
        codes: u8,
        frame: u8,
    }
    /// "struct UNWIND_CODE". Some have one or two more behind them, and those are only a number.
    ///
    /// Bare: as in `Head`.
    struct Code {
        behind: u8,
        kind_and_info: u8,
    }
}
const _: () = {
    laid_out(size_of::<Function>() == 12);
    laid_out(size_of::<Head>() == 4);
    laid_out(size_of::<Code>() == 2);
};
impl Function {
    fn has(&self, at: Rva) -> bool {
        (self.begins..self.ends).contains(&at)
    }
}

/// Which exception a handler is there for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handles {
    /// The first round: `UNW_FLAG_EHANDLER`.
    Exceptions,
    /// The second one: `UNW_FLAG_UHANDLER`.
    Unwinding,
}
impl Handles {
    fn flag(self) -> u8 {
        match self {
            Handles::Exceptions => 1,
            Handles::Unwinding => 2,
        }
    }
}
const CHAINED: u8 = 4;
/// One entry can go on in another one. Nobody needs more, and a circle has to end.
const LONGEST_CHAIN: usize = 32;

/// What one step up has found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    /// "Establisher frame": the lowest address of the room that the function has for itself.
    pub established: StackVa,
    /// The function, its handler, and where the data for that begins. Only if the program was inside the function, and neither in its prologue nor in
    /// its epilogue.
    pub handler: Option<(Function, CodeVa, Rva)>,
    /// How the program has left the next frame, the one above.
    pub left_by: LeftBy,
}
/// How a program has come from one frame to the one below it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeftBy {
    /// By a call. Nobody has called a thread's first function, and Windows leaves 0 there as its return address.
    ACall,
    /// The CPU has stopped it there. Then it was at that address, even if that is 0.
    AnException,
}
impl Frame {
    /// One step up from code that belongs to nobody. It can only be a function that keeps nothing on the stack, or a call that went wrong.
    pub(crate) fn without_a_module(
        registers: &mut Registers,
        steps: &mut Steps,
        read: &mut impl FnMut(StackVa) -> Option<u64>,
    ) -> Result<Frame, BadUnwind> {
        steps.spend(1).ok_or(BadUnwind::TooLong)?;
        let established = registers.sp();
        Stack { registers, read }.returns()?;
        Ok(Frame {
            established,
            handler: None,
            left_by: LeftBy::ACall,
        })
    }
}

/// Why there is no step up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BadUnwind {
    /// Nobody can read there.
    Stack(StackVa),
    /// The unwind data isn't in the image, or it stops in the middle.
    Data(Rva),
    /// It has another version than 1.
    Version,
    /// No page describes such a code.
    Code,
    /// One entry leads to the next, and there is no end.
    Chain,
    /// It took more steps than whoever asks allows.
    TooLong,
}
impl fmt::Display for BadUnwind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BadUnwind::Stack(StackVa(at)) => write!(f, "nobody can read the stack at {at:#x}"),
            BadUnwind::Data(Rva(at)) => write!(f, "there is no unwind data at {at:#x}"),
            BadUnwind::Version => f.write_str("the unwind data has another version"),
            BadUnwind::Code => f.write_str("there is no such unwind code"),
            BadUnwind::Chain => f.write_str("the unwind data has no end"),
            BadUnwind::TooLong => f.write_str("the way up takes too long"),
        }
    }
}

/// Where an image has the list of its functions: the exception directory in its head.
#[derive(Clone, Copy, Debug)]
pub struct Functions {
    /// Its first byte.
    pub at: Rva,
    /// Bare: a count of bytes, as the head has it.
    pub len: u32,
}
/// All programs and libraries that lie in memory. Whoever goes up through the frames asks for one after the other and keeps no list, because it does
/// so on the stack of the program, below each handler that it calls.
pub trait Modules<'a> {
    /// The one that has this address.
    fn with(&self, at: CodeVa) -> Option<Module<'a>>;
}
impl<'a, const N: usize> Modules<'a> for [Module<'a>; N] {
    fn with(&self, at: CodeVa) -> Option<Module<'a>> {
        self.iter().find(|its| its.place(at).is_some()).copied()
    }
}
/// A program or a library that lies in memory, with its functions. Or some code that a program has written itself ([`FunctionTable`]).
#[derive(Clone, Copy, Debug)]
pub struct Module<'a> {
    base: CodeVa,
    lies: Lies<'a>,
}
#[derive(Clone, Copy, Debug)]
enum Lies<'a> {
    Image {
        /// Where the unwind data is.
        image: Image<'a>,
        /// Where the instructions are. In a file and in memory it's the same one. A copy has them apart, because one may lie across the other.
        code: Image<'a>,
        functions: &'a [u8],
        functions_at: Rva,
    },
    /// The program can change it or take it away at any time. So each byte is read once, and may be missing.
    Written {
        /// Bare: how many bytes its range has.
        len: u32,
        /// The one function that somebody has looked for, and where the list has it.
        function: Function,
        listed_at: CodeVa,
        reads: Reads,
    },
}
/// Reads a byte of the program's memory. `None` if nobody can.
pub type Reads = fn(CodeVa) -> Option<u8>;
fn reads_all<const N: usize>(from: CodeVa, reads: Reads) -> Option<[u8; N]> {
    let mut all = [0; N];
    for (to, at) in all.iter_mut().zip(from.0..) {
        *to = reads(CodeVa(at))?
    }
    Some(all)
}
impl<'a> Module<'a> {
    /// `None` if the list isn't in the image.
    pub fn new(base: CodeVa, image: Image<'a>, functions: Functions) -> Option<Module<'a>> {
        let len = carrick_wire::index(u64::from(functions.len));
        let functions_at = functions.at;
        let functions = image.at(functions.at)?.bytes(len)?;
        let lies = Lies::Image {
            image,
            code: image,
            functions,
            functions_at,
        };
        Some(Module { base, lies })
    }
    /// Whether a program may say so of its code: how many functions there are and may be, and its range. Windows ends the program otherwise, and tells no handler (`own_code-many.json`,
    /// `own_code-empty.json`).
    ///
    /// Bare: two counts of entries.
    pub fn may_be_written((count, most): (u32, u32), (from, to): (GuestVa, GuestVa)) -> bool {
        (from < to && count <= most) || wrong!(ATableMayBeAnything)
    }
    /// The code of this table, if the table has a function with this address.
    pub fn written(table: &FunctionTable, at: CodeVa, reads: Reads) -> Option<Module<'a>> {
        let base = CodeVa(table.from.as_u64());
        let len = table.to.as_u64().checked_sub(base.0)?;
        let has = |far: &u64| *far < len || wrong!(ARangeEndsWithItsFunctions);
        let place = at.0.checked_sub(base.0).filter(has);
        let place = Rva(u32::try_from(place?).ok()?);
        let entry = |number: usize| {
            let before = number.checked_mul(size_of::<Function>())?;
            let its = table.list.as_u64().checked_add(before as u64);
            let its = CodeVa(its?);
            let bytes = reads_all::<{ size_of::<Function>() }>(its, reads)?;
            Some((its, Cursor::new(&bytes).take()?))
        };
        let count = carrick_wire::index(table.count.into());
        let (listed_at, function) = find(place, count, entry)?;
        let lies = Lies::Written {
            len: u32::try_from(len).unwrap_or(u32::MAX),
            function,
            listed_at,
            reads,
        };
        Some(Module { base, lies })
    }
    /// Where it lies.
    pub fn base(&self) -> CodeVa {
        self.base
    }
    /// How far this is from the image's beginning, if it's in there.
    pub fn place(&self, CodeVa(at): CodeVa) -> Option<Rva> {
        let far = Rva(u32::try_from(at.checked_sub(self.base.0)?).ok()?);
        let has = match &self.lies {
            Lies::Image { image, .. } => image.has(far),
            Lies::Written { len, .. } => far < Rva(*len),
        };
        has.then_some(far)
    }
    /// Whether the program has written it itself.
    pub fn is_written(&self) -> bool {
        matches!(self.lies, Lies::Written { .. })
    }
    /// Where this place lies in memory.
    pub fn address(&self, Rva(at): Rva) -> CodeVa {
        CodeVa(self.base.0.wrapping_add(u64::from(at)))
    }
    /// The function that has this address. A function that calls nobody and keeps nothing on the stack may be missing in the list.
    pub fn function(&self, at: Rva) -> Option<Function> {
        self.listed(at).map(|(_, its)| its)
    }
    /// The same, and where the list has it.
    pub fn listed(&self, at: Rva) -> Option<(CodeVa, Function)> {
        match self.lies {
            Lies::Image {
                functions,
                functions_at,
                ..
            } => {
                let count = functions.len().div_euclid(size_of::<Function>());
                find(at, count, |number| {
                    let before = number.checked_mul(size_of::<Function>())?;
                    let its = Cursor::starting(functions, before)?.take()?;
                    let listed_at = functions_at.behind(u32::try_from(before).ok()?)?;
                    Some((self.address(listed_at), its))
                })
            }
            Lies::Written {
                function,
                listed_at,
                ..
            } => function.has(at).then_some((listed_at, function)),
        }
    }
    /// The entry in which a function begins, if this one is only a later part of it.
    fn first_part(&self, mut part: Function) -> Option<Function> {
        for _ in 0..=LONGEST_CHAIN {
            match Entry::read(self, part.unwinds)
                .ok()?
                .goes_on_in(self)
                .ok()?
            {
                Some(before) => part = before,
                None => return Some(part),
            }
        }
        None
    }
    /// Whether a jump from `from` to this place leaves the function. From one of its parts to another it's only a branch, but to its
    /// first byte it's a call that doesn't come back.
    fn leaves(&self, from: Function, to: Rva) -> bool {
        let Some(there) = self.function(to) else {
            return true;
        };
        let (here, there) = (self.first_part(from), self.first_part(there));
        here != there || there.is_some_and(|there| there.begins == to)
    }
    fn at(&self, at: Rva) -> Result<Bytes<'a>, BadUnwind> {
        let its = match &self.lies {
            Lies::Image { image, .. } => image.at(at),
            // Whoever takes a step has a copy.
            Lies::Written { .. } => None,
        };
        its.ok_or(BadUnwind::Data(at))
    }
    /// The instructions from here on.
    fn code_at(&self, at: Rva) -> Option<Bytes<'a>> {
        match &self.lies {
            Lies::Image { image, .. } if wrong!(CodeIsReadFromTheData) && image.has(at) => {
                image.at(at)
            }
            Lies::Image { code, .. } => code.at(at),
            Lies::Written { .. } => None,
        }
    }

    /// Goes one frame up: `registers` are those of the caller afterwards, right behind its call. If it fails, they are good for nothing.
    ///
    /// Damaged data can lead down the stack, or again to the same place. Whoever goes up more than one frame has to look at that.
    ///
    /// `read` reads the program's stack, and says `None` where nobody can.
    pub fn unwind(
        &self,
        registers: &mut Registers,
        handles: Handles,
        steps: &mut Steps,
        read: &mut impl FnMut(StackVa) -> Option<u64>,
    ) -> Result<Frame, BadUnwind> {
        let at = self.place(registers.pc);
        let found = at.and_then(|at| Some((at, self.function(at)?)));
        let Some((at, function)) = found else {
            return Frame::without_a_module(registers, steps, read);
        };
        self.leave(&mut Stack { registers, read }, handles, steps, at, function)
    }
    /// The same for a program that has found the function itself. It says so with `RtlVirtualUnwind`.
    pub fn unwind_in(
        &self,
        function: Function,
        registers: &mut Registers,
        handles: Handles,
        steps: &mut Steps,
        read: &mut impl FnMut(StackVa) -> Option<u64>,
    ) -> Result<Frame, BadUnwind> {
        match self.place(registers.pc) {
            Some(at) => self.leave(&mut Stack { registers, read }, handles, steps, at, function),
            None => Frame::without_a_module(registers, steps, read),
        }
    }
    fn leave<R: FnMut(StackVa) -> Option<u64>>(
        &self,
        stack: &mut Stack<'_, R>,
        handles: Handles,
        steps: &mut Steps,
        at: Rva,
        function: Function,
    ) -> Result<Frame, BadUnwind> {
        match self.lies {
            Lies::Image { .. } => self.leave_image(stack, handles, steps, at, function),
            Lies::Written { reads, .. } => {
                Copied::new(self.base, at, function, reads).leave(stack, handles, steps)
            }
        }
    }
    fn leave_image<R: FnMut(StackVa) -> Option<u64>>(
        &self,
        stack: &mut Stack<'_, R>,
        handles: Handles,
        steps: &mut Steps,
        at: Rva,
        function: Function,
    ) -> Result<Frame, BadUnwind> {
        let entry = Entry::read(self, function.unwinds)?;
        steps.spend(entry.costs()).ok_or(BadUnwind::TooLong)?;
        // How much of the prologue has run: all of it, or as far as the program has come. The page counts the place right behind it as a
        // part of it. All of it has run there, so only the handler makes a difference, and here it's asked.
        let behind = at.0.saturating_sub(function.begins.0);
        let done = u8::try_from(behind)
            .ok()
            .filter(|behind| *behind < entry.head.prologue && !wrong!(TheWholePrologueHasRun));
        if done.is_none()
            && !wrong!(AnEpilogueIsAsTheRest)
            && let Some(epilogue) = Epilogue::read(self, at, function, entry.frame())
        {
            return epilogue.finish(stack);
        }
        let established = entry.established(stack.registers, done)?;
        let (handler, left_by) = self.undo_all(stack, handles, steps, entry, done)?;
        // Only if the program was behind the prologue.
        let handler = handler.filter(|_| done.is_none());
        let handler = handler.map(|(code, data)| (function, self.address(code), data));
        Ok(Frame {
            established,
            handler,
            left_by,
        })
    }
    /// Undoes what has run of this entry's prologue, and all of those before it. The handler stands in the first one.
    fn undo_all<R: FnMut(StackVa) -> Option<u64>>(
        &self,
        stack: &mut Stack<'_, R>,
        handles: Handles,
        steps: &mut Steps,
        mut entry: Entry<'a>,
        mut done: Option<u8>,
    ) -> Result<(Option<(Rva, Rva)>, LeftBy), BadUnwind> {
        let mut left_by = LeftBy::ACall;
        for _ in 0..=LONGEST_CHAIN {
            if entry.undo(stack, done)? {
                left_by = LeftBy::AnException
            }
            let Some(next) = entry.goes_on_in(self)? else {
                match left_by {
                    LeftBy::ACall => stack.returns()?,
                    LeftBy::AnException => {}
                }
                return Ok((entry.handler(self, handles)?, left_by));
            };
            if wrong!(AChainIsCut) {
                stack.returns()?;
                return Ok((None, left_by));
            }
            // All of that one's prologue came before this one's.
            entry = Entry::read(self, next.unwinds)?;
            steps.spend(entry.costs()).ok_or(BadUnwind::TooLong)?;
            done = None;
        }
        Err(BadUnwind::Chain)
    }
}

/// Looks for the function with this address in a list that is in the order of its addresses.
///
/// Bare: a count of entries, and which one somebody wants to have.
fn find(
    at: Rva,
    count: usize,
    entry: impl Fn(usize) -> Option<(CodeVa, Function)>,
) -> Option<(CodeVa, Function)> {
    let (mut from, mut to) = (0, count);
    while from < to {
        let middle = from.midpoint(to);
        let (listed_at, its) = entry(middle)?;
        if its.has(at) {
            return Some((listed_at, its));
        }
        if at < its.begins {
            to = middle
        } else {
            from = middle.checked_add(1)?
        }
    }
    None
}

/// What one step up needs of code that a program has written itself. **It's on the stack only for that one step,** and never below a handler.
///
/// An entry that goes on in another one has no way up here: that one isn't in the copy.
struct Copied {
    base: CodeVa,
    at: Rva,
    function: Function,
    /// What is said of the function, and how much of it there is.
    said: [u8; Copied::LONGEST_SAID],
    said_len: usize,
    /// The next instructions: an epilogue is known by them.
    code: [u8; Copied::LONGEST_EPILOGUE],
    code_len: usize,
}
impl Copied {
    /// The head, 255 codes and one more that fills them up, and the handler's address.
    const LONGEST_SAID: usize = 4 + 256 * 2 + 4;
    /// `lea rsp`, a pop for each register, and a jump: 8, 16 times 2, and 7 bytes.
    const LONGEST_EPILOGUE: usize = 48;
    #[inline(never)]
    fn new(base: CodeVa, at: Rva, function: Function, reads: Reads) -> Copied {
        let mut its = Copied {
            base,
            at,
            function,
            said: [0; Self::LONGEST_SAID],
            said_len: 0,
            code: [0; Self::LONGEST_EPILOGUE],
            code_len: 0,
        };
        its.fill(reads);
        its
    }
    #[inline(never)]
    fn fill(&mut self, reads: Reads) {
        let (at, function) = (self.at, self.function);
        let from = |Rva(at)| self.base.0.saturating_add(at.into());
        let its_data = from(function.unwinds);
        let its_code = from(at);
        self.said_len = copies(its_data, &mut self.said, (0, size_of::<Head>()), reads);
        let to = self.said_to();
        self.said_len = copies(its_data, &mut self.said, (self.said_len, to), reads);
        let left = function.ends.0.saturating_sub(at.0);
        let left = if wrong!(CodeIsCopiedPastItsEnd) {
            u32::MAX
        } else {
            left
        };
        if !wrong!(NobodyCopiesTheCode) {
            let to = carrick_wire::index(left.into());
            self.code_len = copies(its_code, &mut self.code, (0, to), reads)
        }
    }
    /// How far the data goes, as its head says. Nobody reads behind that: a page that ends the program, or that is used up once somebody
    /// touches it, may follow. 0 if there is no head.
    ///
    /// Bare: a count of bytes.
    fn said_to(&self) -> usize {
        if self.said_len < size_of::<Head>() {
            return 0;
        }
        let Some(head) = Cursor::new(&self.said).take::<Head>() else {
            return 0;
        };
        if wrong!(DataIsCopiedPastItsEnd) {
            return Self::LONGEST_SAID;
        }
        let its_codes = usize::from(head.codes).saturating_mul(size_of::<Code>());
        let its_end = size_of::<Head>().saturating_add(its_codes);
        let has_handler = [Handles::Exceptions, Handles::Unwinding]
            .into_iter()
            .any(|handles| head.version_and_flags >> 3 & handles.flag() != 0);
        if has_handler {
            its_end.next_multiple_of(4).saturating_add(size_of::<Rva>())
        } else {
            its_end
        }
    }
    #[inline(never)]
    fn leave<R: FnMut(StackVa) -> Option<u64>>(
        &self,
        stack: &mut Stack<'_, R>,
        handles: Handles,
        steps: &mut Steps,
    ) -> Result<Frame, BadUnwind> {
        let said = [part(self.function.unwinds, &self.said, self.said_len)];
        let code = [part(self.at, &self.code, self.code_len)];
        let module = Module {
            base: self.base,
            lies: Lies::Image {
                image: Image::in_file(&said),
                code: Image::in_file(&code),
                functions: bytes_of(&self.function),
                functions_at: Rva(0),
            },
        };
        module.leave_image(stack, handles, steps, self.at, self.function)
    }
}
/// Bare: a count of bytes. Those behind them were never there.
fn part(at: Rva, bytes: &[u8], len: usize) -> Part<'_> {
    Part {
        at,
        len: u32::try_from(len).unwrap_or(0),
        file: bytes,
    }
}
/// Goes on with a copy that has `count` bytes, up to `end` at most. Says how many there are then: it stops at the first one that nobody can read.
fn copies(from: u64, to: &mut [u8], (mut count, end): (usize, usize), reads: Reads) -> usize {
    for (to, at) in to.iter_mut().zip(from..).take(end).skip(count) {
        let Some(byte) = reads(CodeVa(at)) else {
            break;
        };
        *to = byte;
        count = count.saturating_add(1)
    }
    count
}

/// The program's registers, and the stack that they point to.
struct Stack<'r, R> {
    registers: &'r mut Registers,
    read: &'r mut R,
}
impl<R: FnMut(StackVa) -> Option<u64>> Stack<'_, R> {
    fn read(&mut self, at: StackVa) -> Result<u64, BadUnwind> {
        (self.read)(at).ok_or(BadUnwind::Stack(at))
    }
    /// What the program has pushed last.
    fn pop(&mut self) -> Result<u64, BadUnwind> {
        let at = self.registers.sp();
        let its = self.read(at)?;
        self.registers.set_sp(at.above(8));
        Ok(its)
    }
    fn pop_into(&mut self, which: Register) -> Result<(), BadUnwind> {
        let its = self.pop()?;
        self.registers.set(which, its);
        Ok(())
    }
    fn returns(&mut self) -> Result<(), BadUnwind> {
        self.registers.pc = CodeVa(self.pop()?);
        Ok(())
    }
}

/// The register that says where the frame is, if the stack pointer may be anywhere.
#[derive(Clone, Copy)]
struct FrameRegister {
    which: Register,
    /// Bare: it's so many bytes above the frame.
    above: u64,
}
impl FrameRegister {
    fn frame(self, registers: &Registers) -> StackVa {
        StackVa(registers.get(self.which)).below(self.above)
    }
}

/// Unwind data, with its codes.
struct Entry<'a> {
    at: Rva,
    head: Head,
    codes: Cursor<'a>,
}
impl<'a> Entry<'a> {
    fn read(module: &Module<'a>, at: Rva) -> Result<Entry<'a>, BadUnwind> {
        let bad = BadUnwind::Data(at);
        let mut data = module.at(at)?;
        let head: Head = data.take().ok_or(bad)?;
        if head.version_and_flags & 7 != 1 {
            return Err(BadUnwind::Version);
        }
        let len = u32::from(head.codes) * 2;
        let codes = data.bytes(carrick_wire::index(u64::from(len))).ok_or(bad)?;
        let entry = Entry {
            at,
            head,
            codes: Cursor::new(codes),
        };
        if wrong!(SomethingAlwaysFollows) {
            entry.behind(module)?;
        }
        Ok(entry)
    }
    /// What follows the codes, and where that is. Only an entry whose flags say so has anything there. The data of any other may end
    /// exactly where the image does.
    fn behind(&self, module: &Module<'a>) -> Result<(Rva, Bytes<'a>), BadUnwind> {
        // "For alignment purposes, this array always has an even number of entries".
        let len = (u32::from(self.head.codes) * 2).next_multiple_of(4);
        let at = self.at.behind(4).and_then(|at| at.behind(len));
        let at = at.ok_or(BadUnwind::Data(self.at))?;
        Ok((at, module.at(at)?))
    }
    /// Bare: a count of steps. The codes are gone through a few times, and that is the same for all.
    fn costs(&self) -> u32 {
        u32::from(self.head.codes).saturating_add(1)
    }
    fn flags(&self) -> u8 {
        self.head.version_and_flags >> 3
    }
    fn frame(&self) -> Option<FrameRegister> {
        let which = self.head.frame & 15;
        (which != 0).then(|| FrameRegister {
            which: Register::numbered(which),
            above: u64::from(self.head.frame >> 4) * 16,
        })
    }
    /// The codes that count, from the last instruction of the prologue to the first.
    fn each_done(
        &self,
        done: Option<u8>,
    ) -> impl Iterator<Item = Result<Undo, BadUnwind>> + use<'a> {
        let mut codes = self.codes;
        core::iter::from_fn(move || {
            loop {
                let code: Code = codes.take()?;
                let undo = Undo::read(code, &mut codes);
                if done.is_none_or(|done| code.behind <= done) || undo.is_err() {
                    return Some(undo);
                }
            }
        })
    }
    fn established(&self, registers: &Registers, done: Option<u8>) -> Result<StackVa, BadUnwind> {
        let sp = registers.sp();
        let Some(frame) = self.frame() else {
            return Ok(sp);
        };
        // A later part never sets it: the first part has, before this one began.
        if self.flags() & CHAINED != 0 && !wrong!(ALaterPartHasNoFrame) {
            return Ok(frame.frame(registers));
        }
        // It means something only once the prologue has set it.
        for undo in self.each_done(done) {
            if undo? == Undo::SetsFrame && !wrong!(AFramePointerIsForgotten) {
                return Ok(frame.frame(registers));
            }
        }
        Ok(sp)
    }
    /// Says whether it began with an interrupt. Then nobody has called it.
    fn undo<R: FnMut(StackVa) -> Option<u64>>(
        &self,
        stack: &mut Stack<'_, R>,
        done: Option<u8>,
    ) -> Result<bool, BadUnwind> {
        // What was moved into the function's own room lies this far above here.
        let room = self.established(stack.registers, done)?;
        let mut interrupted = false;
        for undo in self.each_done(done) {
            match undo? {
                Undo::Pushed(which) => stack.pop_into(which)?,
                Undo::Room(bytes) => {
                    let sp = stack.registers.sp();
                    stack.registers.set_sp(sp.above(bytes))
                }
                Undo::SetsFrame => {
                    let frame = self.frame().ok_or(BadUnwind::Code)?;
                    let sp = frame.frame(stack.registers);
                    if !wrong!(AFramePointerIsForgotten) {
                        stack.registers.set_sp(sp)
                    }
                }
                Undo::Saved(which, above) => {
                    let its = stack.read(room.above(above))?;
                    stack.registers.set(which, its)
                }
                Undo::SavedVector(which, above) => {
                    let low = stack.read(room.above(above))?;
                    let high = stack.read(room.above(above).above(8))?;
                    let its = Vector { low, high };
                    stack.registers.set_vector(which, its)
                }
                Undo::Interrupted { has_code } => {
                    let sp = stack.registers.sp();
                    let begins = if has_code { sp.above(8) } else { sp };
                    let pc = stack.read(begins)?;
                    let sp = stack.read(begins.above(24))?;
                    stack.registers.pc = CodeVa(pc);
                    stack.registers.set_sp(StackVa(sp));
                    interrupted = true
                }
            }
        }
        Ok(interrupted)
    }
    fn goes_on_in(&self, module: &Module<'a>) -> Result<Option<Function>, BadUnwind> {
        if self.flags() & CHAINED == 0 {
            return Ok(None);
        }
        let (_, mut behind) = self.behind(module)?;
        let next = behind.take();
        next.map(Some).ok_or(BadUnwind::Data(self.at))
    }
    fn handler(
        &self,
        module: &Module<'a>,
        handles: Handles,
    ) -> Result<Option<(Rva, Rva)>, BadUnwind> {
        if self.flags() & handles.flag() == 0 {
            return Ok(None);
        }
        let bad = BadUnwind::Data(self.at);
        let (at, mut behind) = self.behind(module)?;
        let handler: Rva = behind.take().ok_or(bad)?;
        let data = at.behind(4).ok_or(bad)?;
        Ok(Some((handler, data)))
    }
}

/// What one instruction of a prologue has done, and what has to be undone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Undo {
    Pushed(Register),
    /// Bare: so many bytes.
    Room(u64),
    SetsFrame,
    /// Moved into the function's own room, so many bytes above its beginning.
    Saved(Register, u64),
    SavedVector(VectorRegister, u64),
    /// The CPU has put the program's place there itself, and maybe an error code.
    Interrupted {
        has_code: bool,
    },
}
impl Undo {
    /// "Unwind operation code". `more` is behind the code, and it takes what belongs to it.
    fn read(code: Code, more: &mut Cursor<'_>) -> Result<Undo, BadUnwind> {
        let info = code.kind_and_info >> 4;
        let which = Register::numbered(info);
        let mut short = || more.take::<u16>().map(u64::from).ok_or(BadUnwind::Code);
        let scaled = |by: u64, short: u64| short.saturating_mul(by);
        // Two codes are one number of 32 bits.
        let long = |short: &mut dyn FnMut() -> Result<u64, BadUnwind>| {
            let low = short()?;
            Ok(low | short()? << 16)
        };
        Ok(match (code.kind_and_info & 15, info) {
            // Nobody can push the stack pointer and find the way back.
            (0, 4) => return Err(BadUnwind::Code),
            (0, _) => Undo::Pushed(which),
            (1, 0) => Undo::Room(scaled(8, short()?)),
            (1, 1) => Undo::Room(long(&mut short)?),
            (2, _) => Undo::Room(scaled(8, u64::from(info)).saturating_add(8)),
            (3, _) => Undo::SetsFrame,
            (4, _) => Undo::Saved(which, scaled(8, short()?)),
            (5, _) => Undo::Saved(which, long(&mut short)?),
            (8, _) => Undo::SavedVector(VectorRegister::numbered(info), scaled(16, short()?)),
            (9, _) => Undo::SavedVector(VectorRegister::numbered(info), long(&mut short)?),
            (10, 0 | 1) => Undo::Interrupted {
                has_code: info == 1,
            },
            _ => return Err(BadUnwind::Code),
        })
    }
}

/// The rest of an epilogue. "Unwind procedure" says how one is known: by its instructions, because no data describes it.
struct Epilogue<'a> {
    /// The room that it gives back, if it hasn't yet.
    gives_back: Option<GivesBack>,
    /// Then come so many pops.
    pops: Cursor<'a>,
    /// Whether the function has a frame pointer.
    has_frame: bool,
}
enum GivesBack {
    /// Bare: `add rsp, bytes`.
    Room(u64),
    /// `lea rsp, [frame + above]`.
    ///
    /// Bare: a distance with a sign, as the CPU adds it.
    To(FrameRegister, u64),
}
impl<'a> Epilogue<'a> {
    /// `None` if the program isn't in an epilogue.
    fn read(
        module: &Module<'a>,
        at: Rva,
        function: Function,
        frame: Option<FrameRegister>,
    ) -> Option<Epilogue<'a>> {
        let len = function.ends.0.checked_sub(at.0)?;
        let code = module.code_at(at)?;
        let code = code.at_most(carrick_wire::index(len.into()));
        // A copy may stop before the function does.
        let known_to = at.behind(u32::try_from(code.len()).ok()?)?;
        let mut code = Cursor::new(code);
        let gives_back = GivesBack::read(&code, frame);
        let gives_back = gives_back.map(|(it, behind)| {
            code = behind;
            it
        });
        let pops = code;
        // Nobody pops a register twice, so what goes on longer isn't an epilogue.
        let mut left = Register::ALL.iter();
        while pop(&mut code).is_some() {
            left.next()?;
        }
        ends((code, known_to), module, function)?.then_some(Epilogue {
            gives_back,
            pops,
            has_frame: frame.is_some(),
        })
    }
    fn finish<R: FnMut(StackVa) -> Option<u64>>(
        mut self,
        stack: &mut Stack<'_, R>,
    ) -> Result<Frame, BadUnwind> {
        let established = stack.registers.sp();
        match self.gives_back {
            None => {}
            Some(GivesBack::Room(bytes)) => stack.registers.set_sp(established.above(bytes)),
            Some(GivesBack::To(frame, above)) => {
                let from = StackVa(stack.registers.get(frame.which));
                stack.registers.set_sp(from.above(above))
            }
        }
        while let Some(which) = pop(&mut self.pops) {
            stack.pop_into(which)?
        }
        // Real Windows says so (`unwinding.json`, "frame, before its lea"). Nobody is asked here, so it makes no difference to a program.
        let established = if self.has_frame && !wrong!(AnEpilogueHasOneFrame) {
            stack.registers.sp()
        } else {
            established
        };
        stack.returns()?;
        Ok(Frame {
            established,
            handler: None,
            left_by: LeftBy::ACall,
        })
    }
}
/// A number with a sign, as wide as an address.
fn wide(short: i32) -> u64 {
    i64::from(short).cast_unsigned()
}
/// A distance in an instruction.
enum Distance {
    /// One byte.
    Short,
    /// Four.
    Long,
}
impl Distance {
    /// Bare: a distance in bytes.
    fn read(self, code: &mut Cursor<'_>) -> Option<i32> {
        Some(match self {
            Distance::Short => code.take::<u8>()?.cast_signed().into(),
            Distance::Long => code.take::<u32>()?.cast_signed(),
        })
    }
}
impl GivesBack {
    /// And what is behind it.
    fn read<'a>(
        code: &Cursor<'a>,
        frame: Option<FrameRegister>,
    ) -> Option<(GivesBack, Cursor<'a>)> {
        let mut code = *code;
        let (rex, what, how) = (code.take::<u8>()?, code.take::<u8>()?, code.take::<u8>()?);
        // `add rsp, n`
        let adds = match (rex, what, how) {
            (0x48, 0x83, 0xc4) => Some(Distance::Short),
            (0x48, 0x81, 0xc4) => Some(Distance::Long),
            _ => None,
        };
        if let Some(adds) = adds {
            let bytes = adds.read(&mut code)?;
            return Some((GivesBack::Room(wide(bytes)), code));
        }
        // `lea rsp, [frame + n]`. The lowest bit of the first byte belongs to the register's number.
        let frame = frame?;
        let number = how & 7 | (rex & 1) << 3;
        let is_lea = matches!(
            (rex & !1, what, how & 0b0011_1000),
            (0x48, 0x8d, 0b0010_0000)
        );
        if !is_lea || Register::numbered(number) != frame.which {
            return None;
        }
        // Behind `r12` stands one more byte, because its number means something else there.
        if how & 7 == 4 && code.take::<u8>()? != 0x24 {
            return None;
        }
        let above = match how >> 6 {
            // Without a distance, these two mean an address behind the instruction, and not one in the register.
            0 if how & 7 == 5 => return None,
            0 => 0,
            1 => Distance::Short.read(&mut code)?,
            2 => Distance::Long.read(&mut code)?,
            _ => return None,
        };
        Some((GivesBack::To(frame, wide(above)), code))
    }
}
/// Reads a pop, if there is one.
fn pop(code: &mut Cursor<'_>) -> Option<Register> {
    let mut next = *code;
    let mut first: u8 = next.take()?;
    let mut upper = 0;
    if first & 0xf0 == 0x40 {
        upper = (first & 1) << 3;
        first = next.take()?
    }
    let number = first.checked_sub(0x58).filter(|number| *number < 8)?;
    *code = next;
    Some(Register::numbered(number | upper))
}
/// Whether the function ends here: it returns, or jumps to another one. `code` goes on to `known_to`.
fn ends(
    (mut code, known_to): (Cursor<'_>, Rva),
    module: &Module<'_>,
    function: Function,
) -> Option<bool> {
    Some(match code.take::<u8>()? {
        0xc3 | 0xc2 => true,
        // `rep ret`
        0xf3 => code.take::<u8>()? == 0xc3,
        kind @ (0xeb | 0xe9) => {
            let far = if kind == 0xeb {
                Distance::Short
            } else {
                Distance::Long
            };
            let far = far.read(&mut code)?;
            let left = u32::try_from(code.rest().len()).ok()?;
            let next = known_to.0.checked_sub(left)?;
            module.leaves(function, Rva(next.checked_add_signed(far)?))
        }
        // `ff 25`: a jump to where a word further on in the code says. Of all jumps through a register or a word, real Windows
        // (`unwinding.json`) takes only this one for the end of a function if it has no prefix.
        0xff => code.take::<u8>()? == 0x25 && !wrong!(AJumpThroughAWordIsNoEnd),
        // The others need the prefix for a wide operand, which changes nothing for the CPU. The page has only those through memory.
        0x48..=0x4f => {
            let (what, how) = (code.take::<u8>()?, code.take::<u8>()?);
            // Of the registers, Windows was asked about `rax` and `r9`. For the others this is taken from those two.
            let is_jump = what == 0xff && how & 0b0011_1000 == 0b0010_0000;
            is_jump && matches!(how >> 6, 0 | 3)
        }
        _ => false,
    })
}
