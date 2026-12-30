//! Programs of Windows and of Linux in one machine. Neither kind notices the other.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[macro_use]
mod ours;
use carrick::{End, Error, How, LaunchSpec, Machine, Running, StartError, Stdio};
use carrick_arch::PAGE;
use carrick_elf::{
    Address, FileHeader, FileKind, FileOffset, Ident, Machine as Cpu, Segment, SegmentFlags,
    SegmentKind,
};
use carrick_ladder::{
    programs::{ASKS, NOTHING},
    run::{launch, launch_file, until, within},
};
use carrick_nt_abi::NtStatus;
use carrick_wire::Writer;
use common::*;
use ours::*;
use std::{
    io::Read,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
    thread::{self, JoinHandle},
};

/// Where a Linux program of ours has its pages that begin as zeros.
const ZEROS: u64 = 0x1000_0000;
/// A Linux program with this code, and with so many pages of zeros: elf(5). They come in two parts, because Linux refuses a single one
/// that is larger than the machine's memory.
fn linux_program(code: &[u8], zeros_pages: usize) -> LaunchSpec {
    const AT: Address = Address(0x40_0000);
    let part = |flags, offset: usize, address, file_len: usize, memory_len: usize| Segment {
        kind: SegmentKind::LOAD,
        flags,
        offset: FileOffset(offset as u64),
        address,
        physical: address,
        file_len: file_len as u64,
        memory_len: memory_len as u64,
        align: PAGE as u64,
    };
    let both = |one: SegmentFlags, other: SegmentFlags| SegmentFlags(one.0 | other.0);
    let runs = both(SegmentFlags::READ, SegmentFlags::EXECUTE);
    let zeros = |from: usize, pages: usize| {
        let at = Address(ZEROS + (from * PAGE) as u64);
        let writes = both(SegmentFlags::READ, SegmentFlags::WRITE);
        part(writes, 0, at, 0, pages * PAGE)
    };
    let half = zeros_pages / 2;
    let segments = [
        part(runs, PAGE, AT, code.len(), code.len()),
        zeros(0, half),
        zeros(half, half),
    ];
    let header = FileHeader {
        ident: Ident::ELF64,
        kind: FileKind::FIXED,
        machine: Cpu::X86_64,
        version: 1,
        entry: AT,
        segments: FileOffset(size_of::<FileHeader>() as u64),
        sections: FileOffset(0),
        flags: 0,
        own_len: size_of::<FileHeader>() as u16,
        segment_len: size_of::<Segment>() as u16,
        segment_count: segments.len() as u16,
        section_len: 0,
        section_count: 0,
        section_names: 0,
    };
    let mut file = vec![0; PAGE];
    let mut to = Writer::new(&mut file);
    to.put(&header).expect("room for a header");
    for segment in &segments {
        to.put(segment).expect("room for each")
    }
    file.extend(code);
    launch_file(file, "ours", &[])
}

// Both look again and again whether what is behind their thread pointer is still theirs. After a while each writes one byte, and
// goes on. Between two bytes it computes and calls nobody. If somebody has changed its pointer, it ends with 1.
code!(
    looks_again,
    "mov rbx, rcx",
    "sub rsp, 0x68",
    "mov qword ptr [rsp + 0x38], 1",
    "2: mov ebp, 200000",
    "3: mov rax, gs:[0x30]",
    "cmp rax, rbx",
    "jne 4f",
    "dec ebp",
    "jnz 3b",
    "lea rax, [rsp + 0x50]",
    "mov [rsp + 0x28], rax",
    "mov [rsp + 0x30], rbx",
    "mov qword ptr [rsp + 0x40], 0",
    "mov qword ptr [rsp + 0x48], 0",
    "mov r10d, 8",
    "xor edx, edx",
    "xor r8d, r8d",
    "xor r9d, r9d",
    "mov eax, 2",
    "syscall",
    "test eax, eax",
    "jz 2b",
    "4: mov r10, -1",
    "mov edx, 1",
    "mov eax, 1",
    "syscall",
    "ud2",
);
// arch_prctl(2): 0x1002 is `ARCH_SET_FS`.
code!(
    looks_again_on_linux,
    "sub rsp, 64",
    "mov [rsp], rsp",
    "mov rbx, rsp",
    "mov edi, 0x1002",
    "mov rsi, rsp",
    "mov eax, 158",
    "syscall",
    "2: mov ebp, 200000",
    "3: mov rax, fs:[0]",
    "cmp rax, rbx",
    "jne 4f",
    "dec ebp",
    "jnz 3b",
    "mov edi, 1",
    "mov rsi, rbx",
    "mov edx, 1",
    "mov eax, 1",
    "syscall",
    "cmp rax, 1",
    "je 2b",
    "4: mov edi, 1",
    "mov eax, 231",
    "syscall",
    "ud2",
);

/// A program that goes on for ever, and says so with each byte that it writes.
struct Worker {
    who: &'static str,
    running: Running,
    said: Arc<AtomicU64>,
    hears: JoinHandle<()>,
}
impl Worker {
    fn new(machine: &Machine, who: &'static str, what: LaunchSpec) -> Worker {
        let what = LaunchSpec {
            stdout: Stdio::Piped,
            ..what
        };
        let mut running = machine.run(what).expect("it starts");
        let mut from = running.take_stdout().expect("its output");
        let said = Arc::new(AtomicU64::new(0));
        let hears = thread::spawn({
            let said = said.clone();
            move || {
                let mut some = [0; 4096];
                loop {
                    let n = from.read(&mut some).expect("a pipe");
                    said.fetch_add(n as u64, Relaxed);
                    if n == 0 {
                        break;
                    }
                }
            }
        });
        Worker {
            who,
            running,
            said,
            hears,
        }
    }
    fn windows(machine: &Machine, who: &'static str, thread: u64) -> Worker {
        Worker::new(machine, who, program(looks_again(), thread, thread, &[]))
    }
    fn linux(machine: &Machine) -> Worker {
        let what = linux_program(looks_again_on_linux(), 2);
        Worker::new(machine, "the Linux program", what)
    }
    fn said(&self) -> u64 {
        self.said.load(Relaxed)
    }
    /// Until it has said something new.
    fn goes_on(&self, machine: &Machine) {
        let before = self.said();
        let new = || self.said() > before;
        if let Err(why) = until(machine, within(LIMIT.time() / 2), new) {
            panic!("{} doesn't go on: {why}", self.who)
        }
    }
    /// It never ends by itself, so what ends it now was us, or something is wrong.
    fn still_ran(self) {
        self.running
            .kill(ANSWERS.time())
            .expect("the machine is there");
        let end = self.running.wait().expect("the machine is there");
        assert_eq!(end, KILLED, "{} had ended by itself", self.who);
        self.hears.join().expect("it only reads");
    }
}
const KILLED: End = End {
    how: How::Killed,
    code: 0,
};

/// One CPU for three programs that compute, and nobody has a time slice. So whoever runs is interrupted by us, in the middle of its
/// loop, and the next one runs: a program that starts and is killed takes the CPU away twice. We do that until each of the three has
/// gone on, again and again.
#[test]
fn each_keeps_its_thread_pointer() {
    alone(|| {
        let machine = machine(1);
        let all = [
            Worker::windows(&machine, "the first", THREAD),
            Worker::windows(&machine, "the second", THREAD + 0x10_0000),
            Worker::linux(&machine),
        ];
        for _ in 0..50 {
            let before = all.each_ref().map(Worker::said);
            let total_said = || all.iter().map(Worker::said).sum::<u64>();
            let gone_on = || {
                all.iter()
                    .zip(before)
                    .all(|(one, before)| one.said() > before)
            };
            let any_ended = || all.iter().any(|one| one.hears.is_finished());
            let mut last_total = total_said();
            let on = until(&machine, within(LIMIT.time() / 2), || {
                if gone_on() || any_ended() {
                    return true;
                }
                // Let the current worker finish a loop and write a byte before preempting it,
                // rather than flooding the single CPU with back-to-back launches that starve it.
                let now = total_said();
                if now > last_total {
                    let other = machine.run(launch(&NOTHING, &[])).expect("it starts");
                    other.kill(ANSWERS.time()).expect("the machine is there");
                    match other.wait() {
                        Ok(_) | Err(Error::NotStarted(StartError::Killed)) => {}
                        Err(why) => panic!("the machine is there: {why:?}"),
                    }
                    last_total = total_said();
                }
                gone_on() || any_ended()
            });
            on.expect("each has its turn");
        }
        all.into_iter().for_each(Worker::still_ran);
        nothing_is_left(machine);
    })
}

// How a program can end, in both kinds. What takes all memory writes something to each page: one that is still all zeros goes back to the
// kernel when little is left.
code!(touches, "2: mov [rcx], rcx", "add rcx, 0x1000", "jmp 2b");
code!(
    touches_on_linux,
    "mov ecx, 0x10000000",
    "2: mov [rcx], rcx",
    "add rcx, 0x1000",
    "jmp 2b"
);
code!(faults, "xor eax, eax", "mov eax, [rax]");
code!(waits, "2: jmp 2b");
/// Pages. More than the machine has, and half of it is less.
const TOO_MUCH: usize = (200 << 20) / PAGE;

/// It is killed as soon as it has begun, faults, or takes all the memory that there is. Meanwhile the others work on.
#[test]
fn one_dies_the_other_goes_on() {
    alone(|| {
        let machine = machine(2);
        let linux = Worker::linux(&machine);
        let windows = Worker::windows(&machine, "the Windows program", THREAD);
        let violation = NtStatus::STATUS_ACCESS_VIOLATION.as_u32();
        const SIGSEGV: u32 = 11;
        let no_memory = End {
            how: How::OutOfMemory,
            code: 0,
        };
        let faulted = |code| End {
            how: How::Faulted,
            code,
        };
        for (who, what, end) in [
            ("killed", program(waits(), DATA, THREAD, &[]), KILLED),
            ("killed, on Linux", linux_program(waits(), 2), KILLED),
            (
                "a fault",
                program(faults(), DATA, THREAD, &[]),
                faulted(violation),
            ),
            (
                "a fault, on Linux",
                linux_program(faults(), 2),
                faulted(SIGSEGV),
            ),
            (
                "no memory",
                program_of(touches(), DATA, THREAD, &[], TOO_MUCH),
                no_memory,
            ),
            (
                "no memory, on Linux",
                linux_program(touches_on_linux(), TOO_MUCH),
                no_memory,
            ),
        ] {
            let running = machine.run(what).expect(who);
            running.loaded().expect(who);
            if end == KILLED {
                running.kill(ANSWERS.time()).expect("the machine is there")
            }
            let its = running.wait().expect("the machine is there");
            assert_eq!(its, end, "{who}");
            linux.goes_on(&machine);
            windows.goes_on(&machine);
        }
        linux.still_ran();
        windows.still_ran();
        nothing_is_left(machine);
    })
}

/// kill(2) with signal 0 says whether there is somebody: 0, or ESRCH.
#[test]
fn a_linux_program_cant_reach_it() {
    alone(|| {
        let machine = machine(2);
        let (before, _unread) = waits_for_a_reader(&machine);
        let windows = Worker::windows(&machine, "the Windows program", THREAD);
        windows.goes_on(&machine);
        // Itself, its group, every number near its own, and everybody.
        let whom = [1, 0].into_iter().chain(2..100).chain([u64::MAX]);
        let asks: Vec<_> = whom.map(|whom| format!("call:3e,{whom:x},0")).collect();
        let asks: Vec<_> = asks.iter().map(String::as_str).collect();
        let output = run(&machine, launch(&ASKS, &asks));
        let says = String::from_utf8(output.stderr.bytes).expect("numbers");
        let nobody = "-3\n".repeat(asks.len() - 2);
        assert_eq!(says, format!("0\n0\n{nobody}"), "somebody else is there");
        before.kill(ANSWERS.time()).expect("the machine is there");
        assert_eq!(before.wait().expect("the machine is there"), KILLED);
        windows.still_ran();
        nothing_is_left(machine);
    })
}

/// Some compute and some wait. Nobody waits for ever, and nothing is left of them.
#[test]
fn stopping_ends_both() {
    alone(|| {
        let machine = machine(2);
        let (waiting, _unread) = waits_for_a_reader(&machine);
        let linux = Worker::linux(&machine);
        let windows = Worker::windows(&machine, "the Windows program", THREAD);
        linux.goes_on(&machine);
        windows.goes_on(&machine);
        nothing_is_left(machine);
        for running in [&waiting, &linux.running, &windows.running] {
            assert_eq!(running.wait().expect("it was killed"), KILLED);
        }
        linux.hears.join().expect("it only reads");
        windows.hears.join().expect("it only reads");
    })
}
