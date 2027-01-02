//! Where each thread begins, and how it ends.
//!
//! The kernel makes a thread's memory and tells it all in registers. Here the thread fills its own block, before anything of the program's runs.
use crate::{
    asks, carrick_ends_now, carrick_keep_folder, libraries,
    lists::{self, List},
    own_data, told,
};
use carrick_nt_abi::{
    AboveStacks, GuestVa, HearingFile, LoadedImage, NtHandle, NtServiceId, NtStatus, OurParameters,
    OverlappedEntry, Peb, ProcessBasics, ProgramTimes, RtlUserProcessParameters, Teb, ThreadSlots,
    ThreadTimes, UnicodeString, VersionInformation, Win32Error,
};
use carrick_nt_user::{PriorityClass, Reason};
use core::{
    arch::{asm, naked_asm},
    mem::offset_of,
    sync::atomic::Ordering::Relaxed,
};

/// The block of this thread.
pub(crate) fn block() -> *mut Teb {
    let its: *mut Teb;
    // SAFETY: each thread begins with its block there.
    unsafe {
        asm!("mov {}, gs:[0x30]", out(reg) its, options(pure, readonly, nostack, preserves_flags))
    }
    its
}
/// The slots of this thread, and what else we keep for it.
pub(crate) fn slots() -> *mut ThreadSlots {
    // SAFETY: each thread begins with its block.
    unsafe { block().byte_add(ThreadSlots::AT).cast::<ThreadSlots>() }
}
/// What our loader has written for our libraries. Nobody changes it.
pub(crate) fn our_parameters() -> *const OurParameters {
    // SAFETY: our loader has filled both blocks.
    unsafe {
        let process = (*block()).process_environment_block.as_u64() as *const Peb;
        let parameters = (*process).process_parameters.as_u64() as *const RtlUserProcessParameters;
        &raw const (*parameters).ours
    }
}
/// Where the program's own file is, as this launch says.
pub(crate) fn programs_path() -> &'static UnicodeString {
    // SAFETY: as above.
    unsafe {
        let process = (*block()).process_environment_block.as_u64() as *const Peb;
        &(*((*process).process_parameters.as_u64() as *const RtlUserProcessParameters))
            .image_path_name
    }
}
/// Those files that hear of something, in the order in which they hear that the program begins.
pub(crate) fn hears(ours: &'static OurParameters) -> &'static [HearingFile] {
    // SAFETY: as below.
    #[expect(clippy::disallowed_methods, reason = "it is an address and a count")]
    unsafe {
        core::slice::from_raw_parts(
            ours.hears.as_u64() as *const HearingFile,
            ours.hears_count as usize,
        )
    }
}
/// The program, and behind it each library.
pub(crate) fn images(ours: &'static OurParameters) -> &'static [LoadedImage] {
    // SAFETY: our loader has written this list into pages that can only be read, and it stays. A program that changes that harms only itself.
    #[expect(clippy::disallowed_methods, reason = "it is an address and a count")]
    unsafe {
        core::slice::from_raw_parts(
            ours.images.as_u64() as *const LoadedImage,
            ours.images_count as usize,
        )
    }
}
/// Where the block of the process is, for threads that come later. The first one writes it before there is another.
static PROCESS: Address = Address::new(0);
#[expect(
    clippy::disallowed_types,
    reason = "the first thread writes it once, and each later one is made after that, by a call that orders the two"
)]
type Address = core::sync::atomic::AtomicU64;

/// The first thread begins here, with the program's entry point and with its own number. Its block is there already, but for the number.
///
/// **If there is a file, the program isn't there yet.** This thread reads it then, as it would read a library, and nobody else has looked at more than its heads. Whoever has started the program is back from
/// its call by now, so what is wrong becomes the program's end.
///
/// So many functions may be missing then, and only our kernel says that: no program can say it for another one.
///
/// **If the entry point returns, only this thread ends.** The process goes on for as long as it has others. [`carrick_exit_thread`] says how it
/// ends then.
///
/// # Safety
/// Only our kernel starts here, once for each process.
#[no_mangle]
unsafe extern "system" fn carrick_process_start(
    entry: unsafe extern "system" fn() -> u32,
    number: u64,
    file: NtHandle,
    may_lack: u64,
) -> ! {
    // SAFETY: the block is there, and nobody else knows it yet.
    unsafe {
        (*block()).number = number;
        PROCESS.store((*block()).process_environment_block.as_u64(), Relaxed);
        // What the file needs is looked for there too.
        let folder = (*our_parameters()).folder;
        if folder.length != 0 {
            let units = u64::from(folder.length) / size_of::<u16>() as u64;
            let status = carrick_keep_folder(folder.buffer, units);
            if status != NtStatus::STATUS_SUCCESS {
                carrick_ends_now(status.as_u32())
            }
        }
        if !file.is_null() {
            match libraries::reads_itself(file, may_lack) {
                Ok(its) => libraries::goes_on(its),
                Err(why) => carrick_ends_now(why.as_u32()),
            }
        }
        program_begins(entry)
    }
}
/// The program lies where it belongs, and this is its first thread, at the top of its stack.
///
/// # Safety
/// As above, once.
pub(crate) unsafe extern "system" fn program_begins(
    entry: unsafe extern "system" fn() -> u32,
) -> ! {
    // SAFETY: as above.
    unsafe {
        // Without memory for this there is no program, as without memory for its stack.
        let Some(list) = lists::new(GuestVa::NULL, GuestVa::NULL) else {
            carrick_ends_now(NtStatus::STATUS_NO_MEMORY.0)
        };
        (*block()).thread_local = list;
        own_data::begins(Reason::ProcessBegins);
        enters(entry)
    }
}
/// Calls the program's first function. The registers that a function gives back as they were (rbx, rbp, rsi, rdi, and r12 to r15) have numbers of ours by now, and the program finds zeros there.
///
/// An unwind comes through here, so this says what it does to the stack.
#[unsafe(naked)]
unsafe extern "system" fn enters(_entry: unsafe extern "system" fn() -> u32) -> ! {
    naked_asm!(
        ".seh_proc {this}",
        "sub rsp, 40",
        ".seh_stackalloc 40",
        ".seh_endprologue",
        "xor ebx, ebx",
        "xor ebp, ebp",
        "xor esi, esi",
        "xor edi, edi",
        "xor r12d, r12d",
        "xor r13d, r13d",
        "xor r14d, r14d",
        "xor r15d, r15d",
        "call rcx",
        "mov ecx, eax",
        "call {exits}",
        "ud2",
        ".seh_endproc",
        this = sym enters,
        exits = sym carrick_exit_thread,
    )
}

/// Every later thread begins here: its list, a word that says nothing, the thread's number, its block, and in `r10` the lowest address
/// of its stack. The stack ends where the block begins, or below the thread's own data if the program's file asks for that.
#[unsafe(naked)]
unsafe extern "system" fn begins(_list: u64, _: u64, _number: u64, _block: u64) -> ! {
    naked_asm!(
        "mov [r9 + {itself}], r9",
        "mov [r9 + {limit}], r10",
        "mov [r9 + {number}], r8",
        "mov rax, [rip + {process}]",
        "mov [r9 + {its_process}], rax",
        "mov rax, [rax + {parameters}]",
        "mov rax, [rax + {takes}]",
        "sub rsp, rax",
        "mov r11, r9",
        "sub r11, rax",
        "mov [r9 + {base}], r11",
        // It returns to nobody, as the stack says.
        "jmp {runs}",
        itself = const offset_of!(Teb, itself),
        base = const offset_of!(Teb, stack_base),
        limit = const offset_of!(Teb, stack_limit),
        number = const offset_of!(Teb, number),
        its_process = const offset_of!(Teb, process_environment_block),
        process = sym PROCESS,
        parameters = const offset_of!(Peb, process_parameters),
        takes = const offset_of!(RtlUserProcessParameters, ours)
            + offset_of!(OurParameters, above_stacks)
            + offset_of!(AboveStacks, takes),
        runs = sym runs,
    )
}
/// "ExitThread is called implicitly" with what the function returns.
unsafe extern "system" fn runs(list: &'static List) -> ! {
    // SAFETY: the program has said that this is its function, and nothing of it has run on this thread.
    let code = unsafe {
        (*block()).thread_local = GuestVa::new(core::ptr::from_ref(list) as u64);
        own_data::begins(Reason::ThreadBegins);
        calls(list.argument, list.runs)
    };
    carrick_exit_thread(code)
}

/// Calls the program's function: `LPTHREAD_START_ROUTINE`.
#[unsafe(naked)]
unsafe extern "system" fn calls(_argument: GuestVa, _function: GuestVa) -> u32 {
    naked_asm!("jmp rdx")
}

/// A new thread's handle and its number.
#[repr(C)]
struct NewThread {
    handle: NtHandle,
    number: u64,
}
/// `CreateThread`: what it runs, an argument, how long its stack is, where the handle and the number go, and whether it comes suspended.
///
/// The stack is a multiple of 64 KiB. What the thread needs for its own data comes on top.
#[no_mangle]
unsafe extern "system" fn carrick_make_thread(
    runs: GuestVa,
    argument: GuestVa,
    stack: u64,
    to: *mut NewThread,
    waits: u32,
) -> NtStatus {
    let begins = begins as *const () as u64;
    // SAFETY: nobody changes it.
    let takes = unsafe { (*our_parameters()).above_stacks.takes };
    let stack = stack.saturating_add(takes);
    let Some(list) = lists::new(runs, argument) else {
        return NtStatus::STATUS_NO_MEMORY;
    };
    let words = [begins, list.as_u64(), 0, stack];
    let service = if waits == 0 {
        NtServiceId::MakesThread
    } else {
        NtServiceId::MakesStoppedThread
    };
    let (status, [handle, number]) = asks(service, words);
    if status == NtStatus::STATUS_SUCCESS {
        let handle = NtHandle::from_raw(handle);
        // SAFETY: our `kernel32` has it on its stack.
        unsafe { to.write(NewThread { handle, number }) }
    } else {
        lists::goes(list)
    }
    status
}
/// `ExitThread`. The functions that the program's file names hear of it first.
///
/// **If it was the last thread, the process ends with its code,** as the page says and as real Windows does (`last_one.json`). Other
/// programs end with 0 there, minutes later (`thread_rules-alone.json`). We conclude that a thread of Windows' own ends last then, and nobody has seen
/// it. We have no such threads.
///
/// Bare: a code. Only the program knows what it means.
#[no_mangle]
extern "system" fn carrick_exit_thread(code: u32) -> ! {
    own_data::thread_ends(code);
    told::has_ended();
    // SAFETY: the thread ends, and nothing of its stack is needed.
    unsafe {
        asm!(
            "syscall",
            "ud2",
            in("eax") NtServiceId::EndsThread.as_u32(),
            in("r10") u64::from(code),
            options(noreturn),
        )
    }
}
/// `GetExitCodeThread`, and the thread's number behind it.
#[no_mangle]
unsafe extern "system" fn carrick_tell_thread(thread: NtHandle, to: *mut [u32; 2]) -> NtStatus {
    let (status, more) = asks(NtServiceId::TellsThread, [thread.as_u64(), 0, 0, 0]);
    if status == NtStatus::STATUS_SUCCESS {
        // SAFETY: our `kernel32` has it on its stack. Each of the two has 32 bits.
        unsafe { to.write(more.map(|one| one as u32)) }
    }
    status
}
/// `SuspendThread`. `to` says how often it was suspended before.
#[no_mangle]
unsafe extern "system" fn carrick_stop_thread(thread: NtHandle, to: *mut u32) -> NtStatus {
    how_often(NtServiceId::StopsThread, thread, to)
}
/// `ResumeThread`, and the same.
#[no_mangle]
unsafe extern "system" fn carrick_let_thread_go(thread: NtHandle, to: *mut u32) -> NtStatus {
    how_often(NtServiceId::LetsThreadGo, thread, to)
}
unsafe fn how_often(service: NtServiceId, thread: NtHandle, to: *mut u32) -> NtStatus {
    let (status, [before, _]) = asks(service, [thread.as_u64(), 0, 0, 0]);
    if status == NtStatus::STATUS_SUCCESS {
        // SAFETY: our `kernel32` has it on its stack. It's 127 at most.
        unsafe { to.write(before as u32) }
    }
    status
}
/// `WaitForMultipleObjects` for any of them. If one was there, `to` says which.
#[no_mangle]
unsafe extern "system" fn carrick_wait_for_any(
    count: u32,
    handles: *const NtHandle,
    milliseconds: u32,
    to: *mut u32,
) -> NtStatus {
    let words = [count.into(), handles as u64, milliseconds.into(), 0];
    let (status, [which, _]) = asks(NtServiceId::WaitsForAny, words);
    if [NtStatus::STATUS_SUCCESS, NtStatus::STATUS_ABANDONED_WAIT_0].contains(&status) {
        // SAFETY: our `kernel32` has it on its stack.
        unsafe { to.write(which as u32) }
    }
    status
}
/// `CreateEvent`: whether it stays set for everybody, and whether it's set now.
#[no_mangle]
unsafe extern "system" fn carrick_make_event(
    stays: u32,
    is_set: u32,
    to: *mut NtHandle,
) -> NtStatus {
    let words = [stays.into(), is_set.into(), 0, 0];
    let (status, [handle, _]) = asks(NtServiceId::MakesEvent, words);
    if status == NtStatus::STATUS_SUCCESS {
        // SAFETY: our `kernel32` has it on its stack.
        unsafe { to.write(NtHandle::from_raw(handle)) }
    }
    status
}
/// `CreateSemaphore`: how many waits it lets through, and how many it may ever have.
#[no_mangle]
unsafe extern "system" fn carrick_make_semaphore(
    count: i32,
    most: i32,
    to: *mut NtHandle,
) -> NtStatus {
    let words = [count, most].map(|its| u64::from(its.cast_unsigned()));
    let (status, [handle, _]) = asks(NtServiceId::MakesSemaphore, [words[0], words[1], 0, 0]);
    if status == NtStatus::STATUS_SUCCESS {
        // SAFETY: our `kernel32` has it on its stack.
        unsafe { to.write(NtHandle::from_raw(handle)) }
    }
    status
}
/// `ReleaseSemaphore`: how many more waits it lets through. It says how many it would have let through before.
#[no_mangle]
unsafe extern "system" fn carrick_let_more_through(
    semaphore: NtHandle,
    more: i32,
    before: *mut u32,
) -> NtStatus {
    let words = [semaphore.as_u64(), more.cast_unsigned().into(), 0, 0];
    let (status, [was, _]) = asks(NtServiceId::LetsMoreThrough, words);
    if status == NtStatus::STATUS_SUCCESS {
        // SAFETY: our `kernel32` has it on its stack.
        unsafe { before.write(was as u32) }
    }
    status
}
/// `CreateMutex`: whether its maker has it, and its name: how many units, or 0, and whether it's for all sessions. It says whether the name was
/// there already.
#[no_mangle]
unsafe extern "system" fn carrick_make_mutex(
    is_owned: u32,
    name: *const u16,
    units: u32,
    is_global: u32,
    to: *mut NtHandle,
    was_there: *mut u32,
) -> NtStatus {
    let words = [is_owned.into(), name as u64, units.into(), is_global.into()];
    let (status, [handle, was]) = asks(NtServiceId::MakesMutex, words);
    if status == NtStatus::STATUS_SUCCESS {
        // SAFETY: our `kernel32` has both on its stack.
        unsafe {
            to.write(NtHandle::from_raw(handle));
            was_there.write(was as u32)
        }
    }
    status
}
/// `CreateWaitableTimerEx`: whether it stays set for everybody.
#[no_mangle]
unsafe extern "system" fn carrick_make_timer(stays: u32, to: *mut NtHandle) -> NtStatus {
    let (status, [handle, _]) = asks(NtServiceId::MakesTimer, [stays.into(), 0, 0, 0]);
    if status == NtStatus::STATUS_SUCCESS {
        // SAFETY: our `kernel32` has it on its stack.
        unsafe { to.write(NtHandle::from_raw(handle)) }
    }
    status
}
/// What time it is, in units of 100 ns: how long the machine's counter has run, and since 1601.
///
/// Each look is a call of the kernel. Windows has a page for it that every program can read, and ours comes later.
#[no_mangle]
unsafe extern "system" fn carrick_tell_time(to: *mut [u64; 2]) {
    let (_, both) = asks(NtServiceId::TellsTime, [0; 4]);
    // SAFETY: our `kernel32` has it on its stack.
    unsafe { to.write(both) }
}
/// The CPUs, a bit for each, and the process's number.
#[no_mangle]
unsafe extern "system" fn carrick_tell_machine(to: *mut [u64; 2]) {
    let (_, both) = asks(NtServiceId::TellsMachine, [0; 4]);
    // SAFETY: our `kernel32` has it on its stack.
    unsafe { to.write(both) }
}
/// How much memory the machine has, and how much of it is free, both in bytes.
#[no_mangle]
unsafe extern "system" fn carrick_tell_free_memory(to: *mut [u64; 2]) {
    let (_, both) = asks(NtServiceId::TellsFreeMemory, [0; 4]);
    // SAFETY: as above.
    unsafe { to.write(both) }
}
/// 16 random bytes that nobody else gets.
#[no_mangle]
unsafe extern "system" fn carrick_give_random(to: *mut [u64; 2]) {
    let (_, both) = asks(NtServiceId::GivesRandom, [0; 4]);
    // SAFETY: our `bcryptprimitives` has it on its stack.
    unsafe { to.write(both) }
}
/// The error of Win32 that belongs to a status. It leaves the thread's last error as it is.
///
/// Citations:
/// - Microsoft Learn: RtlNtStatusToDosError function
#[no_mangle]
extern "system" fn RtlNtStatusToDosError(status: NtStatus) -> Win32Error {
    Win32Error::told_for(status)
}
/// Citations:
/// - Microsoft Learn: RtlGetVersion function
///
/// # Safety
/// The place for it has to be there.
#[no_mangle]
unsafe extern "system" fn RtlGetVersion(to: *mut VersionInformation) -> NtStatus {
    // SAFETY: the caller says so.
    unsafe { (*to).says_ours() }
    NtStatus::STATUS_SUCCESS
}
/// One more condition for `VerifyVersionInfoW`.
///
/// Who calls it: Node itself, which asks whether it's Windows 10 (`src/node_main.cc` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: VerSetConditionMask function
#[no_mangle]
extern "system" fn VerSetConditionMask(mask: u64, fields: u32, how: u8) -> u64 {
    carrick_nt_user::adds_condition(mask, fields, how)
}
/// The block of the process. No page of Microsoft's describes this function. We know it from Go's own source (BSD licence):
/// `src/runtime/os_windows.go`.
#[no_mangle]
extern "system" fn RtlGetCurrentPeb() -> GuestVa {
    // SAFETY: each thread begins with its block.
    unsafe { (*block()).process_environment_block }
}
/// `GetFileType`: what this handle is for.
#[no_mangle]
unsafe extern "system" fn carrick_tell_handle(handle: NtHandle, to: *mut u32) -> NtStatus {
    let (status, [kind, _]) = asks(NtServiceId::TellsHandle, [handle.as_u64(), 0, 0, 0]);
    if status == NtStatus::STATUS_SUCCESS {
        // SAFETY: our `kernel32` has it on its stack.
        unsafe { to.write(kind as u32) }
    }
    status
}
/// `DuplicateHandle` in the same process: the first handle, whether the new one goes along to a program that this one starts, and whether it has
/// other rights than the first one, and which.
#[no_mangle]
unsafe extern "system" fn carrick_copy_handle(
    handle: NtHandle,
    along: u32,
    has_others: u32,
    rights: u32,
    to: *mut NtHandle,
) -> NtStatus {
    let words = [
        handle.as_u64(),
        along.into(),
        has_others.into(),
        rights.into(),
    ];
    let (status, [copy, _]) = asks(NtServiceId::CopiesHandle, words);
    if status == NtStatus::STATUS_SUCCESS {
        // SAFETY: as above.
        unsafe { to.write(NtHandle::from_raw(copy)) }
    }
    status
}
/// `CreateProcessW`: what the new program is, whether its thread comes suspended, and where its two handles go.
#[no_mangle]
unsafe extern "system" fn carrick_start_program(
    asks_for: GuestVa,
    suspended: u32,
    to: *mut [NtHandle; 2],
) -> NtStatus {
    let words = [asks_for.as_u64(), suspended.into(), 0, 0];
    let (status, handles) = asks(NtServiceId::StartsProgram, words);
    if status == NtStatus::STATUS_SUCCESS {
        // SAFETY: our `kernel32` has it on its stack.
        unsafe { to.write(handles.map(NtHandle::from_raw)) }
    }
    status
}
/// `OpenProcess`: its number, and which rights the handle has.
#[no_mangle]
unsafe extern "system" fn carrick_open_process(
    number: u32,
    rights: u32,
    to: *mut NtHandle,
) -> NtStatus {
    let words = [number.into(), rights.into(), 0, 0];
    let (status, [handle, _]) = asks(NtServiceId::OpensProcess, words);
    if status == NtStatus::STATUS_SUCCESS {
        // SAFETY: as above.
        unsafe { to.write(NtHandle::from_raw(handle)) }
    }
    status
}
/// `GetExitCodeProcess` and `GetProcessId`: the code, or 259 while it runs, and the number.
#[no_mangle]
unsafe extern "system" fn carrick_tell_process(process: NtHandle, to: *mut [u32; 2]) -> NtStatus {
    let (status, both) = asks(NtServiceId::TellsProcess, [process.as_u64(), 0, 0, 0]);
    if status == NtStatus::STATUS_SUCCESS {
        // SAFETY: as above.
        unsafe { to.write(both.map(|its| its as u32)) }
    }
    status
}
/// **Only what a program asks about itself:** its number, that of whoever has started it, and the few things beside them. Of another program, and for every other question, it
/// says that nobody has written it.
///
/// Who calls it: libuv, for `process.ppid` (`uv_os_getppid` in `deps/uv/src/win/util.c` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: NtQueryInformationProcess function, "PROCESS_BASIC_INFORMATION"
///
/// # Safety
/// `to` has to be there for as many bytes as `room` says, and `told` has to be there or null.
#[no_mangle]
unsafe extern "system" fn NtQueryInformationProcess(
    process: NtHandle,
    question: u32,
    to: *mut ProcessBasics,
    room: u32,
    told: *mut u32,
) -> NtStatus {
    if question != ProcessBasics::CLASS {
        return NtStatus::STATUS_NOT_IMPLEMENTED;
    }
    if room != ProcessBasics::LEN {
        return NtStatus::STATUS_INFO_LENGTH_MISMATCH;
    }
    let (status, [code, number]) = asks(NtServiceId::TellsProcess, [process.as_u64(), 0, 0, 0]);
    if status != NtStatus::STATUS_SUCCESS {
        return status;
    }
    let (_, [cpus, mine]) = asks(NtServiceId::TellsMachine, [0; 4]);
    if number != mine {
        return NtStatus::STATUS_NOT_IMPLEMENTED;
    }
    let (_, [maker, _]) = asks(NtServiceId::TellsMaker, [0; 4]);
    let itself = NtHandle::CURRENT_PROCESS.as_u64();
    let (_, [class, _]) = asks(NtServiceId::TellsPriority, [itself, 0, 0, 0]);
    let class = PriorityClass::of(class as u32).unwrap_or(PriorityClass::Normal);
    let its = ProcessBasics {
        code: code as u32,
        block: (*block()).process_environment_block,
        cpus,
        urgency: class.base(),
        number,
        maker,
    };
    // Either place may be odd.
    #[expect(clippy::disallowed_methods, reason = "a program's address may be odd")]
    {
        to.write_unaligned(its);
        if !told.is_null() {
            told.write_unaligned(ProcessBasics::LEN)
        }
    }
    status
}
/// `GetProcessTimes`: all four in one piece.
#[no_mangle]
unsafe extern "system" fn carrick_tell_times(process: NtHandle, to: *mut ProgramTimes) -> NtStatus {
    asks(NtServiceId::TellsTimes, [process.as_u64(), to as u64, 0, 0]).0
}
/// `GetThreadTimes` and `QueryThreadCycleTime`: all of it in one piece.
#[no_mangle]
unsafe extern "system" fn carrick_tell_thread_times(
    thread: NtHandle,
    to: *mut ThreadTimes,
) -> NtStatus {
    let words = [thread.as_u64(), to as u64, 0, 0];
    asks(NtServiceId::TellsThreadTimes, words).0
}
/// `GetPriorityClass`: the class, as a program says it.
#[no_mangle]
unsafe extern "system" fn carrick_tell_priority(process: NtHandle, to: *mut u32) -> NtStatus {
    let (status, [class, _]) = asks(NtServiceId::TellsPriority, [process.as_u64(), 0, 0, 0]);
    if status == NtStatus::STATUS_SUCCESS {
        // SAFETY: as above.
        unsafe { to.write(class as u32) }
    }
    status
}
/// `SetPriorityClass`.
#[no_mangle]
unsafe extern "system" fn carrick_set_priority(process: NtHandle, class: u32) -> NtStatus {
    let words = [process.as_u64(), class.into(), 0, 0];
    asks(NtServiceId::SetsPriority, words).0
}
/// `K32EnumProcessModules`: whether this program may see which libraries another one has, or its own.
#[no_mangle]
unsafe extern "system" fn carrick_sees_program(process: NtHandle) -> NtStatus {
    asks(NtServiceId::SeesProgram, [process.as_u64(), 0, 0, 0]).0
}
/// `GetThreadPriority`: the number, as a program says it.
#[no_mangle]
unsafe extern "system" fn carrick_tell_thread_priority(thread: NtHandle, to: *mut i32) -> NtStatus {
    let words = [thread.as_u64(), 0, 0, 0];
    let (status, [its, _]) = asks(NtServiceId::TellsThreadPriority, words);
    if status == NtStatus::STATUS_SUCCESS {
        // SAFETY: as above.
        unsafe { to.write(its as i32) }
    }
    status
}
/// `SetThreadPriority`.
#[no_mangle]
unsafe extern "system" fn carrick_set_thread_priority(thread: NtHandle, to: i32) -> NtStatus {
    let words = [thread.as_u64(), (to as u32).into(), 0, 0];
    asks(NtServiceId::SetsThreadPriority, words).0
}
/// `CreateIoCompletionPort` without a file.
#[no_mangle]
unsafe extern "system" fn carrick_make_port(to: *mut NtHandle) -> NtStatus {
    let (status, [handle, _]) = asks(NtServiceId::MakesPort, [0; 4]);
    if status == NtStatus::STATUS_SUCCESS {
        // SAFETY: as above.
        unsafe { to.write(NtHandle::from_raw(handle)) }
    }
    status
}
/// `CreatePipe`: how many bytes may be left to read as a write ends, or 0. `to` gets the handle for reading, and then the one for writing.
#[no_mangle]
unsafe extern "system" fn carrick_make_pipe(size: u32, to: *mut [NtHandle; 2]) -> NtStatus {
    let (status, handles) = asks(NtServiceId::MakesPipe, [size.into(), 0, 0, 0]);
    if status == NtStatus::STATUS_SUCCESS {
        // SAFETY: as above.
        unsafe { to.write(handles.map(NtHandle::from_raw)) }
    }
    status
}
/// `GetQueuedCompletionStatusEx`. If some have come, `to` says how many.
#[no_mangle]
unsafe extern "system" fn carrick_take_packets(
    port: NtHandle,
    entries: *mut OverlappedEntry,
    room: u32,
    milliseconds: u32,
    to: *mut u32,
) -> NtStatus {
    let words = [
        port.as_u64(),
        entries as u64,
        room.into(),
        milliseconds.into(),
    ];
    let (status, [count, _]) = asks(NtServiceId::TakesPackets, words);
    if status == NtStatus::STATUS_SUCCESS {
        // SAFETY: as above.
        unsafe { to.write(count as u32) }
    }
    status
}
/// The sleep of a thread that wants a critical section or a small lock: for as long as so many bytes there are what they were. It may come back for no reason.
///
/// **If the program is ending, this thread is the last one, and nobody will ever give the lock back.** So the program ends here, and keeps the code that it has
/// (`section_waits-ends.json`, `left_behind-lock.json`). "EnterCriticalSection function" says the same: such a call ends the process at once.
///
/// Bare: what was there, and a count of bytes.
#[no_mangle]
pub(crate) extern "system" fn carrick_waits_for_lock(address: GuestVa, was: u64, len: u32) {
    const FOR_EVER: u64 = u32::MAX as u64;
    let (_, [_, is_ending]) = asks(NtServiceId::TellsFilter, [0; 4]);
    if is_ending != 0 {
        crate::exceptions::ends(0)
    }
    let _ = asks(
        NtServiceId::WatchesValue,
        [address.as_u64(), was, len.into(), FOR_EVER],
    );
}
