//! Asks a program's handlers about an exception, and goes where one of them has said.
//!
//! Who is asked, and in which order, `carrick_nt_user` knows, and that is tested on Linux. Here is what it can't do there: call the
//! program's functions, take its registers, and go on with others.
//!
//! **Our own frames lie on the program's stack**, between the frame that failed and the handler that hears of it. A handler can fail too, so
//! the next search comes through here. Each of our functions has unwind data for that, and the two that call a frame's handler have a
//! handler of their own, which says how far the earlier search had come.
//!
//! **The lists of handlers are in our kernel**, which hands out one after the other. So nothing here has a lock, whatever other threads do.
use crate::{
    asks, carrick_ends_now, libraries,
    threads::{block, images, our_parameters},
    NtWriteFile,
};
use carrick_nt_abi::{
    exception::{Context, Dispatcher, ExceptionRecord, Pointers, Told, UpperHalves},
    Fails, FunctionTable, GuestVa, IoStatusBlock, LastWord, LastWords, LoadedImage, NtHandle,
    NtServiceId, NtStatus, OurParameters,
};
use carrick_nt_user::{
    ask_the_list, be_exact, called_first, land, leave_all, only_what_counts, touches, traces,
    Another, Asked, Before, Came, CodeVa, End, Exception, Functions, Handles, HowFar, Image,
    Landing, LandingFrame, Left, List, Lost, Module, Modules, Program, Registers, Rest, Says,
    StackRange, StackVa, Steps, Turn, Verdict, Wanted, Way, WHOLE_STACK,
};
use core::{
    arch::{asm, global_asm, naked_asm},
    mem::{offset_of, size_of},
    slice,
};

fn list(is_first: u32) -> List {
    if is_first != 0 {
        List::First
    } else {
        List::Continue
    }
}

/// `AddVectoredExceptionHandler` and `AddVectoredContinueHandler`: what the program gets for its handler, or 0 if there is no room.
#[no_mangle]
extern "system" fn carrick_add_handler(is_first: u32, at_the_front: u32, handler: u64) -> u64 {
    let end = if at_the_front != 0 {
        End::Front
    } else {
        End::Back
    };
    let what = [
        list(is_first).as_u32().into(),
        end.as_u32().into(),
        handler,
        0,
    ];
    match asks(NtServiceId::AddsHandler, what) {
        (NtStatus::STATUS_SUCCESS, [turn, _]) => turn,
        _ => 0,
    }
}
/// `RemoveVectoredExceptionHandler` and `RemoveVectoredContinueHandler`: 0 if it isn't there.
#[no_mangle]
extern "system" fn carrick_remove_handler(is_first: u32, handle: u64) -> u32 {
    let what = [list(is_first).as_u32().into(), handle, 0, 0];
    let (status, _) = asks(NtServiceId::RemovesHandler, what);
    status.is_success().into()
}
/// `SetUnhandledExceptionFilter`: the one that was there before.
#[no_mangle]
extern "system" fn carrick_set_filter(filter: u64) -> u64 {
    let (_, [before, _]) = asks(NtServiceId::SetsFilter, [filter, 0, 0, 0]);
    before
}

/// Where the program's images are, and the stack of this thread.
struct Known {
    ours: &'static OurParameters,
    stack: StackRange,
}
impl Known {
    fn read() -> Known {
        // SAFETY: nobody changes them.
        let (block, ours) = unsafe { (&*block(), &*our_parameters()) };
        Known {
            ours,
            stack: StackRange {
                from: StackVa(block.stack_limit.as_u64()),
                to: StackVa(block.stack_base.as_u64()),
            },
        }
    }
    fn image(&self, CodeVa(at): CodeVa) -> Option<&'static LoadedImage> {
        let has = |its: &&LoadedImage| {
            let into = at.checked_sub(its.base.as_u64());
            into.is_some_and(|into| into < its.len.into())
        };
        images(self.ours).iter().find(has)
    }
}
/// A file without the list has no frames with handlers, so it's as if nobody had the address.
impl Modules<'static> for Known {
    fn with(&self, at: CodeVa) -> Option<Module<'static>> {
        match self.image(at) {
            Some(its) => module(*its),
            None => written(at, libraries::functions_at(at.0)),
        }
    }
}
/// Code that the program has written itself, or a library that came late (`late`): that one can go at any moment, so it's read in the same careful way. For the other, the kernel knows whether there is a table for it, and the list lies in the program's memory.
#[inline(never)]
fn written(at: CodeVa, late: Option<FunctionTable>) -> Option<Module<'static>> {
    let byte = |CodeVa(at): CodeVa| byte_if_there(at);
    if let Some(its) = late {
        return Module::written(&its, at, byte);
    }
    let mut its = FunctionTable::new(GuestVa::NULL, 0, (GuestVa::NULL, GuestVa::NULL));
    let what = [at.0, &raw mut its as u64, 0, 0];
    let (status, _) = asks(NtServiceId::FindsTable, what);
    let found = status == NtStatus::STATUS_SUCCESS;
    found.then(|| Module::written(&its, at, byte))?
}

/// Tells of code that the program has written itself, and where the list of its functions is.
///
/// If there are more functions than there may be, or the range is empty, the program ends at once. Windows does so too.
///
/// Who calls it: V8, for each range of its own code (`AddGrowableFunctionTable` in `deps/v8/src/diagnostics/unwinding-info-win64.cc` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: RtlAddGrowableFunctionTable function
///
/// # Safety
/// There has to be a place for the handle.
#[no_mangle]
pub unsafe extern "system" fn RtlAddGrowableFunctionTable(
    to: *mut u64,
    list: GuestVa,
    count: u32,
    most: u32,
    from: GuestVa,
    behind: GuestVa,
) -> NtStatus {
    if !Module::may_be_written((count, most), (from, behind)) {
        breaks(NtStatus::STATUS_STACK_BUFFER_OVERRUN.as_u32())
    }
    let table = FunctionTable::new(list, count, (from, behind));
    let what = [&raw const table as u64, 0, 0, 0];
    let (status, [handle, _]) = asks(NtServiceId::AddsTable, what);
    if status == NtStatus::STATUS_SUCCESS {
        // SAFETY: the program says that there is room for it.
        unsafe { to.write(handle) }
    }
    status
}
/// The code goes. A handle that isn't one changes nothing.
///
/// Who calls it: V8 (`DeleteGrowableFunctionTable` in the same file).
///
/// Citations:
/// - Microsoft Learn: RtlDeleteGrowableFunctionTable function
#[no_mangle]
pub extern "system" fn RtlDeleteGrowableFunctionTable(table: u64) {
    let (_, _) = asks(NtServiceId::RemovesTable, [table, 0, 0, 0]);
}
fn module(its: LoadedImage) -> Option<Module<'static>> {
    let base = its.base.as_u64();
    // SAFETY: `layout.rs` has mapped all of it, and says so only of images that stay. The program may write to some of its pages, but the
    // unwind data that is read here lies in pages that nobody writes to. No other thread can change that either: no call takes an image's pages
    // away yet, or lets somebody write there. Whoever builds one has to read this in another way first.
    #[expect(
        clippy::disallowed_methods,
        reason = "an image is an address and a length"
    )]
    let image = unsafe { slice::from_raw_parts(base as *const u8, its.len as usize) };
    let functions = Functions {
        at: its.functions,
        len: its.functions_len,
    };
    Module::new(CodeVa(base), Image::in_memory(image), functions)
}

/// Reads a word of the program's memory.
///
/// # Safety
/// If nobody can read there, that is an exception of the program's, and it's this function that has it. So it's for places that the program has
/// told us, and [`word_if_there`] is for all others.
unsafe fn word(StackVa(at): StackVa) -> u64 {
    // SAFETY: the caller says so.
    #[expect(
        clippy::disallowed_methods,
        reason = "a program's stack pointer may be odd"
    )]
    unsafe {
        (at as *const u64).read_unaligned()
    }
}

/// Reads a word, and a second thread may have taken the page away meanwhile. `None` if nobody can read there.
fn word_if_there(StackVa(at): StackVa) -> Option<u64> {
    let mut to = 0;
    // SAFETY: `to` is ours. If `at` can't be read, `failed` sees to it that this says so.
    let done = unsafe { reads_word(at, &mut to) };
    (done == 0).then_some(to)
}
/// The same for a byte.
fn byte_if_there(at: u64) -> Option<u8> {
    let mut to = 0;
    // SAFETY: as above.
    let done = unsafe { reads_byte(at, &mut to) };
    (done == 0).then_some(to)
}
// The first instruction of these two may fail, and no other one of our `ntdll`'s may without the program hearing of it. They return 0.
#[unsafe(naked)]
unsafe extern "system" fn reads_word(_at: u64, _to: *mut u64) -> u32 {
    naked_asm!("mov rcx, [rcx]", "mov [rdx], rcx", "xor eax, eax", "ret")
}
#[unsafe(naked)]
unsafe extern "system" fn reads_byte(_at: u64, _to: *mut u8) -> u32 {
    naked_asm!("mov cl, [rcx]", "mov [rdx], cl", "xor eax, eax", "ret")
}
/// Where these two go on if it has failed. Neither has changed the stack.
#[unsafe(naked)]
unsafe extern "system" fn nobody_can_read() {
    naked_asm!("mov eax, 1", "ret")
}
/// Whether one of the two has found that nobody can read there. Then this is no exception of the program's, and it goes on where
/// [`nobody_can_read`] says. If a program goes through itself in steps, the CPU stops at the same place, and that's the program's own.
fn was_only_a_look(told: &mut Told) -> bool {
    let looks = [
        reads_word as *const () as u64,
        reads_byte as *const () as u64,
    ];
    let couldnt_read = [
        NtStatus::STATUS_ACCESS_VIOLATION,
        NtStatus::STATUS_IN_PAGE_ERROR,
    ]
    .contains(&NtStatus::from_raw(told.record.code));
    let rip = &mut told.context.registers.rip;
    let was = couldnt_read && looks.contains(rip);
    if was {
        *rip = nobody_can_read as *const () as u64
    }
    was
}

/// An exception that the program hears of.
struct Hearing {
    record: *mut ExceptionRecord,
    /// The program goes on with these registers, if it does. Its handlers may change them.
    context: *mut Context,
    /// A handler's answer has made another exception, and this is its record.
    another: ExceptionRecord,
    /// Where the program goes on, in the second pass.
    target: u64,
}
impl Hearing {
    /// Bare: the code that the program ends with.
    fn code(&self) -> u32 {
        // SAFETY: the record is ours, or the program has given it.
        unsafe { (*self.record).code }
    }
    fn pointers(&self) -> Pointers {
        Pointers {
            record: self.record as u64,
            context: self.context as u64,
        }
    }
    /// All that both passes tell a frame's handler in the same way. What the frame has in its registers goes to `of_the_frame`.
    fn tells(
        &self,
        of_the_frame: &mut Context,
        module: &Module<'_>,
        registers: &Registers,
        (pc, established, handler, data): (CodeVa, StackVa, CodeVa, CodeVa),
    ) -> Dispatcher {
        registers.put_into(of_the_frame);
        let entry = module.place(pc).and_then(|at| module.listed(at));
        Dispatcher {
            pc: pc.0,
            image: module.base().0,
            function: entry.map_or(0, |(at, _)| at.0),
            established: established.0,
            target: self.target,
            context: &raw const *of_the_frame as u64,
            handler: handler.0,
            data: data.0,
            history: 0,
            scope: 0,
            unused: 0,
        }
    }
    /// If this handler is one of ours, an earlier search was asking somebody from the frame.
    fn is_ours<'p>(handler: CodeVa, StackVa(established): StackVa) -> Option<Says<'p>> {
        // `searches` and `leaves` both keep a word there. A program that uses our handlers for a frame of its own only fools itself.
        let kept = || word_if_there(StackVa(established.wrapping_add(KEPT)));
        if handler == CodeVa(was_searching as *const () as u64) {
            Some(Says::WasAsking(StackVa(kept()?)))
        } else if handler == CodeVa(was_leaving as *const () as u64) {
            // SAFETY: `leaves` has kept the address of what `ask_left` had in its frame, and that is still on the stack, with the registers.
            let its = unsafe { &*(kept()? as *const Leaving<'p>) };
            // SAFETY: it lies in the same frame. The handler that was asked may have written there.
            let how_far = HowFar(unsafe { (*its.told).scope });
            Some(match its.way {
                Way::Ends => Says::WasEnding(its.registers, how_far),
                Way::Lands(_) | Way::LeavesAll => Says::WasUnwinding(its.registers, how_far),
            })
        } else {
            None
        }
    }
}
impl Program for Hearing {
    fn registers(&self) -> Registers {
        // SAFETY: they stay there for as long as handlers hear of them.
        Registers::of(unsafe { &*self.context })
    }
    fn read(&mut self, at: StackVa) -> Option<u64> {
        word_if_there(at)
    }
    fn next(&mut self, list: List, after: Option<Turn>) -> Option<(Turn, CodeVa)> {
        let after = after.map_or(0, Turn::handle);
        let what = [list.as_u32().into(), after, 0, 0];
        let (status, [turn, handler]) = asks(NtServiceId::NextHandler, what);
        let there = status == NtStatus::STATUS_SUCCESS;
        there.then(|| (Turn::of(turn), CodeVa(handler)))
    }
    fn ask(&mut self, handler: CodeVa) -> i32 {
        // SAFETY: the program has put this function in the list for that.
        unsafe { call(handler, &self.pointers()) }
    }
    fn ask_frame(&mut self, its: &Asked<'_, '_>) -> Says<'_> {
        if let Some(says) = Self::is_ours(its.handler, its.established) {
            return says;
        }
        let about = (its.at, its.established, its.handler, its.data);
        // SAFETY: they stay there for as long as handlers hear of them. The parts that no frame has are as the program has them.
        let mut of_the_frame = unsafe { *self.context };
        let mut dispatcher = self.tells(&mut of_the_frame, its.module, its.caller, about);
        dispatcher.scope = its.how_far.0;
        // SAFETY: the unwind data of the program says that this is the frame's handler.
        Says::Answer(unsafe {
            let own = (*self.record).flags;
            (*self.record).flags = own | its.flags();
            let answer = searches(
                self.record,
                its.established.0,
                self.context,
                &mut dispatcher,
                its.handler.0,
            );
            (*self.record).flags = own;
            answer
        })
    }
    /// Together with whoever calls it, it takes less of the stack than on its own.
    #[inline(always)]
    fn ask_left(&mut self, its: &Left<'_, '_>, lands_with: &mut Registers) -> Says<'_> {
        if let Some(says) = Self::is_ours(its.handler, its.established) {
            return says;
        }
        let about = (its.registers.pc, its.established, its.handler, its.data);
        // SAFETY: as above.
        let mut of_the_frame = unsafe { *self.context };
        let mut dispatcher = self.tells(&mut of_the_frame, its.module, its.registers, about);
        dispatcher.scope = its.how_far.0;
        let told = &raw mut dispatcher;
        let keeps = Leaving {
            registers: its.registers,
            way: its.way,
            told,
        };
        // SAFETY: as above.
        let answer = unsafe {
            (*self.record).flags = its.flags();
            leaves(
                self.record,
                its.established.0,
                &mut of_the_frame,
                told,
                its.handler.0,
                &keeps,
            )
        };
        if its.lands_here {
            takes(lands_with, &of_the_frame)
        }
        Says::Answer(answer)
    }
    fn ask_filter(&mut self) -> Option<i32> {
        let (_, [filter, _]) = asks(NtServiceId::TellsFilter, [0; 4]);
        // SAFETY: the program has set this function for that.
        (filter != 0).then(|| unsafe { asks_the_filter(&self.pointers(), WHOLE_STACK.0, filter) })
    }
    fn instead(&mut self, what: Another, registers: &Registers) {
        // SAFETY: they stay there for as long as handlers hear of them.
        registers.put_into(unsafe { &mut *self.context });
        // It came from here, and not from the program.
        self.another = its_record(what, hears as *const () as u64);
        self.record = &mut self.another
    }
}
/// A function of its own, so that what it puts on the stack isn't there yet while a handler runs.
#[inline(never)]
fn takes(to: &mut Registers, from: &Context) {
    *to = Registers::of(from)
}
fn its_record(what: Another, address: u64) -> ExceptionRecord {
    let code = match what {
        Another::MayNotGoOn => NtStatus::STATUS_NONCONTINUABLE_EXCEPTION,
        Another::BadAnswer => NtStatus::STATUS_INVALID_DISPOSITION,
        Another::NoSuchFrame => NtStatus::STATUS_BAD_STACK,
        Another::NoFrameLeft => NtStatus::STATUS_BAD_FUNCTION_TABLE,
    };
    new_record(code, RAISED | FINAL, address)
}
/// `EXCEPTION_NONCONTINUABLE`, and the flag of every exception that software has raised. Its name isn't on Microsoft's pages, but real
/// Windows shows it (`exceptions.json`).
const FINAL: u32 = 1;
const RAISED: u32 = 0x80;
fn new_record(code: NtStatus, flags: u32, address: u64) -> ExceptionRecord {
    ExceptionRecord {
        code: code.as_u32(),
        flags,
        before: 0,
        address,
        count: 0,
        unused: 0,
        arguments: [0; 15],
    }
}

/// Calls a handler out of a list.
///
/// # Safety
/// It has to be one.
unsafe fn call(CodeVa(handler): CodeVa, with: &Pointers) -> i32 {
    // SAFETY: the caller says so.
    unsafe {
        #[expect(
            clippy::disallowed_methods,
            reason = "a program says where its function is as a number"
        )]
        let handler: unsafe extern "system" fn(*const Pointers) -> i32 =
            core::mem::transmute(handler);
        handler(with)
    }
}

/// Where the next two keep what they are doing, from their frame's lowest address up. The first 32 bytes belong to whom they call.
const KEPT: u64 = 0x20;
/// Calls the handler of a frame in the first pass, and keeps which frame that is.
#[unsafe(naked)]
unsafe extern "system" fn searches(
    _record: *mut ExceptionRecord,
    _frame: u64,
    _context: *mut Context,
    _dispatcher: *mut Dispatcher,
    _handler: u64,
) -> i32 {
    naked_asm!(
        ".seh_proc {this}",
        "sub rsp, 0x28",
        ".seh_stackalloc 0x28",
        ".seh_endprologue",
        "mov [rsp + 0x20], rdx",
        "call qword ptr [rsp + 0x50]",
        "nop",
        "add rsp, 0x28",
        "ret",
        ".seh_handler {handler}, @except, @unwind",
        ".seh_endproc",
        this = sym searches,
        handler = sym was_searching,
    );
}
/// Calls the filter, and keeps the second argument as `searches` does.
#[unsafe(naked)]
unsafe extern "system" fn asks_the_filter(
    _with: *const Pointers,
    _asked: u64,
    _filter: u64,
) -> i32 {
    naked_asm!(
        ".seh_proc {this}",
        "sub rsp, 0x28",
        ".seh_stackalloc 0x28",
        ".seh_endprologue",
        "mov [rsp + 0x20], rdx",
        "call r8",
        "nop",
        "add rsp, 0x28",
        "ret",
        ".seh_handler {handler}, @except, @unwind",
        ".seh_endproc",
        this = sym asks_the_filter,
        handler = sym was_searching,
    );
}
/// The frame that is being left, for a search that comes through here meanwhile.
struct Leaving<'a> {
    registers: &'a Registers,
    way: Way,
    /// What the frame's handler was told, with its own word in it.
    told: *const Dispatcher,
}
/// Calls the handler of a frame in the second pass, and keeps where that is.
#[unsafe(naked)]
unsafe extern "system" fn leaves(
    _record: *mut ExceptionRecord,
    _frame: u64,
    _context: *mut Context,
    _dispatcher: *mut Dispatcher,
    _handler: u64,
    _keeps: *const Leaving<'_>,
) -> i32 {
    naked_asm!(
        ".seh_proc {this}",
        "sub rsp, 0x28",
        ".seh_stackalloc 0x28",
        ".seh_endprologue",
        "mov rax, [rsp + 0x58]",
        "mov [rsp + 0x20], rax",
        "call qword ptr [rsp + 0x50]",
        "nop",
        "add rsp, 0x28",
        "ret",
        ".seh_handler {handler}, @except, @unwind",
        ".seh_endproc",
        this = sym leaves,
        handler = sym was_leaving,
    );
}
// Nobody calls these two: a search knows them by their addresses. If somebody else goes through our frames, they say "ask the next one".
// They mustn't be the same bytes, or the linker could make one out of them.
#[unsafe(naked)]
unsafe extern "system" fn was_searching() {
    naked_asm!("mov eax, 1", "ret")
}
#[unsafe(naked)]
unsafe extern "system" fn was_leaving() {
    naked_asm!("mov eax, 1", "nop", "ret")
}

/// One of the program's instructions has failed, and the kernel has written a [`Told`] at the stack pointer, which `rcx` has too.
///
/// The CPU's own frame lies above that, so whoever searches from here comes to the program's function.
#[no_mangle]
#[unsafe(naked)]
unsafe extern "system" fn carrick_exception(_told: *mut Told) -> ! {
    naked_asm!(
        ".seh_proc carrick_exception",
        ".seh_pushframe",
        ".seh_stackalloc {above}",
        "sub rsp, 0x20",
        ".seh_stackalloc 0x20",
        ".seh_endprologue",
        "call {failed}",
        "ud2",
        ".seh_endproc",
        above = const offset_of!(Told, interrupted),
        failed = sym failed,
    );
}
unsafe extern "system" fn failed(told: *mut Told) -> ! {
    // SAFETY: the kernel has written it.
    let its = unsafe { &mut *told };
    if was_only_a_look(its) {
        // SAFETY: only the program counter is another one, and it's in the same function's place.
        unsafe { goes_on(&its.context, &its.upper) }
    }
    ends_if_missing(&its.record);
    // The CPU has read all these bytes itself: the program's code, and for a division also what it divides by, which is data. Another thread
    // may have changed them since, or taken them away.
    be_exact(&mut its.record, &its.context, &mut byte_if_there);
    // "__fastfail" ends a program at once, and none of its handlers hears of it.
    if its.record.code == NtStatus::STATUS_STACK_BUFFER_OVERRUN.as_u32() {
        breaks(its.record.code)
    }
    // SAFETY: all three stay there until the program goes on.
    unsafe { hears(&mut its.record, &mut its.context, &its.upper) }
}

/// The program has touched a function that nobody has. It says which one, and ends. No handler of its own hears of that: one could take the exception, and then the
/// program would go on as if the function had said something.
fn ends_if_missing(record: &ExceptionRecord) {
    // SAFETY: our loader has filled the block.
    let ours = unsafe { &*our_parameters() };
    let Some(nth) = touches(record, &ours.missing) else {
        return;
    };
    // SAFETY: our loader has written that list and its texts into pages that can only be read, and there is one for each page.
    unsafe {
        let words = (ours.missing.words.as_u64() as *const LastWords).add(nth as usize);
        let LastWords { library, rest } = *words;
        let code = NtStatus::STATUS_ENTRYPOINT_NOT_FOUND.as_u32();
        // From here on no other thread can end the program with a code of its own. If one has already begun to, this one doesn't come back.
        asks(NtServiceId::EndsOthers, [code.into(), 0, 0, 0]);
        for LastWord { at, len } in [library, rest] {
            let mut done = IoStatusBlock::default();
            // Whether anybody reads it doesn't matter any more.
            let _ = NtWriteFile(
                ours.standard_error,
                NtHandle::NULL,
                GuestVa::NULL,
                GuestVa::NULL,
                &raw mut done,
                at.as_u64() as *const u8,
                len as u32,
                GuestVa::NULL,
                core::ptr::null(),
            );
        }
        carrick_ends_now(code)
    }
}

// A function that begins with this has all of its caller's registers in a [`Told`], in a frame of its own. The program counter there is the
// place behind the call, so a program that goes on with these registers returns from here.
macro_rules! with_all_registers {
    ($name:ident, $then:path) => {
        naked_asm!(
            concat!(".seh_proc ", stringify!($name)),
            // Everything after this changes the flags.
            "pushfq",
            ".seh_stackalloc 8",
            "sub rsp, {frame} - 8",
            ".seh_stackalloc {frame} - 8",
            ".seh_endprologue",
            "mov [rsp + {general}], rax",
            "mov [rsp + {general} + 8], rcx",
            "mov [rsp + {general} + 16], rdx",
            "mov [rsp + {general} + 24], rbx",
            "mov [rsp + {general} + 32], rsp",
            "mov [rsp + {general} + 40], rbp",
            "mov [rsp + {general} + 48], rsi",
            "mov [rsp + {general} + 56], rdi",
            "mov [rsp + {general} + 64], r8",
            "mov [rsp + {general} + 72], r9",
            "mov [rsp + {general} + 80], r10",
            "mov [rsp + {general} + 88], r11",
            "mov [rsp + {general} + 96], r12",
            "mov [rsp + {general} + 104], r13",
            "mov [rsp + {general} + 112], r14",
            "mov [rsp + {general} + 120], r15",
            "lea rax, [rip + 5f]",
            "mov [rsp + {general} + 128], rax",
            "mov rax, [rsp + {frame} - 8]",
            "mov [rsp + {eflags}], eax",
            "stmxcsr [rsp + {mxcsr}]",
            "fxsave64 [rsp + {float}]",
            "vextractf128 [rsp + {upper}], ymm0, 1",
            "vextractf128 [rsp + {upper} + 16], ymm1, 1",
            "vextractf128 [rsp + {upper} + 32], ymm2, 1",
            "vextractf128 [rsp + {upper} + 48], ymm3, 1",
            "vextractf128 [rsp + {upper} + 64], ymm4, 1",
            "vextractf128 [rsp + {upper} + 80], ymm5, 1",
            "vextractf128 [rsp + {upper} + 96], ymm6, 1",
            "vextractf128 [rsp + {upper} + 112], ymm7, 1",
            "vextractf128 [rsp + {upper} + 128], ymm8, 1",
            "vextractf128 [rsp + {upper} + 144], ymm9, 1",
            "vextractf128 [rsp + {upper} + 160], ymm10, 1",
            "vextractf128 [rsp + {upper} + 176], ymm11, 1",
            "vextractf128 [rsp + {upper} + 192], ymm12, 1",
            "vextractf128 [rsp + {upper} + 208], ymm13, 1",
            "vextractf128 [rsp + {upper} + 224], ymm14, 1",
            "vextractf128 [rsp + {upper} + 240], ymm15, 1",
            "lea rcx, [rsp + 0x20]",
            "call {then}",
            "5:",
            "nop",
            "add rsp, {frame}",
            "ret",
            ".seh_endproc",
            frame = const FRAME,
            general = const REGISTERS + offset_of!(carrick_nt_abi::exception::Registers, rax),
            eflags = const REGISTERS + offset_of!(carrick_nt_abi::exception::Registers, eflags),
            mxcsr = const REGISTERS + offset_of!(carrick_nt_abi::exception::Registers, mxcsr),
            float = const REGISTERS + offset_of!(Context, float),
            upper = const 0x20 + offset_of!(Told, upper),
            then = sym $then,
        )
    };
}
/// A [`Told`] behind the 32 bytes that belong to whoever is called. The flags are at the end.
const FRAME: usize = 0x20 + size_of::<Told>() + 16;
const REGISTERS: usize = 0x20 + offset_of!(Told, context);
// The stack pointer is odd by 8 as a function begins, and `fxsave64` wants a multiple of 16.
#[expect(
    clippy::disallowed_macros,
    reason = "it stops the build, and never a program"
)]
const _: () = assert!(FRAME % 16 == 8 && REGISTERS.is_multiple_of(16));

/// `RtlCaptureContext`: the registers of whoever calls it, as they are when it has come back. The stack pointer is the caller's too.
///
/// It touches no register, and nothing in the record but the parts that it names. Windows says that all are there but the debug registers
/// (`rust_names.json`).
#[no_mangle]
#[unsafe(naked)]
unsafe extern "system" fn carrick_capture(_to: *mut Context) {
    use carrick_nt_abi::exception::Registers as Its;
    naked_asm!(
        ".seh_proc carrick_capture",
        "pushfq",
        ".seh_stackalloc 8",
        ".seh_endprologue",
        "mov [rcx + {general}], rax",
        "mov [rcx + {general} + 8], rcx",
        "mov [rcx + {general} + 16], rdx",
        "mov [rcx + {general} + 24], rbx",
        "lea rax, [rsp + 16]",
        "mov [rcx + {general} + 32], rax",
        "mov [rcx + {general} + 40], rbp",
        "mov [rcx + {general} + 48], rsi",
        "mov [rcx + {general} + 56], rdi",
        "mov [rcx + {general} + 64], r8",
        "mov [rcx + {general} + 72], r9",
        "mov [rcx + {general} + 80], r10",
        "mov [rcx + {general} + 88], r11",
        "mov [rcx + {general} + 96], r12",
        "mov [rcx + {general} + 104], r13",
        "mov [rcx + {general} + 112], r14",
        "mov [rcx + {general} + 120], r15",
        "mov rax, [rsp + 8]",
        "mov [rcx + {general} + 128], rax",
        "mov eax, [rsp]",
        "mov [rcx + {eflags}], eax",
        "mov word ptr [rcx + {cs}], cs",
        "mov word ptr [rcx + {cs} + 2], ds",
        "mov word ptr [rcx + {cs} + 4], es",
        "mov word ptr [rcx + {cs} + 6], fs",
        "mov word ptr [rcx + {cs} + 8], gs",
        "mov word ptr [rcx + {cs} + 10], ss",
        "stmxcsr [rcx + {mxcsr}]",
        "fxsave64 [rcx + {float}]",
        "mov dword ptr [rcx + {parts}], {captured}",
        "mov rax, [rcx + {general}]",
        "popfq",
        "ret",
        ".seh_endproc",
        general = const offset_of!(Its, rax),
        eflags = const offset_of!(Its, eflags),
        cs = const offset_of!(Its, cs),
        mxcsr = const offset_of!(Its, mxcsr),
        parts = const offset_of!(Its, parts),
        float = const offset_of!(Context, float),
        captured = const Its::CAPTURED,
    )
}

/// How many frames the program doesn't want, how many it has room for, where they go, and where their sum goes, or null. It returns how many there were.
///
/// Who calls it: V8, for the lines that it prints when it gives up (`src/base/debug/stack_trace_win.cc` in `deps/v8` in Node v26.15.1), and Node itself (`src/debug_utils.cc`).
///
/// Citations:
/// - Microsoft Learn: CaptureStackBackTrace function
#[no_mangle]
#[unsafe(naked)]
unsafe extern "system" fn RtlCaptureStackBackTrace(
    _skips: u32,
    _room: u32,
    _to: *mut u64,
    _sum: *mut u32,
) -> u16 {
    with_all_registers!(RtlCaptureStackBackTrace, captured)
}
/// What it returns stays in `rax`. The way up begins in the frame of `RtlCaptureStackBackTrace` itself.
unsafe extern "system" fn captured(told: *mut Told) -> u64 {
    // SAFETY: `RtlCaptureStackBackTrace` has it in its frame.
    let from = unsafe { &(*told).context };
    let its = &from.registers;
    let wanted = Wanted {
        skips: its.rcx as u32,
        room: its.rdx as u32,
    };
    let (to, sum) = (its.r8 as *mut u64, its.r9 as *mut u32);
    let known = Known::read();
    let mut read = word_if_there;
    let from = Registers::of(from);
    let found = traces(from, wanted, &known, known.stack, &mut read, |nth, at| {
        // SAFETY: the program says that it has room for so many.
        unsafe { to.add(nth.into()).write(at.0) }
    });
    if !sum.is_null() {
        // SAFETY: as above.
        unsafe { sum.write(found.sum) }
    }
    found.count.into()
}

/// `RaiseException`: a code, flags, a count of arguments, and where they are.
#[no_mangle]
#[unsafe(naked)]
unsafe extern "system" fn carrick_raise() {
    with_all_registers!(carrick_raise, raised)
}
unsafe extern "system" fn raised(told: *mut Told) -> ! {
    // SAFETY: `carrick_raise` has it in its frame.
    let its = unsafe { &mut *told };
    fill(&mut its.context);
    let at = &its.context.registers;
    let (code, flags, count, arguments) = (at.rcx as u32, at.rdx as u32, at.r8 as u32, at.r9);
    let code = NtStatus::from_raw(code);
    its.record = new_record(code, flags & FINAL | RAISED, at.rip);
    if arguments != 0 {
        // "EXCEPTION_MAXIMUM_PARAMETERS" is 15, and whoever has more loses them.
        let places = its.record.arguments.iter_mut().zip(0..count.into());
        let mut has = 0;
        for (to, index) in places {
            // SAFETY: the program says that they are there. If not, that's another exception.
            *to = unsafe { word(StackVa(arguments.wrapping_add(8u64.wrapping_mul(index)))) };
            has += 1
        }
        its.record.count = has
    }
    // SAFETY: all three lie in the frame of `carrick_raise`.
    unsafe { hears(&mut its.record, &mut its.context, &its.upper) }
}
/// The parts of a `CONTEXT` that `with_all_registers` doesn't write.
fn fill(context: &mut Context) {
    use carrick_nt_abi::exception::Registers as Its;
    context.registers = Its {
        home: [0; 6],
        parts: Its::ALL_PARTS,
        cs: Its::CODE_SEGMENT,
        ds: 0,
        es: 0,
        fs: 0,
        gs: 0,
        ss: Its::STACK_SEGMENT,
        debug: [0; 6],
        ..context.registers
    };
    context.rest.unused = [0; 12];
    context.rest.vectors = [[0; 2]; 26];
    context.rest.control = [0; 2];
    context.rest.last = [0; 4];
}

/// The first pass. The program goes on, or it ends.
///
/// # Safety
/// They have to be there for as long as handlers hear of them.
unsafe fn hears(
    record: *mut ExceptionRecord,
    context: *mut Context,
    upper: *const UpperHalves,
) -> ! {
    let mut hearing = hearing(record, context);
    // SAFETY: as above.
    let (was, flags) = unsafe { (Before::of(&*context), (*record).flags) };
    let exception = Exception {
        may_go_on: flags & FINAL == 0,
    };
    let came = match ask_the_list(exception, &mut hearing) {
        Ok(came) => came,
        Err(rest) => goes_up(rest, &mut hearing),
    };
    let verdict = came.heard_by(&mut hearing);
    let code = hearing.code();
    match verdict {
        Verdict::GoesOn => {
            // SAFETY: the program has these registers, or its handlers have changed them.
            unsafe {
                only_what_counts(&mut *context, &was);
                goes_on(context, upper);
            }
            ends(code)
        }
        // It has no room for another one, and on real Windows its stack is used up then.
        Verdict::Lost(Lost::TooMany) => ends(NtStatus::STATUS_ACCESS_VIOLATION.as_u32()),
        Verdict::NobodyTookIt | Verdict::NobodyTookItAgain | Verdict::Lost(_) => ends(code),
    }
}
/// Nobody out of the first list has taken it, so the frames are next. If nobody takes it at all, the program leaves them, and only its end is left.
///
/// It has some 3 KiB on the stack. The first list was asked before that was there, and the continue handlers are asked after it's gone, because the
/// stack of whoever has the exception may be short.
#[inline(never)]
fn goes_up(rest: Rest, hearing: &mut Hearing) -> Came {
    let known = Known::read();
    let mut from = hearing.registers();
    let came = rest.goes_up(&mut from, &known, known.stack, hearing);
    if came.verdict() == Verdict::NobodyTookIt {
        // The frames that are left hear of the record too, and it may be the program's own.
        let code = hearing.code();
        // If a frame can't be left, the program ends all the same.
        let (Ok(()) | Err(_)) = leave_all(from, &known, known.stack, hearing);
        ends(code)
    }
    came
}
fn hearing(record: *mut ExceptionRecord, context: *mut Context) -> Hearing {
    Hearing {
        record,
        context,
        another: new_record(NtStatus::STATUS_SUCCESS, 0, 0),
        target: 0,
    }
}

/// `RtlUnwindEx`: a frame, a place in its function, a record, what the program finds in `rax`, and two more that we have no use for: room
/// for registers, and a history.
#[no_mangle]
#[unsafe(naked)]
pub(crate) unsafe extern "system" fn carrick_unwind() {
    with_all_registers!(carrick_unwind, unwinds)
}
unsafe extern "system" fn unwinds(told: *mut Told) -> ! {
    // SAFETY: `carrick_unwind` has it in its frame.
    let its = unsafe { &mut *told };
    fill(&mut its.context);
    let at = &its.context.registers;
    its.record = new_record(NtStatus::STATUS_UNWIND, 0, at.rip);
    let record = match at.r8 {
        0 => &raw mut its.record,
        theirs => theirs as *mut ExceptionRecord,
    };
    let target = CodeVa(at.rdx);
    // "If this parameter is NULL, the function performs an exit unwind."
    let way = match at.rcx {
        0 => Way::LeavesAll,
        frame => Way::Lands(Landing {
            frame: StackVa(frame),
            at: target,
            value: at.r9,
        }),
    };
    let mut registers = Registers::of(&its.context);
    // The rest lies in the frame of `carrick_unwind`.
    let mut hearing = hearing(record, &mut its.context);
    hearing.target = target.0;
    let known = Known::read();
    let landed = land(&mut registers, way, &known, known.stack, &mut hearing);
    let landed = landed.map_err(Lost::another);
    let landed = landed.and(match way {
        Way::Lands(_) | Way::Ends => Ok(()),
        Way::LeavesAll => Err(Some(Another::NoFrameLeft)),
    });
    match landed {
        Ok(()) => {
            if let Way::Lands(to) = way {
                // SAFETY: the record is ours, or the program says that it's there.
                to.lands(unsafe { &*hearing.record }, &mut registers)
            }
            registers.put_into(&mut its.context);
            // SAFETY: as above.
            if let Some(function) = called_first(unsafe { &*hearing.record }) {
                // SAFETY: the record says that it wants this.
                unsafe { calls_before_it_lands(function, hearing.record, &registers, its) }
            }
            // SAFETY: the program has said that it goes on there.
            unsafe { goes_on(&its.context, &its.upper) }
        }
        Err(Some(what)) => {
            its.record = its_record(what, its.context.registers.rip);
            // SAFETY: all three lie in the frame of `carrick_unwind`, and its caller is the one who can't land.
            unsafe { hears(&mut its.record, &mut its.context, &its.upper) }
        }
        Err(None) => {}
    }
    ends(hearing.code())
}

/// The frame of [`calls_from_the_landing`]. The stack is at a multiple of 16 for each call.
#[repr(C, align(16))]
struct Lands(LandingFrame);
/// "RtlRestoreContext function", for a record with the code `STATUS_UNWIND_CONSOLIDATE`: the frames have been left, and before the program goes on
/// it calls this function with the record. That one says where the program goes on.
///
/// The frames that were left are still there in memory while it runs, because what somebody has thrown lies in one of them. But nobody may come to
/// them any more. So this function's frame looks as if the CPU had stopped the program where it lands, and whoever goes up from here comes there.
///
/// It's a function of its own, because whoever asks the handlers needs no place for this on the stack below them.
///
/// # Safety
/// The record's function has to be one, and nobody comes back from here.
#[inline(never)]
unsafe fn calls_before_it_lands(
    CodeVa(function): CodeVa,
    record: *const ExceptionRecord,
    lands_with: &Registers,
    told: &mut Told,
) -> ! {
    let at = GuestVa(told as *mut Told as u64);
    let lands = Lands(LandingFrame::new(lands_with, &told.context, at));
    // SAFETY: the caller says so.
    unsafe { calls_from_the_landing(&lands, record, function) }
}
/// Goes to that frame, and calls from there. What lies below it is this file's own, and nobody needs it any more.
#[unsafe(naked)]
unsafe extern "system" fn calls_from_the_landing(
    _lands: *const Lands,
    _record: *const ExceptionRecord,
    _function: u64,
) -> ! {
    naked_asm!(
        ".seh_proc {this}",
        ".seh_pushframe",
        ".seh_stackalloc {machine}",
        ".seh_savereg rbx, {kept}",
        ".seh_savereg rbp, {kept} + 8",
        ".seh_savereg rsi, {kept} + 16",
        ".seh_savereg rdi, {kept} + 24",
        ".seh_savereg r12, {kept} + 32",
        ".seh_savereg r13, {kept} + 40",
        ".seh_savereg r14, {kept} + 48",
        ".seh_savereg r15, {kept} + 56",
        ".seh_savexmm xmm6, {vectors}",
        ".seh_savexmm xmm7, {vectors} + 16",
        ".seh_savexmm xmm8, {vectors} + 32",
        ".seh_savexmm xmm9, {vectors} + 48",
        ".seh_savexmm xmm10, {vectors} + 64",
        ".seh_savexmm xmm11, {vectors} + 80",
        ".seh_savexmm xmm12, {vectors} + 96",
        ".seh_savexmm xmm13, {vectors} + 112",
        ".seh_savexmm xmm14, {vectors} + 128",
        ".seh_savexmm xmm15, {vectors} + 144",
        ".seh_endprologue",
        "mov rsp, rcx",
        "mov rcx, rdx",
        "call r8",
        "mov rcx, [rsp + {told}]",
        "mov rdx, rax",
        "call {goes_on}",
        "ud2",
        ".seh_endproc",
        this = sym calls_from_the_landing,
        machine = const offset_of!(LandingFrame, rip),
        kept = const offset_of!(LandingFrame, kept),
        vectors = const offset_of!(LandingFrame, vectors),
        told = const offset_of!(LandingFrame, told),
        goes_on = sym goes_on_at,
    )
}
unsafe extern "system" fn goes_on_at(told: *mut Told, rip: u64) -> ! {
    // SAFETY: it lies in the frame of `carrick_unwind`, and whoever was called says that the program goes on there.
    unsafe {
        (*told).context.registers.rip = rip;
        goes_on(&(*told).context, &(*told).upper);
        ends((*told).record.code)
    }
}

/// Our kernel gives the thread these registers. It only comes back if nobody can read them.
///
/// # Safety
/// Nothing of what is below them on the stack is there afterwards.
unsafe fn goes_on(context: *const Context, upper: *const UpperHalves) {
    // SAFETY: the caller says so.
    unsafe {
        asm!(
            "syscall",
            inout("rax") 4u64 => _, // NtServiceId::GoesOn
            in("r10") context,
            in("rdx") upper,
            out("rcx") _,
            out("r11") _,
        )
    }
}
/// Nobody has taken the exception. A program that is ending already has another code.
///
/// Bare: its code.
pub(crate) fn ends(code: u32) -> ! {
    fails(code, Fails::NobodyTookIt)
}
/// The program is broken and ends at once, also in the middle of its end. That code counts in any case.
///
/// Bare: a code.
pub(crate) fn breaks(code: u32) -> ! {
    fails(code, Fails::ItIsBroken)
}
fn fails(code: u32, why: Fails) -> ! {
    // SAFETY: the process ends.
    unsafe {
        asm!(
            "syscall",
            "ud2",
            in("rax") 5u64, // NtServiceId::NobodyTookIt
            in("r10") u64::from(code),
            in("rdx") u64::from(why.as_u32()),
            options(noreturn),
        )
    }
}

/// `RaiseFailFastException`, and a damaged heap: the process ends at once, and nobody is asked.
#[no_mangle]
pub(crate) extern "system" fn carrick_fail_fast(code: u32) -> ! {
    breaks(code)
}

/// `RtlLookupFunctionEntry`: where the list has the function with this address, or null. The image's address goes to `image`.
#[no_mangle]
unsafe extern "system" fn carrick_function_entry(at: u64, image: *mut u64) -> u64 {
    let Some(module) = Known::read().with(CodeVa(at)) else {
        return 0;
    };
    // SAFETY: the program says that there is room for it.
    unsafe { *image = module.base().0 }
    let place = module.place(CodeVa(at));
    let entry = place.and_then(|place| module.listed(place));
    entry.map_or(0, |(entry, _)| entry.0)
}
/// `RtlVirtualUnwind`, without its last argument: we don't say where on the stack each register was. It returns the frame's handler, or null.
///
/// If there is no way up, the caller's address is 0, and so the program's walk ends there.
#[no_mangle]
unsafe extern "system" fn carrick_step_up(
    handles: u32,
    image: u64,
    at: u64,
    entry: *const carrick_nt_user::Function,
    context: *mut Context,
    data: *mut u64,
    established: *mut u64,
) -> u64 {
    // "UNW_FLAG_EHANDLER" and "UNW_FLAG_UHANDLER". For both at once, the first one is asked for.
    let kind = if handles & 1 == 0 && handles & 2 != 0 {
        Handles::Unwinding
    } else {
        Handles::Exceptions
    };
    let known = Known::read();
    // SAFETY: the program says that all of them are there.
    unsafe {
        let mut registers = Registers::of(&*context);
        registers.pc = CodeVa(at);
        let function = *entry;
        let steps = &mut Steps::for_a_search();
        // The stack that the program means can be anywhere.
        let mut read = |at| Some(word(at));
        let base = CodeVa(image);
        // Code that the program has written itself is only known by the function.
        let module = known.with(CodeVa(at)).or_else(|| known.with(base));
        let module = module.filter(|its| its.base() == base);
        let one = || Module::of_one(base, function, |CodeVa(at)| byte_if_there(at));
        let found = Some(module.unwrap_or_else(one)).and_then(|module| {
            let frame = module.unwind_in(function, &mut registers, kind, steps, &mut read);
            let frame = frame.ok()?;
            let handler = frame.handler.filter(|_| handles & 3 != 0);
            let handler = handler.map(|(_, code, data)| (code, module.address(data)));
            Some((frame.established, handler))
        });
        let Some((frame, handler)) = found else {
            (*context).registers.rip = 0;
            return 0;
        };
        registers.put_into(&mut *context);
        *established = frame.0;
        let Some((code, its_data)) = handler else {
            return 0;
        };
        *data = its_data.0;
        code.0
    }
}

// What the compiler calls to copy, to fill and to compare memory. They are assembler because a Rust function with a name of its own would be
// exported too, and no program may call these.
global_asm!(
    // `rcx` is where it goes, `rdx` where it comes from, `r8` how many bytes. It returns `rcx`.
    ".globl memcpy",
    "memcpy:",
    "mov rax, rcx",
    "2: test r8, r8",
    "jz 3f",
    "dec r8",
    "mov r9b, [rdx + r8]",
    "mov [rcx + r8], r9b",
    "jmp 2b",
    "3: ret",
    // The byte is in `dl`.
    ".globl memcmp",
    "memcmp:",
    "xor r9d, r9d",
    "21: cmp r9, r8",
    "je 22f",
    "movzx eax, byte ptr [rcx + r9]",
    "movzx r10d, byte ptr [rdx + r9]",
    "inc r9",
    "sub eax, r10d",
    "jz 21b",
    "ret",
    "22: xor eax, eax",
    "ret",
    ".globl memset",
    "memset:",
    "mov rax, rcx",
    "2: test r8, r8",
    "jz 3f",
    "dec r8",
    "mov [rcx + r8], dl",
    "jmp 2b",
    "3: ret",
);
