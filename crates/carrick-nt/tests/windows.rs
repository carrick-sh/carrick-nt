//! Our programs do on carrick what real Windows recorded. No file of Microsoft's has a part in that: `ntdll` and `kernel32` are ours.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
use carrick::{How, LaunchSpec, Machine, Stdio};
use carrick_conformance_nt::{
    comparator::{ExecutionObservation, ReceiptComparator},
    programs::{
        ADAPTERS, ADDRESS_RULES, ADDRESS_WAITS, CALLS_FIRST, CAUGHT_ENDS, CHILD_ENDS, CHILD_LISTS,
        CHILD_RULES, COMPLETION_PORT, CONDITION_WAITS, DELETE_RULES, ECHO_CMDLINE_ENV, END_ASKS,
        END_BREAKS, END_EDGES, ENDS_BELOW, ENVIRONMENT_RULES, EXCEPTIONS, FAULTS, FILE_OPENS,
        FIRST_CALLS, HANDLER_EDGES, HANDLER_ENDS, HANDLER_LOOKS, HANDLER_RULES, HEAP_RULES,
        HELLO_CONSOLE, HOST_NAMES, Kept, LAST_WORDS, LATE_WAKES, LEFT_BEHIND, LEFT_TO_RUN,
        LEFT_TWICE, LIBRARY_NAMES, LIST_FAILS, LOCAL_BLOCKS, MEMORY_LIMITS, MEMORY_PAGES,
        MORE_ANSWERS, MUTEX_EDGES, NAMED_PIPES, NAMED_PIPES_MORE, NODE_AGAIN, NODE_CPUS, NODE_MORE,
        NODE_NAMES, NODE_PIPES, NODE_PRINTS, NODE_READS, NODE_REGISTRY, NODE_SMALL, NODE_SPENDS,
        NULL_DEVICE, ODD_UNWINDS, ONE_AT_A_TIME, OWN_CODE, PIPE_EDGES, PIPE_HANDLES,
        PIPE_OPERATIONS, PIPE_RULES, PIPES_AND_WORDS, READS_IN_LINE, RENAME_RULES, RETURNS,
        RUNTIME_CALLS, RUST_ASKS, RUST_NAMES, SECTION_WAITS, SLOT_ENDS, SLOT_EXITS, SLOT_FREES,
        SLOT_LEAVES, SLOT_OTHERS, SLOT_SETS, SMALL_ANSWERS, SOCKET_OPTIONS, START_INFO,
        START_STATE, STEP_EDGES, TEXT_FLAGS, TEXT_RULES, THREAD_RULES, THREAD_STOPS, TIMER_RULES,
        TLS_RULES, UNWINDING, WAITS_CALLED, WHAT_FOLLOWS, WIDE_EXIT, WINSOCK_START, WRITE_EDGES,
        WRITE_PARTIAL, WRITE_RULES, WRITE_TO_PIPES, root,
    },
    receipt::OracleReceipt,
};
use carrick_nt::{Folder, IfMissing, Parameters, Program, Room};
use common::*;
use std::io::Read;

fn recorded(name: &str) -> OracleReceipt {
    let file = root().join("tests/oracle/receipts").join(name);
    OracleReceipt::from_file(file.with_extension("json")).expect("what Windows did")
}
/// Lines that `docs/windows.md` names: what our kernel says, and what Windows recorded.
const DIFFERENT_ON_PURPOSE: [[&str; 2]; 20] = [
    // Windows' own libraries have left something there, before the thread's first step.
    [
        "  it begins with the last error 0x0\r\n",
        "  it begins with the last error 0x32\r\n",
    ],
    // Null is no handle here either. For Windows it may be the console of whoever started the program.
    [
        "the console mode of null: 0 error 6 mode 0xa1\r\n",
        "the console mode of null: 1 error 212 mode 0x7\r\n",
    ],
    // Our kernel doesn't give a program the debug registers.
    [
        "  told after: dr0 is ours: false dr6 0x0 dr7 0x0\r\n",
        "  told after: dr0 is ours: true dr6 0xffff0ff0 dr7 0x401\r\n",
    ],
    // The CPU has nothing in these registers here.
    [
        "the data segments: ds 0x0 es 0x0 fs 0x0 gs 0x0\r\n",
        "the data segments: ds 0x2b es 0x2b fs 0x53 gs 0x2b\r\n",
    ],
    [
        "  segments: cs 0x33 ss 0x2b ds 0x0 gs 0x0\r\n",
        "  segments: cs 0x33 ss 0x2b ds 0x2b gs 0x2b\r\n",
    ],
    // All of a stack is there from the beginning.
    [
        "  its lowest page: state 0x1000 protect 0x4\r\n",
        "  its lowest page: state 0x2000 protect 0x0\r\n",
    ],
    // `kernel32` jumps to a function of `ntdll` that has another name.
    [
        "a function that lives in ntdll: two addresses\r\n",
        "a function that lives in ntdll: the same address\r\n",
    ],
    // These libraries and functions aren't written yet.
    [
        "powrprof.dll: is there: false, error 0x7e\r\n",
        "powrprof.dll: is there: true, error 0x0\r\n",
    ],
    // Windows loads the library for the first call. Ours is there, and leaves the last error alone.
    [
        "version 2.2: 0 error 777, version 0x0202 highest 0x0202\r\n",
        "version 2.2: 0 error 0, version 0x0202 highest 0x0202\r\n",
    ],
    [
        "no place for the answer: 10014 error 777\r\n",
        "no place for the answer: 10014 error 0\r\n",
    ],
    [
        "NtCreateWaitCompletionPacket: found: false\r\nNtAssociateWaitCompletionPacket: found: false\r\n",
        "NtCreateWaitCompletionPacket: found: true\r\nNtAssociateWaitCompletionPacket: found: true\r\n",
    ],
    [
        "NtCancelWaitCompletionPacket: found: false\r\n",
        "NtCancelWaitCompletionPacket: found: true\r\n",
    ],
    // All of our libraries are there from the beginning.
    [
        "bcryptprimitives.dll by its whole path: is there: true error 777\r\n",
        "bcryptprimitives.dll by its whole path: is there: false error 126\r\n",
    ],
    // Nobody can make, change or delete a file. So each has the mark of one that is only for reading, and no other.
    [
        "make a file: there false, error 80\r\nread what is open for writing: 0 error 6 ",
        "make a file: there true, error 0\r\nread what is open for writing: 0 error 5 ",
    ],
    [
        "  its attributes: 0x1 error 777, and with more 1 error 777 attributes 0x1 length 12\r\n",
        "  its attributes: 0x20 error 777, and with more 1 error 777 attributes 0x20 length 12\r\n",
    ],
    [
        "  all of it: 1 error 777 attributes 0x1 length 12 ",
        "  all of it: 1 error 777 attributes 0x20 length 12 ",
    ],
    [
        "  basic: 1 attributes 0x1, ",
        "  basic: 1 attributes 0x20, ",
    ],
    [
        "  tag: 1 attributes 0x1 tag 0x0\r\n",
        "  tag: 1 attributes 0x20 tag 0x0\r\n",
    ],
    ["the folder goes: 0\r\n", "the folder goes: 1\r\n"],
    // The drive is a folder like others.
    [
        "the drive: 0x10 error 777, and with more 1 error 777 attributes 0x10 length 0\r\n",
        "the drive: 0x16 error 777, and with more 1 error 777 attributes 0x16 length 4096\r\n",
    ],
];
/// Our line, and the recorded one, in the order in which the program writes them. `docs/windows.md` has the reason for each.
type Exceptions = &'static [[&'static str; 2]];
/// Two threads that never set their last error, after a read that is done.
const NEW_THREADS_DIFFER: Exceptions = &[
    [
        "  2 bytes come: count 2 error 0\r\n",
        "  2 bytes come: count 2 error 50\r\n",
    ],
    [
        "  2 bytes come: count 0 error 0\r\n",
        "  2 bytes come: count 0 error 50\r\n",
    ],
];
/// Whoever writes behind a suspended writer, three times.
const SUSPENDED_WRITERS_DIFFER: Exceptions = &[
    [
        "  all may be read: 10000 came, 10000 of the first writer's, and the writer changes 0 times\r\n    the second writer: it still waits\r\n",
        "  all may be read: 20000 came, 10000 of the first writer's, and the writer changes 1 times\r\n    the second writer: 1 error 777 count 10000\r\n",
    ],
    [
        "  all may be read: 10000 came, 10000 of the first writer's, and the writer changes 0 times\r\n    the second writer: it still waits\r\n",
        "  all may be read: 20000 came, 10000 of the first writer's, and the writer changes 1 times\r\n    the second writer: 1 error 777 count 10000\r\n",
    ],
    [
        "  all may be read: 10000 came, 10000 of the first writer's, and the writer changes 0 times\r\n    the second writer: it still waits\r\n",
        "  all may be read: 10050 came, 10000 of the first writer's, and the writer changes 1 times\r\n    the second writer: 1 error 777 count 50\r\n",
    ],
];
/// Three rare names, a folder that isn't there, and what can be asked of the device by its name or a handle.
const NUL_DIFFERS: Exceptions = &[
    [
        "NUL:: there false error 123 kind 0\r\n",
        "NUL:: there true error 0 kind 2\r\n",
    ],
    [
        "  its whole path: error 777 `C:\\NUL:` true\r\n",
        "  its whole path: error 777 `\\\\.\\NUL` true\r\n",
    ],
    [
        "  its attributes: 0xffffffff error 123\r\n",
        "  its attributes: 0x20 error 777\r\n",
    ],
    [
        "NUL and a space: there false error 2 kind 0\r\n",
        "NUL and a space: there true error 0 kind 2\r\n",
    ],
    [
        "  its whole path: error 777 `` false\r\n",
        "  its whole path: error 777 `\\\\.\\NUL` true\r\n",
    ],
    [
        "  its attributes: 0xffffffff error 2\r\n",
        "  its attributes: 0x20 error 777\r\n",
    ],
    [
        "\\\\?\\NUL: there false error 3 kind 0\r\n",
        "\\\\?\\NUL: there true error 0 kind 2\r\n",
    ],
    [
        "  its attributes: 0xffffffff error 3\r\n",
        "  its attributes: 0xffffffff error 87\r\n",
    ],
    [
        "C:\\nobody\\NUL: there true error 0 kind 2\r\n",
        "C:\\nobody\\NUL: there false error 3 kind 0\r\n",
    ],
    [
        "  its attributes: 0x20 error 777\r\n",
        "  its attributes: 0xffffffff error 3\r\n",
    ],
    [
        "  to 100: 0 error 6 now -77\r\n",
        "  to 100: 1 error 777 now 100\r\n",
    ],
    [
        "  7 further: 0 error 6 now -77\r\n",
        "  7 further: 1 error 777 now 107\r\n",
    ],
    [
        "  the end: 0 error 6 now -77\r\n",
        "  the end: 1 error 777 now 0\r\n",
    ],
    [
        "  before the beginning: 0 error 6 now -77\r\n",
        "  before the beginning: 0 error 131 now -77\r\n",
    ],
    ["  its size: 0 error 6\r\n", "  its size: 1 error 777\r\n"],
    ["    -77\r\n", "    0\r\n"],
    ["  about it: 0 error 6\r\n", "  about it: 0 error 1\r\n"],
    ["  more: 0 error 6\r\n", "  more: 1 error 777\r\n"],
    [
        "    end 0 links 0 folder 0\r\n",
        "    end 0 links 1 folder 0\r\n",
    ],
    ["delete it: 0 error 2\r\n", "delete it: 0 error 5\r\n"],
];
/// Functions of `ntdll` that nobody has written, two that Windows has in both libraries, and sockets.
const STARTS_DIFFER: Exceptions = &[
    [
        "NtDeviceIoControlFile, no file: 0xc0000002 ",
        "NtDeviceIoControlFile, no file: 0xc0000008 ",
    ],
    [
        "NtQueryInformationProcess, no process, no class: 0xc0000002 ",
        "NtQueryInformationProcess, no process, no class: 0xc0000003 ",
    ],
    [
        "VerSetConditionMask: ntdll true kernel32 false the same place false\r\n",
        "VerSetConditionMask: ntdll true kernel32 true the same place true\r\n",
    ],
    [
        "RtlUnwindEx: ntdll false kernel32 true the same place false\r\n",
        "RtlUnwindEx: ntdll true kernel32 true the same place true\r\n",
    ],
];
/// Names that are long or odd, and a wait for all of several objects.
const MUTEXES_DIFFER: Exceptions = &[
    [
        "  with Global before it: there true error 0\r\n",
        "  with Global before it: there true error 183\r\n",
    ],
    [
        "  an event with this name: there false error 1\r\n",
        "  an event with this name: there false error 6\r\n",
    ],
    [
        "only Local: there true error 0\r\n",
        "only Local: there false error 6\r\n",
    ],
    [
        "a backslash first: there false error 3\r\n",
        "a backslash first: there false error 161\r\n",
    ],
    [
        "  of 260: there false error 206\r\n",
        "  of 260: there true error 0\r\n",
    ],
    [
        "  of 261: there false error 206\r\n",
        "  of 261: there true error 0\r\n",
    ],
    [
        "  of 1000: there false error 206\r\n",
        "  of 1000: there true error 0\r\n",
    ],
    [
        "  of 32700: there false error 206\r\n",
        "  of 32700: there true error 0\r\n",
    ],
    [
        "  of 32767: there false error 206\r\n",
        "  of 32767: there true error 0\r\n",
    ],
    [
        "  of 40000: there false error 206\r\n",
        "  of 40000: there true error 0\r\n",
    ],
    [
        "Local, a backslash and 259 letters: there false error 206\r\n",
        "Local, a backslash and 259 letters: there true error 0\r\n",
    ],
    [
        "  and 260: there false error 206\r\n",
        "  and 260: there true error 0\r\n",
    ],
    [
        "  of 260: there false error 206\r\n",
        "  of 260: there true error 0\r\n",
    ],
    [
        "  of 300: there false error 206\r\n",
        "  of 300: there true error 0\r\n",
    ],
    [
        "  both, and the event isn't ready: 0xffffffff error 1\r\n",
        "  both, and the event isn't ready: 0x102 error 777\r\n",
    ],
    [
        "  both, and the event is ready: 0xffffffff error 1\r\n",
        "  both, and the event is ready: 0x80 error 777\r\n",
    ],
    [
        "  both once more: 0xffffffff error 1\r\n",
        "  both once more: 0x0 error 777\r\n",
    ],
    [
        "  let it go: 0 error 288\r\n",
        "  let it go: 1 error 777\r\n",
    ],
    [
        "  and again: 0 error 288\r\n",
        "  and again: 1 error 777\r\n",
    ],
    [
        "  both of them: 0xffffffff error 1\r\n",
        "  both of them: 0x80 error 777\r\n",
    ],
    [
        "  both once more: 0xffffffff error 1\r\n",
        "  both once more: 0x0 error 777\r\n",
    ],
    [
        "  both, and only the second was left: 0xffffffff error 1\r\n",
        "  both, and only the second was left: 0x80 error 777\r\n",
    ],
    [
        "  both of them: 0xffffffff error 1\r\n",
        "  both of them: 0xffffffff error 87\r\n",
    ],
];
/// Registers that nobody may count on, and how much of the stack we use before a handler begins.
const HANDLERS_DIFFER: Exceptions = &[
    [
        "    rbx another, r10 the program's, xmm6 another, xmm0 the program's\r\n",
        "    rbx another, r10 another, xmm6 another, xmm0 another\r\n",
    ],
    [
        "    rbx another, r10 the first handler's, xmm6 another, xmm0 the first handler's\r\n",
        "    rbx another, r10 another, xmm6 another, xmm0 another\r\n",
    ],
    [
        "    rbx another, r10 the first handler's, xmm6 another, xmm0 the first handler's\r\n",
        "    rbx another, r10 another, xmm6 another, xmm0 another\r\n",
    ],
    [
        "    rbx another, r10 the program's, xmm6 another, xmm0 the program's\r\n",
        "    rbx another, r10 another, xmm6 another, xmm0 another\r\n",
    ],
    [
        "    rbx the program's, r10 the program's, xmm6 the program's, xmm0 the program's\r\n",
        "    rbx another, r10 another, xmm6 the program's, xmm0 another\r\n",
    ],
    [
        "    rbx the program's, r10 the program's, xmm6 the program's, xmm0 the program's\r\n",
        "    rbx another, r10 another, xmm6 the program's, xmm0 another\r\n",
    ],
    [
        "    rbx another, r10 the program's, xmm6 another, xmm0 the program's\r\n",
        "    rbx another, r10 another, xmm6 another, xmm0 another\r\n",
    ],
    [
        "    rbx the program's, r10 the program's, xmm6 the program's, xmm0 the program's\r\n",
        "    rbx another, r10 another, xmm6 the program's, xmm0 another\r\n",
    ],
    [
        "    rbx another, r10 the first handler's, xmm6 another, xmm0 the first handler's\r\n",
        "    rbx another, r10 another, xmm6 another, xmm0 another\r\n",
    ],
    [
        "  the program has rbx the first handler's, xmm6 the first handler's\r\n",
        "  the program has rbx the program's, xmm6 the first handler's\r\n",
    ],
    [
        "a failed instruction: the first handler 4096, the frame's 8192, a continue handler 4096\r\n",
        "a failed instruction: the first handler 8192, the frame's 8192, a continue handler 8192\r\n",
    ],
    [
        "an exception that is raised: the first handler 2048, the frame's 8192, a continue handler 2048\r\n",
        "an exception that is raised: the first handler 8192, the frame's 8192, a continue handler 8192\r\n",
    ],
];
/// On Windows `LoadLibraryW` waits for a library that isn't there. Ours has nothing to wait for, and says the same sooner.
const TURNS_DIFFER: Exceptions = &[[
    "LoadLibraryW for one that isn't: in time, it works true\r\n",
    "LoadLibraryW for one that isn't: too late, it works true\r\n",
]];
/// A function ends its own thread, and Windows never gives its lock on. Ours does, as with every mutex whose owner has ended. `docs/windows.md` says why.
const A_TURN_IS_GIVEN_ON: Exceptions = &[
    [
        "the function of the next thread that begins: in time\r\n",
        "the function of the next thread that begins: too late\r\n",
    ],
    [
        "and that thread ends: in time\r\n",
        "and that thread ends: too late\r\n",
    ],
    ["the program's end is heard\r\n", "it still waits\r\n"],
];
/// What Windows wrote, with these lines as we write them. Each must be there, and behind the one before it.
fn but_for(theirs: &[u8], exceptions: Exceptions) -> Vec<u8> {
    let mut rest = std::str::from_utf8(theirs).expect("a text");
    let mut all = String::new();
    for [ours, its] in exceptions {
        let (before, after) = rest.split_once(its).expect(its);
        all.push_str(before);
        all.push_str(ours);
        rest = after
    }
    all.push_str(rest);
    all.into_bytes()
}
/// Our code, and the recorded one, which `docs/windows.md` names. Here the last thread is always the program's.
const ENDS_DIFFERENTLY: [(&str, [i32; 2]); 4] = [
    ("one_at_a_time-leaves", [5, 9]),
    ("returns", [7, 0]),
    ("thread_rules-alone", [3, 0]),
    ("thread_rules-last", [5, 0]),
];
/// Only this very line changes. If ours says something else one day, the comparison fails.
fn in_the_words_of_windows(output: Vec<u8>, ours: &str, theirs: &str) -> Vec<u8> {
    match String::from_utf8(output) {
        Ok(text) => text.replace(ours, theirs).into_bytes(),
        Err(why) => why.into_bytes(),
    }
}
/// Which of a program's questions count, by the line with which each begins. The lines that belong to it begin with two spaces.
type Counts = fn(&str) -> bool;
const ALL_OF_THEM: Counts = |_| true;
fn those_that_count(output: Vec<u8>, counts: Counts) -> Vec<u8> {
    let mut it_does = true;
    let lines = output.split_inclusive(|byte| *byte == b'\n');
    let some = lines.filter(|line| {
        if !line.starts_with(b"  ") {
            it_does = counts(&String::from_utf8_lossy(line))
        }
        it_does
    });
    some.flatten().copied().collect()
}
/// Runs it as it was recorded, and compares its output, its error output and its exit code with that.
///
/// Whether it's also the same file, `carrick-conformance-nt` checks in `the_recorded_program_is_the_one_we_keep`.
fn as_on_windows(
    machine: &Machine,
    what: &Kept,
    (program, told): (&Program, &Parameters),
    receipt: &OracleReceipt,
    how: How,
    counts: Counts,
) {
    let what_it_is = program.launch(told).expect("it can start");
    let output = run(machine, what_it_is);
    assert_eq!(output.end.how, how, "{}: {:?}", what.file, output.end);
    // The recording has a signed number, and the program 32 bits.
    let code = output.end.code.cast_signed();
    let mut stdout = output.stdout.bytes;
    for [ours, theirs] in DIFFERENT_ON_PURPOSE {
        stdout = in_the_words_of_windows(stdout, ours, theirs)
    }
    let its = receipt.decode_stdout().expect("what Windows wrote");
    let theirs = those_that_count(its.clone(), counts);
    assert_eq!(its.is_empty(), theirs.is_empty(), "nothing is compared");
    let mut receipt = receipt.clone();
    receipt.writes(&theirs);
    let ours = those_that_count(stdout, counts);
    let did = ExecutionObservation::new(code, ours, output.stderr.bytes);
    if let Err(why) = ReceiptComparator::assert_matches(&receipt, &did) {
        panic!("{} isn't as on Windows: {why}", what.file)
    }
}

/// The result of the whole trial. It prints its line and ends with 0.
#[test]
fn hello_console_does_what_windows_recorded() {
    alone(|| {
        let machine = machine(2);
        let receipt = recorded("hello_console");
        let hello = Program::new(&HELLO_CONSOLE.read()).expect("it can start");
        let told = Parameters {
            command_line: receipt.execution.command.join(" "),
            ..Parameters::default()
        };
        for _ in 0..20 {
            as_on_windows(
                &machine,
                &HELLO_CONSOLE,
                (&hello, &told),
                &receipt,
                How::Exited,
                ALL_OF_THEM,
            );
        }
        nothing_is_left(machine);
    })
}
/// It prints its command line, a character at a time, and a variable.
#[test]
fn echo_cmdline_env_does_what_windows_recorded() {
    alone(|| {
        let machine = machine(2);
        let receipt = recorded("echo_cmdline_env");
        // Docker gave the program its whole path, and this variable. The recording has both in the output only.
        let echo = Program::new(&ECHO_CMDLINE_ENV.read()).expect("it can start");
        let told = Parameters {
            command_line: r"C:\app\echo_cmdline_env.exe arg1 arg2".into(),
            environment: vec![("CARRICK_TEST".into(), "differential_witness".into())],
            ..Parameters::default()
        };
        as_on_windows(
            &machine,
            &ECHO_CMDLINE_ENV,
            (&echo, &told),
            &receipt,
            How::Exited,
            ALL_OF_THEM,
        );
        nothing_is_left(machine);
    })
}

/// How a pipe fills up, when a write is over, who reads what, and what each end hears once the other one has gone.
#[test]
fn a_pipe_goes_as_on_windows() {
    as_recorded(&PIPE_RULES, How::Exited)
}
/// Whoever closes a handle waits for the read that came by it.
#[test]
fn a_close_waits_as_on_windows() {
    as_recorded_with(&PIPE_RULES, "pipe_rules-close", How::Exited)
}

/// While a writer is suspended, the next one waits until it goes on. On Windows that one gets through as soon as all bytes of the first are read.
/// In the end the same bytes have come.
#[test]
fn a_suspended_writer_keeps_its_place() {
    let name = "pipe_rules-suspended";
    differs(&PIPE_RULES, name, ALL_OF_THEM, SUSPENDED_WRITERS_DIFFER)
}
/// Reads of too much and too little, an end that everybody has closed, and what a pipe is called. And why a program can't go to a folder. The rest of this program is about folders and
/// words, and ours are other ones.
#[test]
fn a_pipe_is_read_as_on_windows() {
    alone(|| {
        let theirs = recorded("pipes_and_words").execution.stdout_raw;
        let machine = machine(1);
        let its = run(&machine, with_a_word(&PIPES_AND_WORDS, ""));
        assert_eq!(its.end.how, How::Exited);
        let ours = String::from_utf8(its.stdout.bytes).expect("a text");
        nothing_is_left(machine);
        let about_pipes = |all: &str| {
            let (its, _) = all.split_once("  of NUL:").expect("it asks for NUL too");
            its.to_owned()
        };
        let theirs = but_for(about_pipes(&theirs).as_bytes(), NEW_THREADS_DIFFER);
        let theirs = String::from_utf8(theirs).expect("a text");
        assert_eq!(about_pipes(&ours), theirs);
        let theirs = recorded("pipes_and_words").execution.stdout_raw;
        for question in [
            "go to a folder that isn't there",
            "go to no name",
            "go to one with a bad name",
        ] {
            let of = |all: &str| {
                let mut its = all.lines().filter(|line| line.starts_with(question));
                its.next().expect("it asks that").to_owned()
            };
            assert_eq!(of(&ours), of(&theirs), "it isn't as on Windows");
        }
    })
}
/// Of a buffer whose end isn't there, nothing is written.
#[test]
fn half_a_buffer_isnt_written_as_on_windows() {
    as_recorded(&WRITE_PARTIAL, How::Exited)
}
/// A write to a pipe that nobody reads any more.
#[test]
fn a_write_to_a_pipe_goes_as_on_windows() {
    as_recorded(&WRITE_TO_PIPES, How::Exited)
}

/// A program that needs no words.
fn as_recorded(what: &'static Kept, how: How) {
    as_recorded_with(what, what.file.trim_end_matches(".exe"), how)
}
fn as_recorded_with(what: &'static Kept, name: &'static str, how: How) {
    as_recorded_in(what, name, how, &[])
}
/// With these variables.
fn as_recorded_in(
    what: &'static Kept,
    name: &'static str,
    how: How,
    variables: &'static [(&str, &str)],
) {
    as_recorded_among(what, name, how, variables, Folder::default())
}
/// And with these files.
fn as_recorded_among(
    what: &'static Kept,
    name: &'static str,
    how: How,
    variables: &'static [(&str, &str)],
    files: Folder,
) {
    in_part(what, name, how, variables, files, ALL_OF_THEM)
}
/// And only some of its questions.
fn in_part(
    what: &'static Kept,
    name: &'static str,
    how: How,
    variables: &'static [(&str, &str)],
    files: Folder,
    counts: Counts,
) {
    in_part_but_for(what, name, how, variables, files, counts, &[])
}
/// And these lines are others here.
fn in_part_but_for(
    what: &'static Kept,
    name: &'static str,
    how: How,
    variables: &'static [(&str, &str)],
    files: Folder,
    counts: Counts,
    exceptions: Exceptions,
) {
    in_part_on(1, what, (name, how), (variables, files), counts, exceptions)
}
/// On a machine with so many CPUs.
fn in_part_on(
    cpus: u32,
    what: &'static Kept,
    (name, how): (&'static str, How),
    (variables, files): (&'static [(&str, &str)], Folder),
    counts: Counts,
    exceptions: Exceptions,
) {
    alone(move || {
        let mut receipt = recorded(name);
        let its = receipt.decode_stdout().expect("what Windows wrote");
        receipt.writes(&but_for(&its, exceptions));
        for (other, [ours, theirs]) in ENDS_DIFFERENTLY {
            if name == other {
                assert_eq!(receipt.execution.exit_code, theirs);
                receipt.execution.exit_code = ours;
            }
        }
        let machine = machine(cpus);
        let program = Program::with_files(&what.read(), &files).expect("it can start");
        let told = Parameters {
            path: format!(r"C:\app\{}", what.file),
            command_line: receipt.execution.command.join(" "),
            environment: variables
                .iter()
                .map(|(name, value)| (name.to_string(), value.to_string()))
                .collect(),
            ..Parameters::default()
        };
        as_on_windows(&machine, what, (&program, &told), &receipt, how, counts);
        nothing_is_left(machine);
    })
}
#[test]
fn a_program_starts_as_on_windows() {
    as_recorded(&START_STATE, How::Exited)
}
#[test]
fn an_exit_code_is_as_wide_as_on_windows() {
    as_recorded(&WIDE_EXIT, How::Exited)
}
/// Returning 7 from the entry point gives 0 on real Windows Server 2025, after up to two and a half minutes. Here it's 7, and at once. The README
/// has more about that.
#[test]
fn an_entry_point_returns_as_on_windows() {
    as_recorded(&RETURNS, How::Exited)
}
#[test]
fn a_fault_ends_a_program_as_on_windows() {
    as_recorded(&FAULTS, How::Faulted)
}
#[test]
fn a_write_is_refused_as_on_windows() {
    as_recorded(&WRITE_EDGES, How::Exited)
}

/// Each way in which `exceptions.exe` can end. The recording has the words that it was started with.
#[test]
fn an_exception_ends_a_program_as_on_windows() {
    for (word, how) in [
        ("exceptions-fault", How::Faulted),
        ("exceptions-break", How::Faulted),
        ("exceptions-raise", How::Faulted),
        ("exceptions-filter", How::Faulted),
        ("exceptions-fastfail", How::Faulted),
        ("exceptions-terminate", How::Exited),
    ] {
        as_recorded_with(&EXCEPTIONS, word, how)
    }
}
/// What a program hears of each kind of fault, whom it can ask, and how it goes on.
#[test]
fn a_program_handles_exceptions_as_on_windows() {
    as_recorded(&EXCEPTIONS, How::Exited)
}
/// One step up from a frame, both passes, and exceptions inside a handler.
#[test]
fn a_program_leaves_its_frames_as_on_windows() {
    as_recorded(&UNWINDING, How::Exited)
}
/// A frame's handler writes down how far it has come, and an exception comes out of what it does then. When the frame is left once more, the handler
/// finds its word again.
#[test]
fn a_frame_that_is_left_twice_goes_on_as_on_windows() {
    as_recorded(&LEFT_TWICE, How::Exited)
}
/// An unwind calls a function before the frames go. That one says where the program goes on, and an exception may come out of it.
#[test]
fn an_unwind_calls_a_function_first_as_on_windows() {
    as_recorded(&CALLS_FIRST, How::Exited)
}
/// A list that changes while it's asked, registers that a handler changes, and which of them count.
#[test]
fn handlers_have_the_rules_of_windows() {
    as_recorded(&HANDLER_RULES, How::Exited)
}
/// The ways in which `handler_rules.exe` can end: an exception that is final, answers that no handler should give, and stacks without a way up.
#[test]
fn a_handlers_answer_ends_a_program_as_on_windows() {
    for (word, how) in [
        ("handler_rules-final-list", How::Exited),
        ("handler_rules-final-list-always", How::Exited),
        ("handler_rules-final-frame-always", How::Faulted),
        ("handler_rules-final-filter", How::Faulted),
        ("handler_rules-final-filter-always", How::Faulted),
        ("handler_rules-answers-2", How::Faulted),
        ("handler_rules-answers-3", How::Faulted),
        ("handler_rules-answers-4", How::Faulted),
        ("handler_rules-answers-minus-1", How::Faulted),
        ("handler_rules-outside", How::Faulted),
        ("handler_rules-odd", How::Faulted),
        ("handler_rules-segments", How::Exited),
    ] {
        as_recorded_with(&HANDLER_RULES, word, how)
    }
}
/// What a handler begins with, handlers that raise an exception themselves, answers that can't be, and places where no program can go on.
#[test]
fn handlers_have_the_edges_of_windows() {
    for (word, how) in [
        ("handler_edges", How::Exited),
        ("handler_edges-list-raises", How::Exited),
        ("handler_edges-mxcsr", How::Exited),
        ("handler_edges-no-stack", How::Faulted),
        ("handler_edges-filter-raises", How::Faulted),
        ("handler_edges-instead", How::Faulted),
        ("handler_edges-lands-nowhere", How::Faulted),
        ("handler_edges-left-0", How::Faulted),
        ("handler_edges-left-2", How::Faulted),
        ("handler_edges-left-3", How::Exited),
        ("handler_edges-left-4", How::Faulted),
        // Nobody takes the second exception, and each frame hears of the end.
        ("handler_edges-nowhere", How::Faulted),
    ] {
        as_recorded_with(&HANDLER_EDGES, word, how)
    }
}
/// How a thread begins and ends, how long its stack is, and its slots for thread-local data.
#[test]
fn threads_have_the_rules_of_windows() {
    as_recorded(&THREAD_RULES, How::Exited)
}
/// The first thread ends alone, before another one, or while another one ends the process.
#[test]
fn the_last_thread_ends_a_program_as_on_windows() {
    for word in [
        "thread_rules-alone",
        "thread_rules-last",
        "thread_rules-other-exits",
    ] {
        as_recorded_with(&THREAD_RULES, word, How::Exited)
    }
}
/// When a timer comes, how often, and who takes it.
#[test]
fn timers_come_as_on_windows() {
    as_recorded(&TIMER_RULES, How::Exited)
}
/// What a Go program asks before its first line: its CPUs, its output, its handles and so on.
#[test]
fn small_questions_have_the_answers_of_windows() {
    as_recorded(&SMALL_ANSWERS, How::Exited)
}
/// Packets, their order, a time limit, and what each mistake is called.
#[test]
fn a_completion_port_has_the_rules_of_windows() {
    as_recorded(&COMPLETION_PORT, How::Exited)
}
/// Suspending a thread, a look at a part of its registers, and a change of some. Its run with `wait` isn't here, because it only hopes that a
/// thread is in its wait after 200 ms. `stops/tests.rs` in `carrick-guest-nt` makes sure of that.
#[test]
fn a_thread_is_stopped_and_moved_as_on_windows() {
    as_recorded(&THREAD_STOPS, How::Exited)
}
/// Whoever changes a thread's registers doesn't touch the upper halves of its vector registers. This needs a CPU with AVX, as the recording
/// did, and says so on another one.
#[test]
fn the_upper_halves_stay_as_on_windows() {
    as_recorded_with(&THREAD_STOPS, "thread_stops-vectors", How::Exited)
}
/// Regions, their pages, what each protection allows, guard pages, and what `VirtualQuery` says of a stack and of a program's file.
#[test]
fn memory_has_the_rules_of_windows() {
    as_recorded(&MEMORY_PAGES, How::Exited)
}
/// What a Go program asks beside all that: its whole environment, a line for a console, the flags for reports, what the CPU can do, a thread's
/// priority, which Windows it is, and libraries by their paths.
#[test]
fn a_go_program_has_the_answers_of_windows() {
    as_recorded_in(
        &MORE_ANSWERS,
        "more_answers",
        How::Exited,
        // The recording says only that there are some, and that each is found by its name.
        &[("ONE", "1"), ("TWO", "a=b")],
    )
}
/// Which names an environment can have, how a program asks for one with too little room, and in which order they are. Its last question is about
/// no name at all, and that ends it.
#[test]
fn an_environment_has_the_rules_of_windows() {
    as_recorded(&ENVIRONMENT_RULES, How::Faulted)
}
/// Nobody is asked, neither a handler nor the filter.
#[test]
fn nobody_stops_a_program_that_fails_fast() {
    for word in ["more_answers-fail-fast", "more_answers-fail-fast-record"] {
        as_recorded_with(&MORE_ANSWERS, word, How::Faulted)
    }
}
/// How a program finds libraries and functions, what each mistake is called, and random bytes.
#[test]
fn libraries_have_the_names_of_windows() {
    as_recorded(&LIBRARY_NAMES, How::Exited)
}
/// How long a block is, where it lies, how it changes, and the last error after each call.
#[test]
fn a_heap_has_the_rules_of_windows() {
    as_recorded(&HEAP_RULES, How::Exited)
}
/// What a thread's own data begins with, and what the program's functions hear of each thread and of the program's end.
#[test]
fn a_threads_own_data_has_the_rules_of_windows() {
    for word in ["tls_rules", "tls_rules-returns", "tls_rules-terminate"] {
        as_recorded_with(&TLS_RULES, word, How::Exited)
    }
}
/// An exception that nobody takes: what each frame hears, also if a filter or a frame changes the record, raises another one or leaves all
/// frames, and the end.
#[test]
fn an_exception_that_nobody_takes_goes_the_way_of_windows() {
    for word in [
        "handler_ends-no-filter",
        "handler_ends-filter-asks",
        "handler_ends-filter-takes",
        "handler_ends-filter-changes-code",
        "handler_ends-filter-changes-registers",
        "handler_ends-frame-changes-code",
        "handler_ends-nowhere",
        "handler_ends-raises-when-left",
        "handler_ends-leaves-all",
        "handler_ends-leaves-all-alone",
    ] {
        as_recorded_with(&HANDLER_ENDS, word, How::Faulted)
    }
}
/// A block that is given back twice ends the program there too.
#[test]
fn a_broken_heap_ends_a_program_as_on_windows() {
    as_recorded_with(&WHAT_FOLLOWS, "what_follows-twice", How::Faulted)
}
/// A function of the file hears that the program ends: all other threads have ended with the program's code, nobody can make a new one, and whoever
/// ends the program once more changes nothing.
#[test]
fn a_program_ends_as_on_windows() {
    for word in ["last_words", "last_words-makes", "last_words-twice"] {
        as_recorded_with(&LAST_WORDS, word, How::Exited)
    }
}
/// Which version of sockets a program gets, and what else it hears then.
#[test]
fn sockets_begin_as_on_windows() {
    as_recorded(&WINSOCK_START, How::Exited)
}
/// Which names mean the device that takes everything, how it's opened, and what each handle of it may do.
///
/// It can't be opened here for reads that say where they begin, so that question doesn't count.
#[test]
fn nul_is_as_on_windows() {
    let counts: Counts = |line| !line.starts_with("overlapped:");
    differs(&NULL_DEVICE, "null_device", counts, NUL_DIFFERS)
}
/// If a part of a write's bytes isn't there, Windows has changed what lies before the file's end by then, and nobody promises how much of it. Here nothing changes.
const WRITES_DIFFER: Exceptions = &[
    [
        "    2 times `l`\r\n    1 times `o`\r\n",
        "    3 times `b`\r\n",
    ],
    [
        "    2 times `l`\r\n    1 times `o`\r\n",
        "    3 times `b`\r\n",
    ],
    [
        "    2 times `l`\r\n    1 times `o`\r\n",
        "    3 times `b`\r\n",
    ],
    [
        "    10000 times `a`\r\n",
        "    4928 times `b`\r\n    5072 times `a`\r\n",
    ],
];
/// What is written where, by one thread and by two, and where the handle is then. The program makes a folder of its own, and that is in the one in memory.
fn writes_its_files_on(cpus: u32) {
    in_memory_on(cpus, &WRITE_RULES, WRITES_DIFFER)
}
/// For what one of these programs has at the same time.
fn room() -> Room {
    Room {
        files: 20.try_into().expect("room for some"),
        bytes: 16 << 20,
    }
}
/// The program makes a folder of its own in the one in memory.
fn in_memory_on(cpus: u32, what: &'static Kept, exceptions: Exceptions) {
    let mut files = Folder::default();
    files.in_memory(room()).expect("nobody else is called so");
    in_part_on(
        cpus,
        what,
        (what.file.trim_end_matches(".exe"), How::Exited),
        (&[("TEMP", r"C:\t"), ("TMP", r"C:\t")], files),
        ALL_OF_THEM,
        exceptions,
    )
}
/// Files and folders go by a handle, by a name and with their last handle, also if that is the one of a program that ends or is killed.
#[test]
fn files_go_as_on_windows() {
    in_memory_on(1, &DELETE_RULES, &[])
}
/// Questions of `rename_rules.exe` with another answer than on Windows, and what the kernel lacks for them.
const RENAMES_DIFFER: &[&str] = &[
    // A folder with something in it keeps its name.
    "a folder with a file onto nothing",
    "a folder with a file onto a file",
    "a folder with a file onto a read-only file",
    "a folder with a file onto a hidden file",
    "a folder with a file onto a folder",
    "a folder with a file onto a folder with a file",
    "somebody has open a file in it, and shares all",
    "somebody has open a file in it, and doesn't share deleting",
    "somebody has open a file in it, only for its marks",
    "somebody has open a file two folders deep, and shares all",
    "somebody has open a folder in it, and shares all",
    "somebody has open a folder in it, without any right",
    "somebody has open the folder, and shares all",
    "somebody has open the folder, without any right, and shares nothing",
    "it was open and has been closed",
    "a folder with a file, its own name in the same letters",
    "a folder with a file, its own name in large letters",
    "large letters, and somebody has open the folder, and shares all",
    "large letters, and somebody has open a file in the folder, and shares all",
    // A handle doesn't know the path of its file once that is in another folder. In the last two of them a folder is full too.
    "into another folder, by its handle",
    "what a handle is told, if one thing is odd",
    "a folder has a handle, called one",
    "a file goes into another folder, and that gets a name",
];
/// Files and empty folders get other names, by a handle and by the old name, also if somebody has one open or the one that it replaces. There the program ends at the first question that needs a second
/// name for a file, because nobody can make one yet.
#[test]
fn files_get_other_names_as_on_windows() {
    alone(|| {
        let mut files = Folder::default();
        files.in_memory(room()).expect("nobody else is called so");
        let machine = machine(1);
        let program = Program::with_files(&RENAME_RULES.read(), &files).expect("it can start");
        let receipt = recorded("rename_rules");
        let told = Parameters {
            path: r"C:\app\rename_rules.exe".to_string(),
            command_line: receipt.execution.command.join(" "),
            environment: ["TEMP", "TMP"]
                .map(|name| (name.to_string(), r"C:\t".to_string()))
                .to_vec(),
            ..Parameters::default()
        };
        let output = run(&machine, program.launch(&told).expect("it can start"));
        let ours = String::from_utf8_lossy(&output.stdout.bytes).into_owned();
        let mut ours = questions(&ours);
        let end = (output.end.how, output.end.code, ours.pop());
        let second = "a second name is missing: error 5".to_string();
        let wanted = (How::Exited, 9, Some((second, String::new())));
        assert_eq!(end, wanted, "where it ends");
        // It has written what it asks, and no answer.
        let (last, none) = ours.pop().expect("a question");
        assert!(last.starts_with("a file is called `one` and `two`,") && none.is_empty());
        let theirs = receipt.decode_stdout().expect("what Windows wrote");
        // Windows puts such a file into a folder of its own, and here it's nowhere.
        let theirs = String::from_utf8_lossy(&theirs)
            .replace("is called somewhere else", "is called error 2");
        let mut theirs = questions(&theirs);
        theirs.truncate(ours.len());
        let mut differ = vec![];
        for ((ours, answers), (theirs, recorded)) in ours.iter().zip(&theirs) {
            assert_eq!(ours, theirs, "another question");
            if RENAMES_DIFFER.contains(&ours.as_str()) {
                differ.push(ours.as_str());
                assert_ne!(answers, recorded, "`{ours}` is as on Windows now")
            } else {
                assert_eq!(answers, recorded, "`{ours}` isn't as on Windows")
            }
        }
        assert_eq!(differ, RENAMES_DIFFER);
        nothing_is_left(machine);
    })
}
/// The questions of a program that writes what it asks at the start of a line, and the answers below it with a space before each.
fn questions(said: &str) -> Vec<(String, String)> {
    let mut all: Vec<(String, String)> = Vec::new();
    for line in said.lines() {
        match all.last_mut() {
            Some((_, answers)) if line.starts_with(' ') => {
                answers.push_str(line);
                answers.push('\n')
            }
            _ => all.push((line.to_string(), String::new())),
        }
    }
    all
}
#[test]
fn files_are_written_as_on_windows() {
    writes_its_files_on(1)
}
/// Two threads of the program write with one handle at the same time.
#[test]
fn files_are_written_as_on_windows_by_two_cpus() {
    writes_its_files_on(2)
}
/// In such a function nobody gets a new thread, whoever has just begun to end keeps the program's code, and `TerminateProcess` has the last word.
///
/// An exception there that nobody handles ends the program at once, and with the code that it wanted. The recording has one such function, and no
/// filter.
#[test]
fn the_end_of_a_program_has_the_edges_of_windows() {
    for word in [
        "end_edges",
        "end_edges-makes",
        "end_edges-crashes",
        "end_edges-terminates",
    ] {
        as_recorded_with(&END_EDGES, word, How::Exited)
    }
}
/// A program breaks in a function that hears of its end. If it says so itself, that code counts. A bad read and a block that is given back twice
/// don't, and nobody asks its filter. After the block it goes on, and the next function hears of the end.
#[test]
fn a_program_breaks_on_its_way_out_as_on_windows() {
    for (word, how) in [
        ("end_breaks-crashes", How::Exited),
        ("end_breaks-heap", How::Exited),
        ("end_breaks-fastfail", How::Faulted),
        ("end_breaks-raise", How::Faulted),
    ] {
        as_recorded_with(&END_BREAKS, word, how)
    }
}
/// The same with what the heap's calls say then, and with who hears of a bad read: the first list and the frames, but no filter. If a frame takes it,
/// the program goes on, and the next function hears of the end.
#[test]
fn a_mistake_on_the_way_out_is_told_as_on_windows() {
    for word in ["end_asks-heap", "end_asks-crashes", "end_asks-caught"] {
        as_recorded_with(&END_ASKS, word, How::Exited)
    }
}
/// A function that hears of the end reads where nothing is, and none of its own frames takes that. So the program ends there, with its own code: the next
/// function hears nothing, and neither does a frame of the program's around `ExitProcess`, whatever it would do then.
#[test]
fn an_exception_on_the_way_out_stays_there_as_on_windows() {
    for word in [
        "caught_ends-filter",
        "caught_ends-heap",
        "caught_ends-again",
        "caught_ends-thread",
        "caught_ends-returns",
    ] {
        as_recorded_with(&CAUGHT_ENDS, word, How::Exited)
    }
}
/// The functions that hear of a program's threads run one at a time. Nobody else waits for them, and neither does a call of `CreateThread`.
///
/// It takes 20 seconds: whoever comes too late does so after three, in seven questions.
#[test]
fn one_thread_at_a_time_hears_as_on_windows() {
    differs(&ONE_AT_A_TIME, "one_at_a_time", ALL_OF_THEM, TURNS_DIFFER)
}
/// A frame around `ExitThread` hears nothing of an exception in the function that hears of the thread's end. The thread ends with its own code, and others still begin and end.
#[test]
fn an_exception_at_a_threads_end_goes_as_on_windows() {
    as_recorded_with(&ENDS_BELOW, "ends_below", How::Exited)
}
/// The first of two functions in the program's own list fails. The second hears nothing that time, everything else goes on, and nobody asks the program's filter.
#[test]
fn a_function_that_fails_ends_its_own_list_as_on_windows() {
    as_recorded_with(&LIST_FAILS, "list_fails", How::Exited)
}
/// `ExitProcess` waits for a function in another thread. That one may also end the program itself, and then its code counts.
#[test]
fn a_programs_end_waits_for_a_function_as_on_windows() {
    for word in ["one_at_a_time-exits", "one_at_a_time-itself"] {
        as_recorded_with(&ONE_AT_A_TIME, word, How::Exited)
    }
}
/// The function never comes to its end. To stand still is the answer, so each of these two takes the 30 seconds after which the program ends itself.
#[test]
fn a_programs_end_waits_for_good_as_on_windows() {
    as_recorded_with(&ONE_AT_A_TIME, "one_at_a_time-forever", How::Exited)
}
/// The same with a thread that is suspended in its function.
#[test]
fn a_programs_end_waits_for_a_suspended_thread_as_on_windows() {
    as_recorded_with(&ONE_AT_A_TIME, "one_at_a_time-suspended", How::Exited)
}
/// A difference on purpose: on Windows this program stands still for good, and here everybody gets their turn.
#[test]
fn a_function_that_ends_its_thread_gives_its_turn_on() {
    differs(
        &ONE_AT_A_TIME,
        "one_at_a_time-leaves",
        ALL_OF_THEM,
        A_TURN_IS_GIVEN_ON,
    )
}
/// A call of address 0 that a frame takes, a frame that changes the record on the way up, and a function that raises an exception of its own before
/// the program lands, or names a place without code.
#[test]
fn an_odd_unwind_goes_as_on_windows() {
    for word in [
        "odd_unwinds-nowhere",
        "odd_unwinds-keeps",
        "odd_unwinds-changes",
        "odd_unwinds-takes",
        "odd_unwinds-puts",
        "odd_unwinds-bad",
    ] {
        as_recorded_with(&ODD_UNWINDS, word, How::Exited)
    }
}
/// Damaged texts in UTF-8 and UTF-16, too little room, other names of the code page, and places that aren't there.
#[test]
fn a_text_has_the_edges_of_windows() {
    as_recorded(&TEXT_RULES, How::Exited)
}
/// Which flags each code page takes, with a good and a damaged text. Nobody has written Western European (1252), so that part doesn't count (`docs/windows.md`).
#[test]
fn a_text_takes_the_flags_of_windows() {
    let counts: Counts = |line| !line.starts_with("code page 1252,");
    let nothing = Folder::default();
    in_part(&TEXT_FLAGS, "text_flags", How::Exited, &[], nothing, counts)
}
/// Which names a mutex can have, who gets it after its owner has gone, and how often it's let go.
///
/// Who comes first when several threads wait isn't compared: the program only sleeps for a while and hopes that they wait by then.
#[test]
fn a_mutex_has_the_edges_of_windows() {
    let counts: Counts = |line| {
        let hopes = [
            "three threads wait one after the other",
            "the first of three is suspended",
            "three wait and are suspended",
        ];
        !hopes.iter().any(|name| line.starts_with(name))
    };
    differs(&MUTEX_EDGES, "mutex_edges", counts, MUTEXES_DIFFER)
}
/// What a frame's handler finds of the registers that the first handler changed, and which of them the program has afterwards.
#[test]
fn a_handler_sees_what_it_sees_on_windows() {
    differs(
        &HANDLER_LOOKS,
        "handler_looks",
        ALL_OF_THEM,
        HANDLERS_DIFFER,
    )
}
/// It has no files and no variables, and ends by itself.
fn differs(what: &'static Kept, name: &'static str, counts: Counts, exceptions: Exceptions) {
    let files = Folder::default();
    in_part_but_for(what, name, How::Exited, &[], files, counts, exceptions)
}
/// What each name is, what a program hears of a file, and where each read begins.
///
/// The program makes its file itself on Windows. Here it's there already.
#[test]
fn a_file_opens_as_on_windows() {
    let mut files = Folder::default();
    let folder = "temp/carrick_file_opens";
    files
        .file(&format!("{folder}/hello.txt"), b"twelve bytes".as_slice())
        .expect("a name");
    files.folder(&format!("{folder}/folder")).expect("a name");
    let variables = &[("TMP", r"C:\temp")];
    as_recorded_among(&FILE_OPENS, "file_opens", How::Exited, variables, files)
}
/// What a program with Rust's standard library asks beside all that: texts in UTF-8, the error for each status, and small things.
///
/// Its questions about the libraries of C, which we don't have yet, don't count, and neither does what our `kernelbase` lacks.
#[test]
fn a_rust_program_has_the_answers_of_windows() {
    let counts: Counts = |line| {
        let libraries = [
            "api-ms-win-crt-",
            "vcruntime140.dll:",
            "ucrtbase.dll:",
            "HeapAlloc:",
            "Sleep:",
        ];
        !libraries.iter().any(|name| line.starts_with(name))
    };
    let nothing = Folder::default();
    in_part(&RUST_ASKS, "rust_asks", How::Exited, &[], nothing, counts)
}
/// A thread sleeps until somebody says that a value has changed.
#[test]
fn threads_sleep_on_an_address_as_on_windows() {
    as_recorded(&ADDRESS_WAITS, How::Exited)
}
/// Most of its time is the program's own: it looks for a while whether somebody still sleeps.
#[test]
fn a_suspended_sleeper_keeps_its_place() {
    as_recorded(&ADDRESS_RULES, How::Exited)
}
/// Whoever has no value there gets an exception, and hears of no error.
#[test]
fn a_value_that_isnt_there_is_an_exception() {
    for name in ["address_rules-value-nowhere", "address_rules-other-nowhere"] {
        as_recorded_with(&ADDRESS_RULES, name, How::Faulted)
    }
}
/// Mutexes with and without a name, a thread's own registers, and a pipe that is read in pieces.
#[test]
fn mutexes_have_the_rules_of_windows() {
    as_recorded(&RUST_NAMES, How::Exited)
}
/// What a program says until it calls this function, which nobody has written.
fn says_until(what: &'static Kept, first: &'static str) -> String {
    let path = format!(r"C:\{}", what.file);
    let mut files = Folder::default();
    files.file(what.file, what.read()).expect("a name");
    let program = Program::from_files_if_missing(&path, &files, IfMissing::EndsWhenCalled);
    let program = program.expect("it can start");
    assert!(program.missing().iter().any(|its| its.function == first));
    let machine = machine(1);
    let told = Parameters {
        path,
        ..Parameters::default()
    };
    let its = run(&machine, program.launch(&told).expect("it can start"));
    let says = String::from_utf8(its.stdout.bytes).expect("a text");
    let why = String::from_utf8(its.stderr.bytes).expect("a text");
    let missing = format!("kernel32.dll: {first} was called").to_lowercase();
    assert!(why.to_lowercase().starts_with(&missing), "{why}");
    assert_eq!((its.end.how, its.end.code), (How::Exited, 0xc000_0139));
    nothing_is_left(machine);
    says
}
/// A program whose list names functions that nobody has written says what Windows says until it calls the first of them. This is the last line before that.
fn comes_as_far(what: &'static Kept, first: &'static str, last_line: &'static str) {
    comes_as_far_but_for(what, first, last_line, &[])
}
fn comes_as_far_but_for(
    what: &'static Kept,
    first: &'static str,
    last_line: &'static str,
    exceptions: Exceptions,
) {
    alone(move || {
        let theirs = recorded(what.file.trim_end_matches(".exe"));
        let theirs = theirs.execution.stdout_raw;
        let (until_then, _) = theirs.split_once(last_line).expect("Windows says so");
        let theirs = [until_then, last_line].concat();
        let theirs = but_for(theirs.as_bytes(), exceptions);
        let says = says_until(what, first);
        assert_eq!(says, String::from_utf8(theirs).expect("a text"));
    })
}
/// What libuv asks as it starts.
#[test]
fn libuv_starts_as_on_windows() {
    differs(&FIRST_CALLS, "first_calls", ALL_OF_THEM, STARTS_DIFFER)
}
/// What the start of Node's program calls, in one program: three ways to make a section, slots with a function, the command line, code pages, a list, hidden pointers, small locks, conditions,
/// work that is done once, numbers for networks, and which library is where.
///
/// On Windows 3 slots are gone already when the program asks how many there are, and each thread has set a value somewhere. We think that its libraries do both. Ours need no slots.
#[test]
fn the_start_of_a_program_goes_as_on_windows() {
    const DIFFER: Exceptions = &[
        ["  its value: 0 error 87", "  its value: 0 error 0"],
        [
            "  so many more: 4078 error 8",
            "  so many more: 4075 error 8",
        ],
        [
            "  another thread's value: 0 error 87",
            "  another thread's value: 0 error 0",
        ],
    ];
    differs(&RUNTIME_CALLS, "runtime_calls", ALL_OF_THEM, DIFFER)
}
/// Who hears of the values in slots with a function, when, and in which order. The rest of the program needs `TerminateThread`, and nobody has written that.
#[test]
fn a_slot_tells_its_values_as_on_windows() {
    let last = "a thread is ended with TerminateThread\r\n";
    comes_as_far(&LEFT_BEHIND, "TerminateThread", last)
}
/// Three threads want it and get it in the order in which they came. The fields say so all the time.
#[test]
fn a_section_goes_from_one_to_the_next() {
    as_recorded(&SECTION_WAITS, How::Exited)
}
/// A thread that has gone still has the section. Whoever wants to enter it then would wait for good, so the program ends right there, with the code that it has.
#[test]
fn nobody_waits_for_a_section_at_the_end() {
    const NAME: &str = "section_waits-ends";
    let theirs = recorded(NAME).execution;
    assert!(theirs.stdout_raw.ends_with("  it enters\r\n"));
    assert_eq!(theirs.exit_code, 7);
    as_recorded_with(&SECTION_WAITS, NAME, How::Exited)
}

/// With a critical section, also one that the thread has entered twice, and with a small lock that it shares.
#[test]
fn a_thread_waits_for_a_condition_as_on_windows() {
    as_recorded(&CONDITION_WAITS, How::Exited)
}
/// What `left_behind.exe` or `left_to_run.exe` writes on Windows with a word, up to its end. The recording is of a program that starts it and says at last how that went, and nobody has written `CreateProcessW`.
fn until_it_ends(name: &str, how_it_went: &str) -> String {
    let theirs = recorded(name).execution.stdout_raw;
    let Some((until_then, "\r\n")) = theirs.rsplit_once(how_it_went) else {
        panic!("Windows doesn't say {how_it_went}")
    };
    until_then.to_string()
}
const GOES_ON_FOR_GOOD: &str = "it still goes on after ten seconds, and is ended from outside";
fn with_a_word(what: &'static Kept, word: &str) -> LaunchSpec {
    with_a_word_and(what.file, what.read(), word, Folder::default())
}
/// The same for a file with this name, beside these others. What is in `temp` lies in its folder for temporary files.
fn with_a_word_and(name: &str, file: Vec<u8>, word: &str, mut files: Folder) -> LaunchSpec {
    let path = format!(r"C:\{name}");
    files.file(name, file).expect("a name");
    let program = Program::from_files_if_missing(&path, &files, IfMissing::EndsWhenCalled);
    let program = program.expect("it can start");
    let told = Parameters {
        path,
        command_line: format!("{name} {word}"),
        environment: ["TEMP", "TMP"]
            .map(|name| (name.into(), r"C:\temp".into()))
            .into(),
        ..Parameters::default()
    };
    program.launch(&told).expect("it can start")
}
/// A small lock of a thread that has gone, as the program ends. It's as with a critical section: the program ends right there, with the code that it has.
#[test]
fn nobody_waits_for_a_small_lock_at_the_end() {
    alone(|| {
        let theirs = until_it_ends("left_behind-lock", "it has ended with 0x7");
        let machine = machine(1);
        let its = run(&machine, with_a_word(&LEFT_BEHIND, "lock"));
        assert_eq!(String::from_utf8(its.stdout.bytes).expect("a text"), theirs);
        assert_eq!((its.end.how, its.end.code), (How::Exited, 7));
        nothing_is_left(machine);
    })
}
/// Work that a gone thread has begun, and an address where nobody writes any more. The program waits for good, and whoever runs it can end it all the same.
#[test]
fn a_programs_end_waits_for_work_and_for_an_address_as_on_windows() {
    alone(|| {
        let machine = machine(1);
        for word in ["once", "address"] {
            let theirs = until_it_ends(&format!("left_behind-{word}"), GOES_ON_FOR_GOOD);
            let what = LaunchSpec {
                stdout: Stdio::Piped,
                ..with_a_word(&LEFT_BEHIND, word)
            };
            let mut running = machine.run(what).expect("it starts");
            let mut says = running.take_stdout().expect("its output");
            let mut said = vec![0; theirs.len()];
            says.read_exact(&mut said).expect("its lines");
            assert_eq!(String::from_utf8(said).expect("a text"), theirs);
            // There is one CPU. While these run from their beginning to their end, it would come to its own end if it could.
            for _ in 0..5 {
                as_recorded_beside(&machine)
            }
            running.kill(ANSWERS.time()).expect("the machine is there");
            let end = running.wait().expect("the machine is there");
            assert_eq!(
                (word, end.how),
                (word, How::Killed),
                "it has ended by itself"
            );
            let mut more = Vec::new();
            says.read_to_end(&mut more).expect("nothing");
            assert_eq!(more, b"", "it went on");
        }
        nothing_is_left(machine);
    })
}
fn as_recorded_beside(machine: &Machine) {
    let its = run(machine, with_a_word(&HELLO_CONSOLE, ""));
    let theirs = recorded("hello_console").execution;
    assert_eq!(its.end.code, theirs.exit_code as u32);
}
/// The only thread ends itself: who hears of it, and in which order. Then the program ends here, and on Windows it goes on (`docs/windows.md`).
#[test]
fn the_only_threads_end_is_told_as_on_windows() {
    alone(|| {
        let theirs = until_it_ends("left_to_run-returns", GOES_ON_FOR_GOOD);
        let machine = machine(1);
        let its = run(&machine, with_a_word(&LEFT_TO_RUN, "returns"));
        assert_eq!(String::from_utf8(its.stdout.bytes).expect("a text"), theirs);
        assert_eq!((its.end.how, its.end.code), (How::Exited, 7));
        nothing_is_left(machine);
    })
}
/// Who waits for a slot's function, and who hears of a value that is set after it has run.
#[test]
fn a_value_that_is_set_late_is_told_to_nobody() {
    as_recorded(&SLOT_FREES, How::Exited)
}
/// Nobody waits for another slot's function, and exactly one tells each value.
#[test]
fn a_slot_goes_back_during_another_ones_function_as_on_windows() {
    as_recorded(&SLOT_OTHERS, How::Exited)
}
/// A slot's function ends its thread. It hears again what its slot says then, and nothing if that is 0. Whoever gives the slot back waits while it runs.
///
/// Once the thread is gone, nobody waits for it here. On Windows that never ends (`docs/windows.md`).
#[test]
fn a_function_that_ends_its_thread_hears_it_again_as_on_windows() {
    as_recorded_with(&SLOT_EXITS, "slot_exits-returns", How::Exited);
    const COMES_BACK: Exceptions = &[[
        "  FlsFree comes back: true\r\n  it says 1 error 777\r\n",
        "  FlsFree comes back: false\r\n",
    ]];
    for name in [
        "slot_exits-five",
        "slot_exits-zero",
        "slot_exits-twelve",
        "slot_exits-meanwhile",
    ] {
        differs(&SLOT_EXITS, name, ALL_OF_THEM, COMES_BACK)
    }
}
/// A slot's function ends the whole program. If the program is ending already, that is its end, with the code that it had first. Otherwise the function hears its value once more on the way out.
#[test]
fn a_slots_function_ends_the_program_as_on_windows() {
    as_recorded_with(&SLOT_ENDS, "slot_ends-main", How::Exited);
    as_recorded_with(&SLOT_ENDS, "slot_ends-other", How::Exited)
}
/// How a slot's function can be left, and who stands still for good: a function that gives its own slot back, and two with each other's slot. Two that give back one slot both wait for its function.
/// If the program ends meanwhile, whoever gives the slot back ends it right there.
///
/// On Windows the program starts itself with each word. Nobody has written that here, so it gets the word directly.
#[test]
fn a_slots_function_is_left_as_on_windows() {
    alone(|| {
        let machine = machine(3);
        for (word, code) in [("itself", 0), ("twice", 0), ("both", 0), ("over", 7)] {
            let ends = format!("it has ended with {code:#x}");
            let theirs = until_it_ends(&format!("slot_leaves-{word}"), &ends);
            let its = run(&machine, with_a_word(&SLOT_LEAVES, word));
            assert_eq!(String::from_utf8(its.stdout.bytes).expect("a text"), theirs);
            assert_eq!((its.end.how, its.end.code), (How::Exited, code));
        }
        nothing_is_left(machine);
    })
}
/// The function is left with an exception. Its slot goes on saying the value, however deep the thread is on its stack, and whoever gives the slot back waits. Then that thread ends. Windows says nothing any
/// more and never ends. Here the function hears the value again, and nobody takes its second exception.
#[test]
fn a_slot_keeps_a_value_that_an_exception_leaves_as_on_windows() {
    alone(|| {
        let theirs = until_it_ends("slot_leaves-caught", GOES_ON_FOR_GOOD);
        let machine = machine(1);
        let its = run(&machine, with_a_word(&SLOT_LEAVES, "caught"));
        let ours = String::from_utf8(its.stdout.bytes).expect("a text");
        let once_more = "    the function hears 11, and raises an exception\r\n";
        assert_eq!(ours, theirs + once_more);
        assert_eq!((its.end.how, its.end.code), (How::Faulted, 0xe000_0001));
        nothing_is_left(machine);
    })
}
/// A thread sets a slot while another one gives it back. The slot's function hears of that too, on the thread that gives it back, and nobody finds it later.
#[test]
fn a_value_that_is_set_while_the_slot_goes_back_is_told_as_on_windows() {
    as_recorded(&SLOT_SETS, How::Exited)
}
/// What Node's program calls until it has printed an answer, but for a table of its own code: V8 never calls one of the functions that it asks for there (`RtlGrowFunctionTable`), and `own_code.exe` has the others.
///
/// Three things are others here, each with its reason in `docs/windows.md`.
#[test]
fn a_program_has_what_node_asks() {
    const NODE_DIFFERS: Exceptions = &[
        [
            "the user's language: 6 error 777 en-US0------\r\n",
            "the user's language: 6 error 0 en-US0------\r\n",
        ],
        // That's a question about a table too.
        [
            "",
            "  before there is a table: entry -1, from its beginning false\r\n",
        ],
        [
            "the key with the name of this Windows: 2 error 777, the place is as before false, null true\r\n",
            "the key with the name of this Windows: 0 error 777, the place is as before false, null false\r\n  closed: 0 error 777\r\n",
        ],
        [
            "  caches: some false, all processors have one false\r\n",
            "  caches: some true, all processors have one true\r\n",
        ],
    ];
    let counts: Counts = |line| {
        let of_a_table = ["entry ", "table"];
        !of_a_table.iter().any(|its| line.contains(its)) && !line.starts_with("the first one too")
    };
    alone(move || {
        let theirs = recorded("node_prints").execution.stdout_raw;
        let theirs = those_that_count(but_for(theirs.as_bytes(), NODE_DIFFERS), counts);
        let machine = machine(2);
        let its = run(&machine, with_a_word(&NODE_PRINTS, ""));
        let ours = those_that_count(its.stdout.bytes, counts);
        let text = |its| String::from_utf8(its).expect("a text");
        assert_eq!(text(ours), text(theirs), "it isn't as on Windows");
        assert_eq!((its.end.how, its.end.code), (How::Exited, 0));
        nothing_is_left(machine);
    })
}
/// What libuv asks of a file, a folder, `NUL` and no file at all: the device below it, all that is known of it, and its volume.
#[test]
fn a_handle_says_what_libuv_asks() {
    /// Nobody can write to our files, a file takes as much room as it's long, and the volume says neither when it was made nor that files have numbers of their own.
    const SIZE: [&str; 2] = [
        "attributes 0x1 length 12 on the disk 12 ",
        "attributes 0x20 length 12 on the disk 16 ",
    ];
    const VOLUME: [&str; 2] = [
        "its volume has a time false, the same number true, a name of 0 bytes, and its files have numbers of their own 0\r\n",
        "its volume has a time true, the same number true, a name of 0 bytes, and its files have numbers of their own 1\r\n",
    ];
    const FILES_DIFFER: Exceptions = &[
        SIZE,
        VOLUME,
        [
            "with room for the name: 0xc0000002, it begins with 0x2d2d, the block counts it false\r\n  its last letter is 0x2d2d\r\n",
            "with room for the name: 0x0, it begins with 0x5c, the block counts it true\r\n  its last letter is 0x74\r\n",
        ],
        SIZE,
        VOLUME,
        SIZE,
        VOLUME,
        VOLUME,
        [
            "kernel32 says nothing of it: error 6\r\n",
            "kernel32 says nothing of it: error 1\r\n",
        ],
        // This process has no handle that can be asked, so it's as if there were none.
        ["its device: 0xc0000008 ", "its device: 0xc0000024 "],
        ["all of it: 0xc0000008 ", "all of it: 0xc0000024 "],
        ["its volume: 0xc0000008 ", "its volume: 0xc0000024 "],
    ];
    reads_as_on_windows("", ALL_OF_THEM, FILES_DIFFER)
}
/// What is in a folder, as libuv lists it. Its questions for one name alone, for a pattern and for longer entries don't count: nobody on our way asks them.
#[test]
fn a_folder_has_its_names_as_on_windows() {
    let counts: Counts = |line| {
        let asked = [
            "all of it",
            "and on",
            "no room",
            "a folder",
            "a file",
            "nul",
            "no handle",
        ];
        asked.iter().any(|its| line.starts_with(its))
    };
    // Ours are in the order of their bytes.
    const NAMES_DIFFER: Exceptions = &[
        [
            "`Bee.txt` of 14, index 0 attributes 0x1 length 0 on the disk 0 ",
            "`a.txt` of 10, index 0 attributes 0x20 length 3 on the disk 8 ",
        ],
        [
            "`a.txt` of 10, index 0 attributes 0x1 length 3 on the disk 3 ",
            "`Bee.txt` of 14, index 0 attributes 0x20 length 0 on the disk 0 ",
        ],
        [
            "attributes 0x1 length 10 on the disk 10 ",
            "attributes 0x20 length 10 on the disk 16 ",
        ],
    ];
    reads_as_on_windows("folder", counts, NAMES_DIFFER)
}
/// How much memory a program has, and what it has read and written, as libuv asks.
#[test]
fn a_program_hears_what_it_uses() {
    // Our kernel has no two pools, and a newer structure with two more numbers isn't written.
    const MEMORY_DIFFERS: Exceptions = &[
        ["the kernel's own false false", "the kernel's own true true"],
        ["the kernel's own false false", "the kernel's own true true"],
        ["its length 80", "its length 96"],
        ["the kernel's own false false", "the kernel's own true true"],
    ];
    reads_as_on_windows("memory", ALL_OF_THEM, MEMORY_DIFFERS)
}
/// The time zone and the country, as ICU asks for a date.
#[test]
fn a_program_hears_where_it_is() {
    /// A machine of ours is on UTC, its zone has no summer, and it knows no country by its number.
    const ZONE_DIFFERS: Exceptions = &[
        ["the time zone: 0 ", "the time zone: 1 "],
        [
            "  0 minutes, `UTC`, 0 minutes more, ends [0, 0, 0, 0, 0, 0, 0, 0]\r\n  in summer `UTC`, 0 minutes more, begins [0, 0, 0, 0, 0, 0, 0, 0]\r\n  its key `UTC`",
            "  480 minutes, `Pacific Standard Time`, 0 minutes more, ends [0, 11, 0, 1, 2, 0, 0, 0]\r\n  in summer `Pacific Daylight Time`, -60 minutes more, begins [0, 3, 0, 2, 2, 0, 0, 0]\r\n  its key `Pacific Standard Time`",
        ],
        [": 0 error 87 `--------`\r\n", ": 3 error 777 `US`\r\n"],
    ];
    reads_as_on_windows("zone", ALL_OF_THEM, ZONE_DIFFERS)
}
/// A list that threads share, days out of counts of time, the time of the process, and the processor.
#[test]
fn a_program_hears_what_day_it_is() {
    spends_as_on_windows("node_spends", &[])
}
/// How much of the stack is taken before a program's first handler begins. It may be less than on Windows and never more: a program may count on that much
/// room and no more. Go does so on the stacks that it makes itself.
#[test]
fn an_exception_takes_no_more_stack_than_on_windows() {
    const LESS_IS_TAKEN: Exceptions = &[[
        "less than 0x1000 bytes below the failed instruction: true",
        "less than 0x1000 bytes below the failed instruction: false",
    ]];
    spends_as_on_windows("node_spends-depth", LESS_IS_TAKEN)
}
/// A thread that waits gets other registers. Its wait goes on, and says in `rax` how it ended.
#[test]
fn a_thread_that_waits_is_put_elsewhere() {
    const RCX_DIFFERS: Exceptions = &[[
        "in rcx it has what was set true, or where it is now false",
        "in rcx it has what was set false, or where it is now true",
    ]];
    spends_as_on_windows("node_spends-elsewhere", RCX_DIFFERS)
}
/// The path behind a handle has the names as they are, and not as somebody has asked for them.
#[test]
fn a_handle_has_a_path_as_on_windows() {
    spends_as_on_windows("node_spends-path", &[])
}
/// On Windows the program first leaves its console with `FreeConsole`. Here no program ever has one, and none on our way calls that. So this
/// one calls `GetACP` in its place, which changes nothing. It ends at `GetConsoleTitleW`, which nobody has written either.
#[test]
fn a_console_that_isnt_there_takes_no_title() {
    alone(|| {
        let (leaves, does_nothing) = (b"FreeConsole\0", b"GetACP\0\0\0\0\0\0");
        let mut bytes = NODE_SPENDS.read();
        let at = |bytes: &[u8]| bytes.windows(leaves.len()).position(|its| its == leaves);
        let there = at(&bytes).expect("it imports that");
        bytes[there..][..leaves.len()].copy_from_slice(does_nothing);
        assert_eq!(at(&bytes), None, "it's there only once");
        let path = format!(r"C:\{}", NODE_SPENDS.file);
        let mut files = Folder::default();
        files.file(NODE_SPENDS.file, bytes).expect("a name");
        let program = Program::from_files_if_missing(&path, &files, IfMissing::EndsWhenCalled);
        let program = program.expect("it can start");
        let receipt = recorded("node_spends-title");
        let told = Parameters {
            path,
            command_line: receipt.execution.command.join(" "),
            ..Parameters::default()
        };
        let machine = machine(1);
        let its = run(&machine, program.launch(&told).expect("it can start"));
        let theirs = &receipt.execution.stdout_raw;
        let (until_then, _) = theirs.split_once("  it is:").expect("its last question");
        let its = String::from_utf8(its.stdout.bytes).expect("a text");
        assert_eq!(its, until_then, "it isn't as on Windows");
        nothing_is_left(machine);
    })
}
/// The program's question about a console's title needs two functions that nobody has here. With another word it never calls them.
fn spends_as_on_windows(name: &'static str, exceptions: Exceptions) {
    alone(move || {
        let mut files = Folder::default();
        // It makes this one itself on Windows, and only if it's asked about paths.
        let path = "temp/carrick_node_spends/Some Folder/A File.txt";
        files.file(path, b"".as_slice()).expect("a name");
        let receipt = recorded(name);
        let word = receipt.execution.command[1..].join(" ");
        let what = with_a_word_and(NODE_SPENDS.file, NODE_SPENDS.read(), &word, files);
        let machine = machine(1);
        let its = run(&machine, what);
        let theirs = but_for(receipt.execution.stdout_raw.as_bytes(), exceptions);
        let text = |its| String::from_utf8(its).expect("a text");
        assert_eq!(
            text(its.stdout.bytes),
            text(theirs),
            "it isn't as on Windows"
        );
        assert_eq!((its.end.how, its.end.code), (How::Exited, 0));
        nothing_is_left(machine);
    })
}
/// `node_reads.exe` makes its files itself on Windows. Here they are there already.
fn reads_as_on_windows(word: &'static str, counts: Counts, exceptions: Exceptions) {
    alone(move || {
        let recording = match word {
            "" => "node_reads".into(),
            word => format!("node_reads-{word}"),
        };
        let theirs = recorded(&recording).execution.stdout_raw;
        let theirs = those_that_count(but_for(theirs.as_bytes(), exceptions), counts);
        let mut files = Folder::default();
        let folder = r"temp\carrick_node_reads";
        let some: [(_, &[u8]); 4] = [
            ("hello.txt", b"twelve bytes"),
            (r"folder\a.txt", b"one"),
            (r"folder\Bee.txt", b""),
            (r"folder\some longer name.md", b"0123456789"),
        ];
        for (name, bytes) in some {
            let path = format!(r"{folder}\{name}");
            files.file(&path, bytes).expect("a name")
        }
        let empty = format!(r"{folder}\folder\empty");
        files.folder(&empty).expect("a name");
        let machine = machine(1);
        let program = Program::with_files(&NODE_READS.read(), &files).expect("it can start");
        let told = Parameters {
            command_line: format!("node_reads.exe {word}"),
            environment: [("TMP".into(), r"C:\temp".into())].into(),
            ..Parameters::default()
        };
        let its = run(&machine, program.launch(&told).expect("it can start"));
        let ours = those_that_count(its.stdout.bytes, counts);
        let text = |its| String::from_utf8(its).expect("a text");
        assert_eq!(text(ours), text(theirs), "it isn't as on Windows");
        assert_eq!((its.end.how, its.end.code), (How::Exited, 0));
        nothing_is_left(machine);
    })
}
/// Code that a program has written itself, with a table of its functions, as V8 makes it: who is found there, who is asked about an exception, and which ranges can be beside each other.
#[test]
fn a_programs_own_code_has_its_functions() {
    as_recorded(&OWN_CODE, How::Exited);
    for name in [
        "own_code-three",
        "own_code-short",
        "own_code-odd",
        "own_code-none",
    ] {
        as_recorded_with(&OWN_CODE, name, How::Exited)
    }
}
/// Too many functions, and a range without a byte.
#[test]
fn a_table_that_cant_be_ends_the_program() {
    for name in [
        "own_code-empty",
        "own_code-within",
        "own_code-backwards",
        "own_code-many",
    ] {
        as_recorded_with(&OWN_CODE, name, How::Faulted)
    }
}
/// Windows reads the list all the same, and so the program ends with the word `gone`. Here nobody is found.
#[test]
fn a_table_may_stay_without_its_memory() {
    alone(|| {
        let machine = machine(1);
        let its = run(&machine, with_a_word(&OWN_CODE, "gone"));
        let says = String::from_utf8(its.stdout.bytes).expect("a text");
        let theirs = recorded("own_code-gone").execution.stdout_raw;
        let (same, _) = theirs.split_once("  exception").expect("a last line");
        let nobody = "  where it was: entry -1, and it begins at 1\r\n";
        assert_eq!(says, format!("{same}{nobody}"));
        assert_eq!((its.end.how, its.end.code), (How::Exited, 0));
        nothing_is_left(machine);
    })
}
/// One step up out of each byte of a function, with unwind data of version 1 and 2. A handler that changes the registers with which the program goes on.
/// And whom somebody finds in the later parts of a function.
///
/// The program can jump far too, and nobody has the function for that here. Without that word it never calls it.
#[test]
fn a_step_up_goes_as_on_windows() {
    for name in ["step_edges", "step_edges-changes", "step_edges-parts"] {
        alone(move || {
            let path = format!(r"C:\{}", STEP_EDGES.file);
            let mut files = Folder::default();
            files
                .file(STEP_EDGES.file, STEP_EDGES.read())
                .expect("a name");
            let program = Program::from_files_if_missing(&path, &files, IfMissing::EndsWhenCalled);
            let program = program.expect("it can start");
            let receipt = recorded(name);
            let told = Parameters {
                path,
                command_line: receipt.execution.command.join(" "),
                ..Parameters::default()
            };
            let machine = machine(1);
            let its = run(&machine, program.launch(&told).expect("it can start"));
            let says = String::from_utf8(its.stdout.bytes).expect("a text");
            assert_eq!(says, receipt.execution.stdout_raw, "{name}");
            assert_eq!((its.end.how, its.end.code), (How::Exited, 0));
            nothing_is_left(machine);
        })
    }
}
/// The work says itself how it ended, or an exception leaves it. And a condition for which somebody sleeps as the program ends.
#[test]
fn work_and_waits_end_as_on_windows() {
    as_recorded(&LATE_WAKES, How::Faulted);
    for name in ["late_wakes-failed", "late_wakes-denies"] {
        as_recorded_with(&LATE_WAKES, name, How::Faulted)
    }
    for name in ["late_wakes-leaves", "late_wakes-end"] {
        as_recorded_with(&LATE_WAKES, name, How::Exited)
    }
}
/// Shared memory with a name is there on Windows. Nobody has written it here, and Node goes on without.
#[test]
fn nobody_gets_memory_with_a_name() {
    alone(|| {
        let machine = machine(1);
        let its = run(&machine, with_a_word(&NODE_PRINTS, "names"));
        let says = String::from_utf8(its.stdout.bytes).expect("a text");
        assert_eq!(says, "memory with a name: null true error 120\r\n");
        nothing_is_left(machine);
    })
}
/// It uses both kinds of provider after it has given them back.
#[test]
fn a_provider_that_is_gone_is_nobodys() {
    alone(|| {
        let machine = machine(1);
        let its = run(&machine, with_a_word(&NODE_PRINTS, "gone"));
        let theirs = recorded("node_prints-gone").execution;
        assert_eq!(
            String::from_utf8(its.stdout.bytes).expect("a text"),
            theirs.stdout_raw
        );
        assert_eq!((its.end.how, its.end.code), (How::Exited, 0));
        nothing_is_left(machine);
    })
}

/// A program starts itself with a code, hears of its end, opens it by its number, and says which handles go along. It ends where it wants a new program to have copies of its own three
/// standard handles (`docs/windows.md`). `children.rs` and `go.rs` have tests for what comes behind that.
#[test]
fn a_program_starts_itself_as_on_windows() {
    alone(|| {
        let theirs = recorded("child_rules").execution.stdout_raw;
        let (theirs, _) = theirs.split_once("it writes and ends").expect("so far");
        let theirs = but_for(
            theirs.as_bytes(),
            &[[
                "nothing: it doesn't start, error 1\r\na list with the marked one: it doesn't start, error 1\r\na list with both: it doesn't start, error 1\r\n",
                "nothing: marked and first false, marked false, not marked false\r\n  they are the same events: false false false\r\n  marked there too: false false false\r\na list with the marked one: marked and first true, marked false, not marked false\r\n  they are the same events: true false false\r\n  marked there too: true false false\r\na list with both: it doesn't start, error 87\r\n",
            ]],
        );
        let theirs = String::from_utf8(theirs).expect("a text");
        let machine = machine(1);
        let its = run(&machine, with_a_word(&CHILD_RULES, ""));
        let ours = String::from_utf8(its.stdout.bytes).expect("a text");
        let last = "it can't start another one: error 1\r\n";
        assert_eq!(ours, format!("{theirs}{last}"));
        assert_eq!((its.end.how, its.end.code), (How::Exited, 1));
        nothing_is_left(machine);
    })
}
/// The block for Go's list of attributes, with and without zeros.
#[test]
fn a_local_block_is_as_on_windows() {
    as_recorded(&LOCAL_BLOCKS, How::Exited)
}
/// A handle's mark, before and after somebody changes it, and that of a copy.
#[test]
fn which_handles_are_marked_is_as_on_windows() {
    as_recorded(&PIPE_HANDLES, How::Exited)
}
/// Odd lists of handles, and which standard handles a new program finds.
#[test]
fn a_new_program_gets_the_handles_that_windows_gives() {
    // Windows gives the new one copies of its caller's three. Nobody on our way asks for that.
    const COPIES_ARENT_MADE: Exceptions = &[
        [
            "nobody names them, and nothing goes along: it doesn't start, error 1",
            "nobody names them, and nothing goes along: it ends with 0x888",
        ],
        [
            "nobody names them, and there is a list: it doesn't start, error 1",
            "nobody names them, and there is a list: it ends with 0x888",
        ],
    ];
    differs(&CHILD_LISTS, "child_lists", ALL_OF_THEM, COPIES_ARENT_MADE)
}
/// Which text comes first, how long the machine has run, what time it is, and where a new program begins.
///
/// The program looks at all letters and names those that aren't as our rule says. Ours are, so it names none here, and what it names on Windows is the
/// difference on purpose. `docs/windows.md` has the reason.
#[test]
fn small_functions_answer_as_on_windows() {
    const LETTERS_DIFFER: Exceptions = &[
        [
            "1fb3 and 1fbc: 1 error 777, whatever the size of its letters: 1 ",
            "1fb3 and 1fbc: 1 error 777, whatever the size of its letters: 2 ",
        ],
        [
            "10d0 and 1c90: 1 error 777, whatever the size of its letters: 2 ",
            "10d0 and 1c90: 1 error 777, whatever the size of its letters: 1 ",
        ],
        [
            "ab70 and 13a0: 3 error 777, whatever the size of its letters: 2 ",
            "ab70 and 13a0: 3 error 777, whatever the size of its letters: 3 ",
        ],
    ];
    const BEFORE: &str = "letters that aren't as our rule says, and their neighbours\r\n";
    const BEHIND: &str = "  that's all of them\r\n";
    alone(|| {
        let theirs = recorded("node_small").execution.stdout_raw;
        let theirs = but_for(theirs.as_bytes(), LETTERS_DIFFER);
        let theirs = String::from_utf8(theirs).expect("a text");
        let (before, rest) = theirs.split_once(BEFORE).expect("it asks about letters");
        let (letters, behind) = rest.split_once(BEHIND).expect("and comes to their end");
        let of_letters =
            |line: &str| line.contains(": the same as ") || line.contains(" only itself");
        assert!(letters.lines().all(of_letters), "nothing else is left out");
        // The program makes its folder itself on Windows. Here it's there already.
        let mut files = Folder::default();
        for path in ["here.txt", "folder/inner/here.txt"] {
            let path = format!("temp/carrick_node_small/{path}");
            files.file(&path, b"".as_slice()).expect("a name");
        }
        let program = Program::with_files(&NODE_SMALL.read(), &files).expect("a program");
        let told = Parameters {
            command_line: "node_small.exe".into(),
            environment: ["TEMP", "TMP"]
                .map(|name| (name.into(), r"C:\temp".into()))
                .into(),
            ..Parameters::default()
        };
        let machine = machine(1);
        let its = run(&machine, program.launch(&told).expect("a launch"));
        let ours = String::from_utf8(its.stdout.bytes).expect("a text");
        let theirs = format!("{before}{BEFORE}{BEHIND}{behind}");
        assert_eq!(ours, theirs, "it isn't as on Windows");
        assert_eq!((its.end.how, its.end.code), (How::Exited, 0));
        nothing_is_left(machine);
    })
}
/// Keys that aren't there, days as counts of time, how long a thread has had a CPU, and how urgent a program is.
///
/// It works for as long as its own times need to grow, and sleeps for half a second.
#[test]
fn keys_days_and_urgency_are_as_on_windows() {
    /// Windows has this key, in large letters and in small ones. Our registry has only processors: that's the difference on purpose, and `docs/windows.md` names it.
    const NO_REGISTRY: Exceptions = &[
        [
            "the key that every Windows has, A: 2 error 777, the place is as before false, null true, its parent false\r\n",
            "the key that every Windows has, A: 0 error 777, the place is as before false, null false, its parent false\r\n  closed: 0 error 777\r\n",
        ],
        [
            "the key that every Windows has, W: 2 error 777, the place is as before false, null true, its parent false\r\n",
            "the key that every Windows has, W: 0 error 777, the place is as before false, null false, its parent false\r\n  closed: 0 error 777\r\n",
        ],
        [
            "  in small letters, A: 2 error 777, the place is as before false, null true, its parent false\r\n",
            "  in small letters, A: 0 error 777, the place is as before false, null false, its parent false\r\n  closed: 0 error 777\r\n",
        ],
        [
            "  in small letters, W: 2 error 777, the place is as before false, null true, its parent false\r\n",
            "  in small letters, W: 0 error 777, the place is as before false, null false, its parent false\r\n  closed: 0 error 777\r\n",
        ],
    ];
    // The recording closes the four keys that are only on Windows. Here there is nothing to close.
    alone(|| {
        let theirs = recorded("node_registry").execution.stdout_raw;
        says_all_of(&NODE_REGISTRY, but_for(theirs.as_bytes(), NO_REGISTRY))
    })
}
/// The parts of `node_more`, in its order: the letter that asks for one alone, and how its first line begins.
const NODE_ASKS_NEXT: [(&str, &str); 10] = [
    ("k", "a key's name of 254 letters"),
    ("p", "itself with right 0x1000"),
    ("v", "what the file lies on"),
    ("t", "its own thread gets 2"),
    ("r", "0 random bytes"),
    ("s", "a file with a short name"),
    ("c", "crypt32.dll is there"),
    ("d", "dbghelp.dll is there"),
    ("m", "how much room the list of libraries needs"),
    ("0", "a short name of nothing"),
];
/// A longer name for a key than any has, which right asks for a class, how large a volume is, how urgent a thread is, random bytes, short names, stores of certificates, names of addresses, and
/// which libraries a program has.
#[test]
fn what_node_asks_next_is_as_on_windows() {
    /// Windows lets a thread work in the background, and says no if it does that already, or doesn't. Here nobody can: that's the difference on purpose, and
    /// `docs/windows.md` names it.
    const NO_BACKGROUND: Exceptions = &[
        [
            "  the background begins, 65536: 0 error 87, then it is -15 error 777\r\n",
            "  the background begins, 65536: 1 error 777, then it is -4 error 777\r\n",
        ],
        [
            "  and once more, 65536: 0 error 87, then it is -15 error 777\r\n",
            "  and once more, 65536: 0 error 400, then it is -4 error 777\r\n",
        ],
        [
            "  the background ends, 131072: 0 error 87, then it is -15 error 777\r\n",
            "  the background ends, 131072: 1 error 777, then it is -15 error 777\r\n",
        ],
        [
            "  and once more, 131072: 0 error 87, then it is -15 error 777\r\n",
            "  and once more, 131072: 0 error 401, then it is -15 error 777\r\n",
        ],
    ];
    /// It makes a folder and takes it away again. Here somebody gives it along, and nobody can take it away.
    const IT_STAYS: Exceptions = &[[
        "its folder is gone again: false\r\n",
        "its folder is gone again: true\r\n",
    ]];
    /// Windows puts another library before this one, which we don't have.
    const NOBODY_IS_BETWEEN: Exceptions = &[[
        "kernel32.dll the third true,",
        "kernel32.dll the third false,",
    ]];
    /// Nobody has written this one, and Node calls it only for a name that isn't empty. So the program calls another one instead, and what comes of that isn't compared.
    const PLAIN: (&[u8], &[u8]) = (
        b"UnDecorateSymbolName\0",
        b"SymFromAddr\0\0\0\0\0\0\0\0\0\0",
    );
    alone(|| {
        let theirs = recorded("node_more").execution.stdout_raw;
        let mut rest = theirs.as_str();
        for (nth, (letter, begins)) in NODE_ASKS_NEXT.into_iter().enumerate() {
            assert!(rest.starts_with(begins), "{letter} begins somewhere else");
            let next = NODE_ASKS_NEXT.get(nth + 1);
            let len = next.map_or(rest.len(), |(_, next)| {
                rest.find(&format!("\n{next}")).expect(next) + 1
            });
            let (its, others) = rest.split_at(len);
            rest = others;
            let exceptions = match letter {
                "t" => NO_BACKGROUND,
                "v" | "s" => IT_STAYS,
                "m" => NOBODY_IS_BETWEEN,
                _ => &[],
            };
            let mut files = Folder::default();
            for name in [
                "short.txt",
                "A longer name.text",
                "One longer folder/A longer name.text",
            ] {
                let path = format!("temp/nodemore/{name}");
                files.file(&path, b"".as_slice()).expect("a name");
            }
            let mut program = NODE_MORE.read();
            let mut its = but_for(its.as_bytes(), exceptions);
            let is_about_names = letter == "d";
            if is_about_names {
                let (name, other) = PLAIN;
                let at = program.windows(name.len()).position(|its| its == name);
                program[at.expect("it looks for that")..][..name.len()].copy_from_slice(other);
                its.truncate(find(&its, PLAIN_NAMES));
            }
            let machine = machine(1);
            let ours = run(
                &machine,
                with_a_word_and(NODE_MORE.file, program, letter, files),
            );
            let mut said = ours.stdout.bytes;
            if is_about_names {
                said.truncate(find(&said, PLAIN_NAMES))
            }
            let text = |its| String::from_utf8(its).expect("a text");
            assert_eq!(text(said), text(its), "it isn't as on Windows");
            assert_eq!((ours.end.how, ours.end.code), (How::Exited, 0));
            nothing_is_left(machine);
        }
    })
}
/// Where the questions about names begin that a compiler has written differently.
const PLAIN_NAMES: &str = "a plain name: ";
fn find(text: &[u8], what: &str) -> usize {
    let at = text
        .windows(what.len())
        .position(|its| its == what.as_bytes());
    at.expect(what)
}
/// The machine's name in bytes, after `WSAStartup` and before it, and which addresses belong to `localhost` and to what is written as a number. And what it hears of a socket that it doesn't have.
#[test]
fn a_program_hears_what_the_machine_is_called() {
    alone(|| {
        let theirs = recorded("node_names").execution;
        let part = |begins: &str, ends: &str| {
            let all = &theirs.stdout_raw;
            let from = all.find(begins).expect(begins);
            let to = all[from..].find(ends).expect(ends);
            all.as_bytes()[from..from + to].to_vec()
        };
        let names = part(
            "WSAStartup: 0\r\nthe machine's name: ",
            "WSAStartup: 0\r\nGetComputerNameExW",
        );
        says_so_with(&NODE_NAMES, "n", names);
        const NULLS: &str = "WSAStartup: 0\r\nless than no room: ";
        let addresses = part("WSAStartup: 0\r\n127.0.0.1, any family", NULLS);
        says_so_with(&NODE_NAMES, "a", addresses);
        let none = part(
            "WSAStartup: 0\r\na socket of no family: ",
            "WSAStartup: 0\r\n127.0.0.1, any family",
        );
        says_so_with(&NODE_NAMES, "s", none);
        says_so_with(
            &NODE_NAMES,
            "b",
            part("before anybody has begun", "WSAStartup: 0\r\n"),
        );
        let run_part = |word| {
            let machine = machine(1);
            let its = run(&machine, with_a_word(&NODE_NAMES, word));
            nothing_is_left(machine);
            (
                String::from_utf8(its.stdout.bytes).expect("a text"),
                its.end,
            )
        };
        // The last question wants a list at no place, and that ends the program.
        let (ours, end) = run_part("0");
        let (_, nulls) = theirs.stdout_raw.split_once(NULLS).expect(NULLS);
        assert_eq!(ours, format!("{NULLS}{nulls}"), "it isn't as on Windows");
        assert_eq!(end.code, theirs.exit_code as u32, "how it ends");
    })
}
/// The parts of [`MEMORY_LIMITS`] in its order: the letter that asks for one alone, and how its first line begins. **Nobody compares the last one:** a limit of a job on memory isn't written, and a program
/// hears that.
const ABOUT_MEMORY_LIMITS: [(&str, &str); 3] = [
    ("m", "reserve 16 TiB"),
    ("n", "the name \"\""),
    ("j", "a job with 256 MiB for each program"),
];
/// A new region has a high place here, so 16 TiB from there go beyond the highest address. That is error 87 on Windows too (`memory_pages.json`).
const OURS_LIES_HIGHER: Exceptions = &[
    [
        "past the end: there false, error 87\r\n",
        "past the end: there false, error 487\r\n",
    ],
    [
        "commit 16 TiB from there: there false, error 87\r\n",
        "commit 16 TiB from there: there false, error 487\r\n",
    ],
];
/// Whoever commits more than the machine has hears that at once, and everything is as before.
#[test]
fn nobody_commits_more_than_there_is_as_on_windows() {
    alone(|| {
        let theirs = part_of("memory_limits", &ABOUT_MEMORY_LIMITS, "m");
        let theirs = but_for(theirs.as_bytes(), OURS_LIES_HIGHER);
        says_so_with(&MEMORY_LIMITS, "m", theirs)
    })
}
/// Names of nothing but blanks and points, and blanks behind a name.
#[test]
fn a_name_of_blanks_is_no_name_as_on_windows() {
    alone(|| {
        let theirs = part_of("memory_limits", &ABOUT_MEMORY_LIMITS, "n");
        says_so_with(&MEMORY_LIMITS, "n", theirs.into_bytes())
    })
}
/// The same in UTF-16.
#[test]
fn a_program_reads_the_machines_name_as_on_windows() {
    spends_as_on_windows("node_spends-host", &[])
}
/// The parts of [`HOST_NAMES`] in its order: the letter that asks for one alone, and how its first line begins.
const ABOUT_HOST_NAMES: [(&str, &str); 8] = [
    ("b", "before anybody has begun"),
    ("t", "127.1: "),
    ("n", "localhost, and its name"),
    ("w", "127.0.0.1, kind 0 protocol 0"),
    ("s", "service 0: "),
    ("r", "127.0.0.1, no flag"),
    ("l", "room for both and their zeros"),
    ("c", "no address, and its length is 0"),
];
fn names_are_as_on_windows(letters: &'static [&'static str]) {
    alone(move || {
        for letter in letters {
            let theirs = part_of("host_names", &ABOUT_HOST_NAMES, letter);
            says_so_with(&HOST_NAMES, letter, theirs.into_bytes())
        }
    })
}
/// How an address may be written, and what `localhost` and the machine's own name mean.
#[test]
fn a_program_finds_its_own_machine_as_on_windows() {
    names_are_as_on_windows(&["t", "n"])
}
/// Which wishes are refused, and which ports the services have.
#[test]
fn a_program_wishes_for_an_address_as_on_windows() {
    names_are_as_on_windows(&["w", "s"])
}
/// Which name and which service an address has, and how much room they need.
#[test]
fn an_address_has_a_name_as_on_windows() {
    names_are_as_on_windows(&["r", "l"])
}
/// Nobody ends for want of an address or of a place. The program asks each of these in a child, to which no handle goes along, and nobody has written that. So here each is asked by
/// a program of its own, which says it with its code.
#[test]
fn a_program_goes_on_without_an_address_or_a_place() {
    alone(|| {
        let theirs = part_of("host_names", &ABOUT_HOST_NAMES, "c");
        let machine = machine(1);
        for (line, word) in theirs.lines().zip(["0", "1", "2", "3", "4"]) {
            let (question, answer) = line.split_once(": ").expect("an answer");
            let answer = answer.strip_suffix(", the last error is the same true");
            let answer: u32 = answer.expect("the same error").parse().expect("a number");
            let end = run(&machine, with_a_word(&HOST_NAMES, word)).end;
            let expected = (How::Exited, 0x4000_0000 | answer);
            assert_eq!((end.how, end.code), expected, "{question}");
        }
        assert_eq!(theirs.lines().count(), 5, "nothing is compared");
        nothing_is_left(machine);
    })
}
/// Nobody finds a name before `WSAStartup`, nor after as many `WSACleanup`.
#[test]
fn a_name_is_found_between_beginning_and_end_as_on_windows() {
    names_are_as_on_windows(&["b"])
}
/// What `node_cpus` says of one part: the letter that asks for it alone, and how the first line of the next part begins, but for the last one.
fn of_processors(letter: &'static str, begins: &str, ends: Option<&str>, exceptions: Exceptions) {
    let theirs = recorded("node_cpus").execution.stdout_raw;
    let from = theirs.find(begins).expect(begins);
    let to = ends.map_or(theirs.len(), |ends| theirs.find(ends).expect(ends));
    let theirs = but_for(&theirs.as_bytes()[from..to], exceptions);
    // The program wants to see more than one processor.
    alone(|| says_so_on(2, &NODE_CPUS, letter, theirs))
}
/// A record for each processor. How long each has worked nobody counts here: that's the difference on purpose, and `docs/windows.md` names it.
#[test]
fn a_program_hears_of_each_processor() {
    const NOBODY_COUNTS: Exceptions = &[[
        "  each has worked in the kernel false,",
        "  each has worked in the kernel true,",
    ]];
    let ends = Some("the key SOFTWARE");
    of_processors("t", "the record is", ends, NOBODY_COUNTS)
}
/// Each processor has a key, and nothing else has one. Our machine doesn't say what its processors are called, so that name has no letters: `docs/windows.md` names both.
#[test]
fn a_program_asks_a_processors_key() {
    const ONLY_PROCESSORS: Exceptions = &[
        ["the key SOFTWARE: 2\r\n", "the key SOFTWARE: 0\r\n"],
        ["  closed: 6\r\n", "  closed: 0\r\n"],
        // Two letters are room enough for none and its zero.
        [
            "    room for two letters: 0 last error 777, kind 1, its length is as before false, is 4 false, is even true, is more than the room false; written nothing false, no more than the length true, a zero is the last of it true\r\n",
            "    room for two letters: 234 last error 777, kind 1, its length is as before false, is 4 false, is even true, is more than the room true; written nothing true, no more than the length true, a zero is the last of it false\r\n",
        ],
        [
            "  and it's still there: 2\r\n  closed: 6\r\n",
            "  and it's still there: 0\r\n  closed: 0\r\n",
        ],
    ];
    let ends = Some("the program itself");
    of_processors("r", "the key SOFTWARE", ends, ONLY_PROCESSORS)
}
/// Where Windows' own libraries lie. In the image of the recording some are in a folder of their own, and each path is written as somebody has asked for it. Here all are in one folder that has
/// one name: that's the difference on purpose, and `docs/windows.md` names it.
#[test]
fn a_library_has_a_path() {
    const ONE_FOLDER: Exceptions = &[
        [
            r"ntdll.dll: 29 error 0, [C:\Windows\System32\",
            r"ntdll.dll: 29 error 0, [C:\Windows\SYSTEM32\",
        ],
        [
            r"kernel32.dll: 32 error 0, [C:\Windows\System32\",
            r"kernel32.dll: 43 error 0, [C:\Windows\SYSTEM32\forwarders\",
        ],
        [
            r"advapi32.dll: 32 error 0, [C:\Windows\System32\",
            r"advapi32.dll: 43 error 0, [C:\Windows\SYSTEM32\forwarders\",
        ],
        [
            r"asked for: 29 error 0, [C:\Windows\System32\winmm.dll?",
            r"asked for: 40 error 0, [C:\Windows\SYSTEM32\forwarders\WINMM.DLL?",
        ],
        [
            r"29 error 0, [C:\Windows\System32\",
            r"29 error 0, [C:\Windows\SYSTEM32\",
        ],
        [
            r"29 error 122, [C:\Windows\System32\",
            r"29 error 122, [C:\Windows\SYSTEM32\",
        ],
    ];
    of_processors("p", "the program itself", None, ONE_FOLDER)
}
/// Which network adapters there are. On Windows there are some, and here there is none until a machine has a network: that's the difference on purpose, and
/// `docs/windows.md` names it. Every wrong question has the answer that it has on Windows.
#[test]
fn a_question_about_adapters_goes_as_on_windows() {
    const NO_ADAPTER: &str =
        ": 232 last error 0, the length is another one false, something is written false\r\n";
    /// How each good question ends on Windows, with room for the answer and without.
    const ANSWERS: [&str; 2] = [
        ": 0 last error 0, the length is another one false, something is written true\r\n",
        ": 111 last error 0, the length is another one true, something is written false\r\n",
    ];
    const LOOKS: &str = "  an adapter of type 24 is there: true\r\n";
    const NEITHER_ELSEWHERE: &str = "  another kind of adapter has one of them: false\r\n";
    /// What it finds in an answer, for both families and for each.
    const NOTHING_TO_LOOK_AT: Exceptions = &[
        [
            "  it needs more than 64 bytes: false\r\n",
            "  it needs more than 64 bytes: true\r\n",
        ],
        ["", LOOKS],
        [
            "",
            "  it has 127.0.0.1: true, and ::1: true\r\n  one has both: true\r\n",
        ],
        ["", NEITHER_ELSEWHERE],
        ["", LOOKS],
        [
            "",
            "  it has 127.0.0.1: true, and ::1: false\r\n  one has both: false\r\n",
        ],
        ["", NEITHER_ELSEWHERE],
        ["", LOOKS],
        [
            "",
            "  it has 127.0.0.1: false, and ::1: true\r\n  one has both: false\r\n",
        ],
        ["", NEITHER_ELSEWHERE],
    ];
    alone(|| {
        let theirs = recorded("adapters").execution.stdout_raw;
        let mut theirs = but_for(theirs.as_bytes(), NOTHING_TO_LOOK_AT);
        for its in ANSWERS {
            theirs = in_the_words_of_windows(theirs, its, NO_ADAPTER)
        }
        says_all_of(&ADAPTERS, theirs)
    })
}
/// A program that names functions which we don't have, and calls none of them. It writes this, and ends with 0.
fn says_all_of(what: &'static Kept, theirs: Vec<u8>) {
    says_so_with(what, "", theirs)
}
/// The same with a word for the program.
fn says_so_with(what: &'static Kept, word: &str, theirs: Vec<u8>) {
    says_so_on(1, what, word, theirs)
}
/// The same on a machine with so many processors.
fn says_so_on(cpus: u32, what: &'static Kept, word: &str, theirs: Vec<u8>) {
    let machine = machine(cpus);
    let its = run(&machine, with_a_word(what, word));
    let text = |its| String::from_utf8(its).expect("a text");
    let (ours, theirs) = (text(its.stdout.bytes), text(theirs));
    assert_eq!(ours, theirs, "it isn't as on Windows");
    assert_eq!((its.end.how, its.end.code), (How::Exited, 0));
    nothing_is_left(machine);
}
/// What a line of `socket_options` has if ours isn't Windows' own. `docs/windows.md` names each: IPv6 and datagrams, an option that we refuse, `FIONREAD`, and that nobody can listen.
const SOCKETS_DIFFER: [&str; 6] = [
    "false error 10047",
    "false error 10044",
    "-1 error 10042, length 0, nothing is written",
    "  FIONREAD: -1 error 10045, 777",
    "a socket is missing: error 10047",
    "a listener is missing: error 10045",
];
/// Which sockets there are, which wishes go together, which addresses `bind` takes, how much room `getsockname` needs, and `ioctlsocket`. And what options and levels say that nobody knows.
#[test]
fn a_socket_before_anybody_connects() {
    alone(|| {
        let theirs = recorded("socket_options").execution.stdout_raw;
        let from = theirs.find("an option that nobody knows\r\n");
        let to = theirs.find("who shares an address, ");
        let unknown = &theirs[from.expect("it was asked")..to.expect("it was asked")];
        says_so_with(&SOCKET_OPTIONS, "u", unknown.into());
        // How many lines are as on Windows. The others say so themselves.
        for (word, same) in [("k", 21), ("b", 11), ("a", 10), ("i", 6)] {
            let machine = machine(1);
            let its = run(&machine, with_a_word(&SOCKET_OPTIONS, word));
            let ours = String::from_utf8(its.stdout.bytes).expect("a text");
            let (good, others): (Vec<_>, Vec<_>) =
                (ours.lines()).partition(|ours| theirs.lines().any(|theirs| theirs == *ours));
            for line in others {
                let is_known = SOCKETS_DIFFER.iter().any(|its| line.contains(its));
                assert!(is_known, "it isn't as on Windows: {line}")
            }
            assert_eq!(
                good.len(),
                same,
                "how many lines of {word} are as on Windows"
            );
            nothing_is_left(machine);
        }
    })
}
/// The parts of `named_pipes` in its order: the letter that asks for one alone, and how its first line begins.
const ABOUT_NAMED_PIPES: [(&str, &str); 6] = [
    ("m", "a pipe for a child, the only one of its name"),
    ("c", "nobody has made it"),
    ("w", "the server waits, and nobody has come"),
    ("s", "a server, and nobody has come"),
    ("n", "the same name in other letters"),
    ("h", "a child starts"),
];
/// The same for `pipe_operations`.
const ABOUT_OPERATIONS: [(&str, &str); 7] = [
    ("r", "5 bytes are written, and they fit in"),
    ("w", "a write of 65536 bytes"),
    ("c", "nothing waits, and all are cancelled"),
    (
        "g",
        "a read waits: 0 error 997 count 0\r\n  and one of 0 bytes",
    ),
    ("p", "a handle a second time"),
    ("e", "a child reads and writes 100000, part 1"),
    ("f", "nothing is there, and it's flushed"),
];
/// Packets that are there together have no order that somebody promises. So their lines are put in order on both sides, and nothing else is moved.
fn with_packets_in_order(text: &str) -> String {
    const A_PACKET: &str = "    the record of number ";
    let mut lines: Vec<_> = text.split_inclusive('\n').collect();
    for together in lines.chunk_by_mut(|a, b| a.starts_with(A_PACKET) && b.starts_with(A_PACKET)) {
        together.sort_unstable()
    }
    lines.concat()
}
/// **Who was faster doesn't count.** `pipe_operations` counts a thousand reads that end beside it, and doesn't wait for them. On Windows all were over by then, and here it may be fewer. So of that
/// line only this is held: no fewer have the byte of their place than are over. It's no more than that, because three of them want a 0, which was there before. `reads_in_line` waits for the
/// end, and looks at each read that is over.
fn with_all_reads_over(ours: &str) -> String {
    const ALL: &str = "1000, and have the byte of their place 1000\r\n";
    let Some((before, line)) = ours.split_once("    so many reads are over ") else {
        return ours.into();
    };
    let (line, behind) = line.split_once("\r\n").expect("a whole line");
    let (over, right) = (line.split_once(", and have the byte of their place ")).expect("both");
    let [over, right] = [over, right].map(|its| its.parse::<u32>().expect("a number"));
    assert!(
        over <= right && right <= 1000,
        "more are over than have their byte: {line}"
    );
    format!("{before}    so many reads are over {ALL}{behind}")
}
fn operations_go_on_as_on_windows(letter: &'static str, exceptions: Exceptions) {
    alone(move || {
        let theirs = part_of("pipe_operations", &ABOUT_OPERATIONS, letter);
        let theirs = but_for(with_packets_in_order(&theirs).as_bytes(), exceptions);
        let machine = machine(1);
        let its = run(&machine, with_a_word(&PIPE_OPERATIONS, letter));
        let ours = String::from_utf8(its.stdout.bytes).expect("a text");
        let theirs = String::from_utf8(theirs).expect("a text");
        assert_eq!(
            with_all_reads_over(&with_packets_in_order(&ours)),
            theirs,
            "it isn't as on Windows"
        );
        assert_eq!((its.end.how, its.end.code), (How::Exited, 0));
        nothing_is_left(machine);
    })
}
/// A read that waits, one of 0 bytes, and several in line. Who waits at the handle itself instead of an event isn't told here.
#[test]
fn a_read_goes_on_as_on_windows() {
    operations_go_on_as_on_windows(
        "r",
        &[
            // Nobody is told by the handle itself.
            [
                "  the handle: told false, 1 error 0 count 5, status 0x0 5\r\n",
                "  the handle: told true, 1 error 0 count 5, status 0x0 5\r\n",
            ],
            // Nobody is told by the handle itself.
            [
                "the same without an event: 0 error 997 count 0\r\n  5 bytes come: 1 error 777 count 5\r\n  it waited false: 0 error 1 count 777\r\n",
                "the same without an event: 0 error 997 count 0\r\n  5 bytes come: 1 error 777 count 5\r\n  it waited true: 1 error 0 count 5\r\n",
            ],
        ],
    )
}
/// A thousand reads, and all of them are over once the last one is told.
#[test]
fn reads_in_line_end_as_on_windows() {
    as_recorded(&READS_IN_LINE, How::Exited)
}
/// A write here is over at once as long as the pipe has room, and it has more than somebody asked for. Then nobody can cancel it. That's the one reason for each difference.
#[test]
fn a_write_goes_on_as_on_windows() {
    operations_go_on_as_on_windows(
        "w",
        &[
            [
                "  one byte more: 1 error 777 count 1\r\n    a while later: told true, 1 error 0 count 1, status 0x0 1\r\n",
                "  one byte more: 0 error 997 count 0\r\n    a while later: told false, 0 error 996 count 777, status 0x103 0\r\n",
            ],
            [
                "a write of 100000 bytes: 1 error 777 count 100000\r\n",
                "a write of 100000 bytes: 0 error 997 count 0\r\n",
            ],
            [
                "    the write: told true, 1 error 0 count 100000, status 0x0 100000\r\n",
                "    the write: told false, 0 error 996 count 777, status 0x103 0\r\n",
            ],
            [
                "a write of 100000 bytes: 1 error 777 count 100000\r\n  5 more behind it: 1 error 777 count 5\r\n    a while later: told true, 1 error 0 count 5, status 0x0 5\r\n",
                "a write of 100000 bytes: 0 error 997 count 0\r\n  5 more behind it: 0 error 997 count 0\r\n    a while later: told false, 0 error 996 count 777, status 0x103 0\r\n",
            ],
            [
                "a write of 100000 bytes, and nothing is read: 1 error 777 count 100000\r\n  5 more behind it: 1 error 777 count 5\r\n  the first write is cancelled: 0 error 1168\r\n    the first: told true, 1 error 0 count 100000, status 0x0 100000\r\n",
                "a write of 100000 bytes, and nothing is read: 0 error 997 count 0\r\n  5 more behind it: 0 error 997 count 0\r\n  the first write is cancelled: 1 error 777\r\n    the first: told true, 0 error 995 count 0, status 0xc0000120 0\r\n",
            ],
            [
                "    so many can be read: 1 error 777, 100005\r\n    they are read: 1 error 777, then 1 error 0 count 100005, from `a` to `b`\r\n",
                "    so many can be read: 1 error 777, 5\r\n    they are read: 1 error 777, then 1 error 0 count 5, from `b` to `b`\r\n",
            ],
            [
                "a write of 100000 bytes, and 30000 are read: 1 error 777 count 100000\r\n  5 more behind it: 1 error 777 count 5\r\n",
                "a write of 100000 bytes, and 30000 are read: 0 error 997 count 0\r\n  5 more behind it: 0 error 997 count 0\r\n",
            ],
            [
                "  the first write is cancelled: 0 error 1168\r\n    the first: told true, 1 error 0 count 100000, status 0x0 100000\r\n",
                "  the first write is cancelled: 1 error 777\r\n    the first: told true, 0 error 995 count 0, status 0xc0000120 0\r\n",
            ],
            [
                "    so many can be read: 1 error 777, 70005\r\n    they are read: 1 error 777, then 1 error 0 count 70005, from `a` to `b`\r\n",
                "    so many can be read: 1 error 777, 5\r\n    they are read: 1 error 777, then 1 error 0 count 5, from `b` to `b`\r\n",
            ],
            [
                "a write of 100000 bytes, and 60000 are read: 1 error 777 count 100000\r\n  5 more behind it: 1 error 777 count 5\r\n",
                "a write of 100000 bytes, and 60000 are read: 0 error 997 count 0\r\n  5 more behind it: 0 error 997 count 0\r\n",
            ],
            [
                "a write of 100000 bytes: 1 error 777 count 100000\r\n",
                "a write of 100000 bytes: 0 error 997 count 0\r\n",
            ],
        ],
    )
}
/// A server flushes, and the other side reads all, or goes.
#[test]
fn a_flush_is_as_on_windows() {
    operations_go_on_as_on_windows("f", &[])
}
/// libuv has a thread that reads 0 bytes, and ends that by its thread. Another one flushes at a side that is about to end.
#[test]
fn what_a_thread_waits_in_is_as_on_windows() {
    alone(|| {
        for letter in ["c", "f"] {
            let theirs = part_of("node_pipes", &ABOUT_NODES_PIPES, letter);
            says_so_on(2, &NODE_PIPES, letter, theirs.into_bytes())
        }
    })
}
/// Reads and writes of some bytes are ended by their thread. One that only stands in line isn't. What a cancelled write has put in stays there (`docs/windows.md`).
#[test]
fn a_cancel_by_thread_is_as_on_windows() {
    alone(|| {
        let theirs = recorded("pipe_edges-cancelled").execution.stdout_raw;
        let stays: Exceptions = &[
            [
                "  0 of them have been read before\r\n  the write: 0 error 995 count 0\r\n  then 1000 more come\r\n",
                "  0 of them have been read before\r\n  the write: 0 error 995 count 0\r\n  then 0 more come\r\n",
            ],
            [
                "  500 of them have been read before\r\n  the write: 0 error 995 count 0\r\n  then 500 more come\r\n",
                "  500 of them have been read before\r\n  the write: 0 error 995 count 0\r\n  then 0 more come\r\n",
            ],
        ];
        let theirs = but_for(theirs.as_bytes(), stays);
        says_so_on(2, &PIPE_EDGES, "cancelled", theirs)
    })
}
/// With a record, without one, and what nobody finds. A long write is over at once here, so there's nothing left of it to cancel.
#[test]
fn operations_are_cancelled_as_on_windows() {
    operations_go_on_as_on_windows(
        "c",
        &[
            [
                "  and a long write: 1 error 777 count 100000\r\n",
                "  and a long write: 0 error 997 count 0\r\n",
            ],
            [
                "    the write: told true, 1 error 0 count 100000, status 0x0 100000\r\n    the other side reads: 1 error 777, then 1 error 0 count 99995, from `a` to `a`\r\n",
                "    the write: told true, 0 error 995 count 0, status 0xc0000120 0\r\n    the other side reads: it waits, and was cancelled\r\n",
            ],
        ],
    )
}
/// A handle, its copy, the other side and a thread go away while something waits. There are two differences. A long write is over at once, and its bytes stay. And what a thread has begun goes on when that thread has ended.
#[test]
fn the_end_of_a_handle_or_a_thread_is_as_on_windows() {
    operations_go_on_as_on_windows(
        "g",
        &[
            [
                "  and a long write: 1 error 777 count 100000\r\n",
                "  and a long write: 0 error 997 count 0\r\n",
            ],
            [
                "    the write: told true, 1 error 0 count 100000, status 0x0 100000\r\na long write waits: 1 error 777 count 100000\r\n",
                "    the write: told true, 0 error 109 count 0, status 0xc000014b 0\r\na long write waits: 0 error 997 count 0\r\n",
            ],
            [
                "    the write: told true, 1 error 0 count 100000, status 0x0 100000\r\n",
                "    the write: told true, 0 error 109 count 0, status 0xc000014b 0\r\n",
            ],
            [
                "  and a long write: 1 error 777 count 100000\r\n",
                "  and a long write: 0 error 997 count 0\r\n",
            ],
            [
                "    the write: told true, 1 error 0 count 100000, status 0x0 100000\r\n",
                "    the write: told false, 0 error 996 count 777, status 0x103 0\r\n",
            ],
            [
                "  and a long write: 1 error 777 count 100000\r\n",
                "  and a long write: 0 error 997 count 0\r\n",
            ],
            [
                "    the write: told true, 1 error 0 count 100000, status 0x0 100000\r\n",
                "    the write: told false, 0 error 996 count 777, status 0x103 0\r\n",
            ],
            [
                "    the write: told true, 1 error 0 count 100000, status 0x0 100000\r\n",
                "    the write: told false, 0 error 996 count 777, status 0x103 0\r\n",
            ],
            [
                "a long write waits: 1 error 777 count 100000\r\n",
                "a long write waits: 0 error 997 count 0\r\n",
            ],
            [
                "    the write: told true, 1 error 0 count 100000, status 0x0 100000\r\n",
                "    the write: told false, 0 error 996 count 777, status 0x103 0\r\n",
            ],
            [
                "  and a long write: 1 error 777 count 100000\r\n",
                "  and a long write: 0 error 997 count 0\r\n",
            ],
            // It goes on after its thread.
            [
                "    the read: told false, 0 error 996 count 777, status 0x103 0\r\n",
                "    the read: told true, 0 error 995 count 0, status 0xc0000120 0\r\n",
            ],
            [
                "    the write: told true, 1 error 0 count 100000, status 0x0 100000\r\n",
                "    the write: told true, 0 error 995 count 0, status 0xc0000120 0\r\n",
            ],
            // It goes on after its thread.
            [
                "    the read: told true, 1 error 0 count 5, status 0x0 5\r\n",
                "    the read: told true, 0 error 995 count 0, status 0xc0000120 0\r\n",
            ],
            [
                "    the other side reads: 1 error 777, then 1 error 0 count 100000, from `a` to `a`\r\n",
                "    the other side reads: it waits, and was cancelled\r\n",
            ],
            [
                "    the write: told true, 1 error 0 count 100000, status 0x0 100000\r\n",
                "    the write: told true, 0 error 995 count 0, status 0xc0000120 0\r\n",
            ],
            [
                "  and a long write: 1 error 777 count 100000\r\n",
                "  and a long write: 0 error 997 count 0\r\n",
            ],
            // It goes on after its thread.
            [
                "    the read: told false, 0 error 996 count 777, status 0x103 0\r\n",
                "    the read: told true, 0 error 995 count 0, status 0xc0000120 0\r\n",
            ],
            [
                "    the write: told true, 1 error 0 count 100000, status 0x0 100000\r\n",
                "    the write: told true, 0 error 995 count 0, status 0xc0000120 0\r\n",
            ],
            // It goes on after its thread.
            [
                "    the read: told true, 1 error 0 count 5, status 0x0 5\r\n",
                "    the read: told true, 0 error 995 count 0, status 0xc0000120 0\r\n",
            ],
            [
                "    the other side reads: 1 error 777, then 1 error 0 count 100000, from `a` to `a`\r\n",
                "    the other side reads: it waits, and was cancelled\r\n",
            ],
            [
                "    the write: told true, 1 error 0 count 100000, status 0x0 100000\r\n",
                "    the write: told true, 0 error 995 count 0, status 0xc0000120 0\r\n",
            ],
            [
                "    a packet: 1 error 777 count 100000 key 7, the record of number 2, status 0x0 100000\r\n",
                "    a packet: 0 error 995 count 0 key 7, the record of number 2, status 0xc0000120 0\r\n",
            ],
            // It goes on after its thread.
            [
                "    a second one: 1 error 777 count 5 key 7, the record of number 1, status 0x0 5\r\n",
                "    a second one: 0 error 995 count 0 key 7, the record of number 1, status 0xc0000120 0\r\n",
            ],
        ],
    )
}
/// Which operations send a packet, and what's in it. A long write is over at once here, nobody is told by the handle itself, and an operation's status is there before somebody takes its packet.
#[test]
fn a_port_hears_of_operations_as_on_windows() {
    operations_go_on_as_on_windows(
        "p",
        &[
            [
                "a long write waits: 1 error 777 count 100000\r\n",
                "a long write waits: 0 error 997 count 0\r\n",
            ],
            [
                "  30000 are read: 1 error 777, then 1 error 0 count 30000, from `a` to `a`\r\n    the packet: 1 error 777 count 100000 key 1, the record of number 1, status 0x0 100000\r\n  the rest: 1 error 777, then 1 error 0 count 70000, from `a` to `a`\r\n",
                "  30000 are read: 1 error 777, then 1 error 0 count 30000, from `a` to `a`\r\n",
            ],
            [
                "",
                "  the rest: 1 error 777, then 1 error 0 count 70000, from `a` to `a`\r\n    the packet: 1 error 777 count 100000 key 1, the record of number 1, status 0x0 100000\r\n",
            ],
            // The status is there before the packet.
            [
                "  the third is over: true\r\n",
                "  the third is over: false\r\n",
            ],
            [
                "  and a long write: 1 error 777 count 100000\r\n",
                "  and a long write: 0 error 997 count 0\r\n",
            ],
            [
                "    the record of number 2, count 100000 key 2 status 0x0\r\n",
                "    the record of number 2, count 0 key 2 status 0xc0000120\r\n",
            ],
            // Nobody is told by the handle itself.
            [
                "    the handle is told false\r\n",
                "    the handle is told true\r\n",
            ],
            // Nobody is told by the handle itself.
            [
                "    the handle is told false\r\n",
                "    the handle is told true\r\n",
            ],
            // Nobody is told by the handle itself.
            [
                "    the handle is told false\r\n",
                "    the handle is told true\r\n",
            ],
            // Nobody is told by the handle itself.
            [
                "    the handle is told false\r\n",
                "    the handle is told true\r\n",
            ],
        ],
    )
}
/// A child reads and writes with a port. It ends with 9 here, because its write of 100,000 bytes doesn't wait, and it takes that for a mistake. All its bytes stay for the reader.
#[test]
fn a_child_goes_and_leaves_its_operations_as_on_windows() {
    operations_go_on_as_on_windows(
        "e",
        &[
            [
                "  it hears 1 byte: 0 error 232 count 0\r\n  it ended with 9\r\n  so many can be read: 1 error 777, 80000\r\n  a read: 1 error 777, then 1 error 0 count 80000, from `a` to `a`\r\n",
                "  it hears 1 byte: 1 error 777 count 1\r\n  it ended with 5\r\n  so many can be read: 0 error 109, 777\r\n  a read: 0 error 109\r\n",
            ],
            [
                "  it ended with 9\r\n  so many can be read: 1 error 777, 80000\r\n  a read: 1 error 777, then 1 error 0 count 80000, from `a` to `a`\r\n",
                "  it ended with 7\r\n  so many can be read: 0 error 109, 777\r\n  a read: 0 error 109\r\n",
            ],
        ],
    )
}
const MORE_ABOUT_THEM: [(&str, &str); 5] = [
    ("a", "nobody has come"),
    ("g", "somebody has come and written 5 bytes"),
    ("t", "a pipe with a time of 3 seconds"),
    ("d", "a server that only reads"),
    ("n", "somebody waits for ever, the server goes"),
];
/// One part of a recording: from its first line up to that of the next part.
fn part_of(name: &str, parts: &[(&str, &str)], letter: &str) -> String {
    let theirs = recorded(name).execution.stdout_raw;
    let nth = parts.iter().position(|(its, _)| *its == letter);
    let nth = nth.expect("a letter");
    // Each part begins behind the one before it.
    let begins = |upto: usize| {
        (parts[1..=upto].iter()).fold(0, |from, (_, begins)| {
            let at = theirs[from..].find(&format!("\n{begins}"));
            from + at.expect(begins) + 1
        })
    };
    let end = if nth + 1 < parts.len() {
        begins(nth + 1)
    } else {
        theirs.len()
    };
    theirs[begins(nth)..end].to_string()
}
fn pipes_are_as_on_windows(letter: &'static str, exceptions: Exceptions) {
    alone(move || {
        let theirs = part_of("named_pipes", &ABOUT_NAMED_PIPES, letter);
        says_so_with(&NAMED_PIPES, letter, but_for(theirs.as_bytes(), exceptions))
    })
}
fn more_of_them_is_as_on_windows(letter: &'static str) {
    alone(move || {
        let theirs = part_of("named_pipes_more", &MORE_ABOUT_THEM, letter);
        says_so_with(&NAMED_PIPES_MORE, letter, theirs.into_bytes())
    })
}
/// Who may make how many pipes of one name.
#[test]
fn a_pipe_with_a_name_is_made_as_on_windows() {
    pipes_are_as_on_windows("m", &[])
}
/// Who may come to one, who waits for one, and what each side hears when the other goes.
#[test]
fn somebody_comes_to_a_pipe_as_on_windows() {
    pipes_are_as_on_windows("c", &[])
}
/// What the calls say of each side. A read that waits takes no room here.
#[test]
fn a_side_of_a_pipe_is_described_as_on_windows() {
    pipes_are_as_on_windows("s", &[["left 65536", "left 65526"]])
}
/// What a new program finds of its `STARTUPINFOW`: a block of any length, every number and every flag as its maker has given them, and its own file as the title.
///
/// Where a block lies is no promise: on Windows it's right behind something else, and here at a multiple of 8. So nobody compares that. What else differs is in `docs/windows.md`.
#[test]
fn a_new_program_finds_its_start_information_as_on_windows() {
    const HAS_ITS_OWN: &str = "the one that was given no, the program's file yes\r\n";
    alone(|| {
        let theirs = recorded("start_info").execution.stdout_raw;
        let (before, word) = theirs
            .split_once("a word in lpReserved:\r\n")
            .expect("the last question");
        assert!(word.contains("the one that was given yes"), "{word}");
        let theirs = format!("{before}a word in lpReserved:\r\n  it doesn't start, error 1\r\n");
        let theirs = but_for(
            theirs.as_bytes(),
            &[
                [
                    "no handle goes along:\r\n  it doesn't start, error 1\r\n",
                    "no handle goes along:\r\n  it ends with 0x2801\r\n",
                ],
                ["\r\na title:\r\n", "\r\na title:\r\n"],
                [
                    HAS_ITS_OWN,
                    "the one that was given yes, the program's file no\r\n",
                ],
            ],
        );
        let machine = machine(1);
        let its = run(&machine, with_a_word(&START_INFO, ""));
        let but_the_place = |all: Vec<u8>| {
            let all = String::from_utf8(all).expect("a text");
            all.replace("at a multiple of 8 yes", "somewhere")
                .replace("at a multiple of 8 no", "somewhere")
        };
        assert_eq!(but_the_place(its.stdout.bytes), but_the_place(theirs));
        assert_eq!((its.end.how, its.end.code), (How::Exited, 0));
        nothing_is_left(machine);
    })
}
/// A child gets four pipes with a name, and hears of them in the block for its C library, as libuv does it. All of it goes both ways then, until the child has ended.
#[test]
fn a_child_has_its_pipes_as_on_windows() {
    pipes_are_as_on_windows("h", &[])
}
/// Which names a pipe can have. The list of all pipes can't be opened here (`docs/windows.md`).
#[test]
fn a_pipe_has_a_name_as_on_windows() {
    const NO: &str = "  it's opened: false error 1\r\n";
    const YES: &str = "  it's opened: true error 0\r\n";
    pipes_are_as_on_windows(
        "n",
        &[
            [
                "only `\\\\.\\pipe\\`: false error 123\r\n  it's opened: false error 1\r\n",
                "only `\\\\.\\pipe\\`: false error 123\r\n  it's opened: true error 0\r\n",
            ],
            [NO, YES],
            [
                "the folder `\\\\.\\pipe\\`: false error 1\r\nthe folder `\\\\.\\pipe`: false error 1\r\n",
                "the folder `\\\\.\\pipe\\`: true error 0\r\n  the first part of the list: 0x0\r\n  at its end: 0x80000006\r\n  my pipe is in it, with the attributes 0x80\r\nthe folder `\\\\.\\pipe`: true error 0\r\n  the first part of the list: 0xc000000d\r\n  at its end: 0xc000000d\r\n  my pipe isn't in it\r\n",
            ],
        ],
    )
}
/// How long somebody waits for a name who doesn't say it, and who hears what when servers come and go. It takes 13 seconds, because the program waits so long.
#[test]
fn somebody_waits_for_a_name_as_on_windows() {
    more_of_them_is_as_on_windows("t")
}
#[test]
fn a_wrong_direction_is_heard_first_as_on_windows() {
    more_of_them_is_as_on_windows("d")
}
#[test]
fn a_name_that_comes_again_is_another_one_as_on_windows() {
    more_of_them_is_as_on_windows("n")
}
/// Somebody has come and gone, or nobody has come yet.
#[test]
fn a_server_alone_hears_what_windows_says() {
    more_of_them_is_as_on_windows("a")
}
/// The other side has written, and goes.
#[test]
fn a_server_hears_that_the_other_has_gone_as_on_windows() {
    more_of_them_is_as_on_windows("g")
}
/// The part of `child_ends.exe` with this letter, as far as `which` takes it. It also starts itself.
fn child_ends(machine: &Machine, letter: &str, which: fn(&str) -> String) -> [String; 2] {
    let its = run(machine, with_a_word(&CHILD_ENDS, letter));
    let ours = String::from_utf8(its.stdout.bytes).expect("a text");
    let theirs = recorded("child_ends").decode_stdout();
    let theirs = String::from_utf8(theirs.expect("what Windows wrote")).expect("a text");
    [ours, theirs].map(|text| which(&text))
}
/// Who is in a job, who ends with it, with which code, and which limits there are. Windows started the program inside of a job, and nobody does that here.
#[test]
fn jobs_are_as_on_windows() {
    alone(|| {
        let machine = machine(2);
        let until_the_names = |text: &str| {
            let its = text.split("NeedCurrentDirectory").next();
            its.expect("at least nothing").to_string()
        };
        let [ours, theirs] = child_ends(&machine, "j", until_the_names);
        let at_first = |is| format!("this program is in somebody's job at its start: {is}\r\n");
        let ours = ours.strip_prefix(&at_first("no")).expect("nobody's");
        let theirs = theirs.strip_prefix(&at_first("yes")).expect("somebody's");
        assert!(theirs.lines().count() > 80, "nothing is compared");
        assert_eq!(ours, theirs, "what Windows says of jobs");

        // Each wrong handle, and none at all.
        let about_jobs = |text: &str| {
            let its = text
                .lines()
                .filter(|line| line.contains("JobObject for") || line.contains("ToJobObject with"));
            its.flat_map(|line| [line, "\n"]).collect()
        };
        let [ours, theirs] = child_ends(&machine, "x", about_jobs);
        assert_eq!(theirs.lines().count(), 6, "nothing is compared");
        assert_eq!(ours, theirs, "a wrong handle, or none");
        nothing_is_left(machine);
    })
}
/// The lines from the one that begins with `from` up to the one that begins with `to`.
fn between(text: &str, from: &str, to: &str) -> String {
    let its = text.lines().skip_while(|line| !line.starts_with(from));
    let its = its.take_while(|line| !line.starts_with(to));
    its.flat_map(|line| [line, "\n"]).collect()
}
/// A function is called in the waiting thread, once or again and again, with a time and without. `child_ends.exe` ends here at its first question about a function that is called anywhere: we refuse
/// that. `waits_called.exe` asks what comes behind it, and has to write what Windows has written for the waiting thread.
#[test]
fn registered_waits_are_as_on_windows() {
    alone(|| {
        let machine = machine(2);
        let [ours, theirs] = child_ends(&machine, "w", |text| {
            between(
                text,
                "called once, in the waiting thread",
                "called once, anywhere",
            )
        });
        assert_eq!(theirs.lines().count(), 17, "nothing is compared");
        assert_eq!(ours, theirs, "functions are called");

        let its = run(&machine, with_a_word(&WAITS_CALLED, ""));
        let ours = String::from_utf8(its.stdout.bytes).expect("a text");
        let theirs = recorded("child_ends").decode_stdout();
        let theirs = String::from_utf8(theirs.expect("what Windows wrote")).expect("a text");
        let theirs = between(&theirs, "a child, as libuv", "UnregisterWait, anywhere");
        assert!(theirs.lines().count() > 35, "nothing is compared");
        assert_eq!(ours.replace("\r\n", "\n"), theirs, "waits are taken back");

        // A wrong handle, and none at all. Windows ends the program for the first two. Here every handle can be waited for, and a number that is none is an error.
        let [ours, theirs] = child_ends(&machine, "x", |text| {
            let its = text.lines().filter(|line| {
                line.contains("WaitForSingleObject for") || line.contains("of nothing")
            });
            its.flat_map(|line| [line, "\n"]).collect()
        });
        assert_eq!(theirs.lines().count(), 5, "nothing is compared");
        let theirs = theirs
            .replacen("it ends the program with 0xc000070a", "yes", 1)
            .replacen("it ends the program with 0xc000070a", "no, error 6", 1);
        assert_eq!(ours, theirs, "a wrong handle, or none");
        nothing_is_left(machine);
    })
}
/// The list waits at a copy of its own. A function can't wait for itself. There can be 448 waits, and the call that wants one more fails; afterwards there is room for as many again.
#[test]
fn registered_waits_keep_what_our_page_says() {
    alone(|| {
        let machine = machine(2);
        let its = run(&machine, with_a_word(&WAITS_CALLED, "m"));
        let ours = String::from_utf8(its.stdout.bytes).expect("a text");
        let full = "as many as there can be:\r\n  448, then no, error 1450; taken back 448\r\n";
        let expected = [
            "the program closes its handle, and something else gets the number:\r\n",
            "  the same number: yes, calls 0\r\n",
            "  then the first one is set: calls 1\r\n",
            "  taken back: yes, and once more: no, error 6\r\n",
            "a function takes its own wait back, and wants to wait for that:\r\n",
            "  no, error 997\r\n",
            "anywhere: no, error 1\r\n",
            full,
            full,
        ];
        assert_eq!(ours, expected.concat());
        assert_eq!((its.end.how, its.end.code), (How::Exited, 0));
        nothing_is_left(machine);
    })
}
/// The parts of `node_pipes` in its order. The one with `b` isn't compared: a question doesn't stand behind a read here (`docs/windows.md`).
const ABOUT_NODES_PIPES: [(&str, &str); 6] = [
    ("q", "an item, no flag"),
    ("c", "a read of 0 bytes, a child's side"),
    ("f", "a flush, a child's side"),
    ("s", "the child reads, and nobody has come"),
    ("b", "beside a read of 0 bytes"),
    ("x", "each by a program of its own"),
];
/// One part of `node_pipes.exe`, what Windows says there, and only the lines that `which` takes.
fn node_pipes(machine: &Machine, letter: &str, which: fn(&str) -> String) -> [String; 2] {
    let its = run(machine, with_a_word(&NODE_PIPES, letter));
    let ours = String::from_utf8(its.stdout.bytes).expect("a text");
    assert_eq!((its.end.how, its.end.code), (How::Exited, 0), "{ours}");
    let theirs = part_of("node_pipes", &ABOUT_NODES_PIPES, letter);
    [ours, theirs].map(|text| which(&text))
}
/// Each function has a thread of its own, so none waits for another. A person ran the part with 600 on Windows (`docs/oracle/RUNBOOK.md`), and these are its lines.
#[test]
fn functions_of_the_pool_run_beside_each_other() {
    alone(|| {
        let machine = machine(2);
        let [ours, theirs] = node_pipes(&machine, "q", str::to_string);
        assert_eq!(theirs.lines().count(), 14, "nothing is compared");
        assert_eq!(ours, theirs, "functions of the pool");

        let its = run(&machine, with_a_word(&NODE_PIPES, "l"));
        let expected = [
            "600 that wait, for a long time:\r\n",
            "  queued 600, so many run at once 600, in so many threads 600\r\n",
            "  over 600, and each ran once yes\r\n",
        ];
        assert_eq!(its.stdout.bytes, expected.concat().as_bytes());
        nothing_is_left(machine);
    })
}
/// Which flags are taken, what happens without a function, an item that ends its thread or its program, and a program that ends before its items. Then the state of what is no pipe, and a cancel of what is no thread, or of the thread itself.
#[test]
fn what_may_end_a_program_is_as_on_windows() {
    alone(|| {
        let machine = machine(2);
        let [ours, theirs] = node_pipes(&machine, "x", str::to_string);
        assert_eq!(theirs.lines().count(), 33, "nothing is compared");
        assert_eq!(ours, theirs, "items, no pipe, and no thread that waits");
        nothing_is_left(machine);
    })
}
/// What our kernel answers about a side of a pipe. `docs/windows.md` has the rest: a server that only writes may ask too much here, an end of `CreatePipe` says only what may be done with it, and a
/// name stays when its server has gone.
fn what_we_say_of_a_side(text: &str) -> String {
    let (mut heading, mut who) = ("", "");
    let mut its = String::new();
    for line in text.lines() {
        if !line.starts_with(' ') {
            heading = line
        } else if line.contains(": the state: ") {
            who = line
        }
        let is_its_own = heading.ends_with("CreatePipe:");
        let only_writes = heading.starts_with("the child reads") && who.contains("our side");
        let says_all = !is_its_own && !only_writes;
        let counts = if let Some((_, sets)) = line.split_once("; it's set: ") {
            if says_all { line } else { sets }
        } else if let Some((rights, _)) = line.split_once("; the name: ") {
            if says_all && !who.contains("has gone") {
                line
            } else {
                rights
            }
        } else if says_all || !line.starts_with(' ') {
            line
        } else {
            continue;
        };
        its.extend([counts, "\n"])
    }
    its
}
/// The A form of the state says what the W form says, and libuv finds that a new pipe waits. It asks whatever pipe it's given for its rights.
#[test]
fn a_childs_pipes_are_described_as_on_windows() {
    alone(|| {
        let machine = machine(2);
        let [ours, theirs] = node_pipes(&machine, "s", what_we_say_of_a_side);
        let all = |what: &str| theirs.lines().filter(|line| line.contains(what)).count();
        let compared = [all("rights: "), all("; W: "), all("local: ")];
        assert_eq!(compared, [16, 7, 7], "nothing is compared");
        // The reader has gone, and five bytes are lost with it. Here they still count as unread.
        let [now, gone] = ["left 65536, state 4", "left 65531, state 4"];
        let (before, last) = theirs.rsplit_once(now).expect("the last one");
        let theirs = [before, gone, last].concat();
        assert_eq!(ours, theirs, "what a side says of itself");
        nothing_is_left(machine);
    })
}
#[test]
fn a_programs_file_is_found_and_named_as_on_windows() {
    alone(|| {
        let machine = machine(1);
        let the_question = |text: &str| {
            let its = text
                .lines()
                .skip_while(|line| !line.starts_with("NeedCurrentDirectory"));
            let its = its.take_while(|line| !line.starts_with("the name of"));
            its.flat_map(|line| [line, "\n"]).collect()
        };
        let [ours, theirs] = child_ends(&machine, "n", the_question);
        assert_eq!(theirs.lines().count(), 24, "nothing is compared");
        assert_eq!(ours, theirs, "where a program is looked for");

        let [ours, theirs] = child_ends(&machine, "n", |text| {
            between(text, "the name of", "called once")
        });
        assert_eq!(theirs.lines().count(), 6, "nothing is compared");
        assert_eq!(ours, theirs, "what a program's file is called");
        let [ours, theirs] = child_ends(&machine, "x", |text| {
            let its = text.lines().filter(|line| line.contains("BaseNameW for"));
            its.flat_map(|line| [line, "\n"]).collect()
        });
        assert_eq!(theirs.lines().count(), 2, "nothing is compared");
        assert_eq!(ours, theirs, "no room, and nobody");
        nothing_is_left(machine);
    })
}
/// What each part of [`NODE_AGAIN`] is about, and how it begins.
const ABOUT_NODE_AGAIN: [(&str, &str); 4] = [
    ("c", "code page 0, and"),
    ("w", "in English, error 0"),
    ("p", "itself by its number"),
    ("m", "a name that nobody has"),
];
fn node_goes_on_as_on_windows(letter: &'static str, exceptions: Exceptions) {
    alone(move || {
        let theirs = part_of("node_again", &ABOUT_NODE_AGAIN, letter);
        says_so_with(&NODE_AGAIN, letter, but_for(theirs.as_bytes(), exceptions))
    })
}
/// Whether a letter was replaced as a text became narrow.
#[test]
fn a_program_hears_of_a_replaced_letter_as_on_windows() {
    node_goes_on_as_on_windows("c", &[])
}
/// `docs/windows.md` has each difference: a program that has ended, whoever starts the first one, and what `NtQueryInformationProcess` says of another program.
#[test]
fn a_program_is_found_by_its_number_as_on_windows() {
    node_goes_on_as_on_windows(
        "p",
        &[
            [
                "at 0x103, a number true, a maker false",
                "at 0x103, a number true, a maker true",
            ],
            ["nobody knows: 0xc0000002", "nobody knows: 0xc0000003"],
            [
                "may ask: 0xc0000002, its number false, its maker false",
                "may ask: 0x0, its number true, its maker true",
            ],
            [
                "a little: 0xc0000002, its number false, its maker false",
                "a little: 0x0, its number true, its maker true",
            ],
            ["only wait: 0xc0000002", "only wait: 0xc0000022"],
            [
                "after its end: no, error 87, for Node 0\r\n",
                "after its end: yes, error 777, its code is 5, a wait says 0, for Node 1\r\n  end it by its number: 0 error 5\r\n",
            ],
            ["the same as before: false", "the same as before: true"],
            [
                "after its end: no, error 87, for Node 0\r\n",
                "after its end: yes, error 777, its code is 7, a wait says 0, for Node 1\r\n  end it by its number: 0 error 5\r\n",
            ],
            [
                "of itself 0xc0000002, and stands at 0",
                "of itself 0x0, and stands at 7",
            ],
        ],
    )
}
/// Nobody has shared memory here, and no name is looked at.
#[test]
fn nobody_has_shared_memory_as_on_windows() {
    node_goes_on_as_on_windows(
        "m",
        &[
            [
                "without letters: there false, error 2",
                "without letters: there false, error 6",
            ],
            [
                "no name: there false, error 2",
                "no name: there false, error 87",
            ],
            [
                "with a backslash: there false, error 2",
                "with a backslash: there false, error 3",
            ],
            [
                "has the name: there false, error 2",
                "has the name: there false, error 6",
            ],
        ],
    )
}
/// The words are our own, so how many there are doesn't count, nor what they end with before the point. These questions don't count either: words that nobody has written here,
/// room that is exactly right for Windows' words, and the second question about another language.
#[test]
fn the_words_for_an_error_come_in_bytes_as_on_windows() {
    alone(|| {
        let counts = |line: &&str| {
            let without = [
                "in English, error 1813:",
                "with room for ",
                "the words for error 193 ",
                "in a language that nobody has, error 9999:",
                "in a block, in German,",
            ];
            !without.iter().any(|its| line.starts_with(its))
        };
        // Each number that says how long the words are, and the letter before their point.
        let without_lengths = |line: &str| {
            let (question, answer) = line.split_once(": ").expect("an answer");
            let mut words: Vec<_> = answer.split(' ').collect();
            for nth in 0..words.len() {
                let is_a_length = words.get(nth + 1) == Some(&"bytes,")
                    || nth > 0 && (words[nth - 1] == "zero" || words[nth - 1] == "W:")
                    || words[nth].starts_with('[') && line.starts_with("on one line");
                if is_a_length {
                    words[nth] = "?"
                }
            }
            format!("{question}: {}", words.join(" "))
        };
        // From here on the program brings the text itself, and nobody has written that.
        let of = |all: &str| {
            let (its, _) = all.split_once("a number put in:").expect("its own texts");
            its.lines()
                .filter(counts)
                .map(without_lengths)
                .collect::<Vec<_>>()
        };
        let machine = machine(2);
        let its = run(&machine, with_a_word(&NODE_AGAIN, "w"));
        assert_eq!((its.end.how, its.end.code), (How::Exited, 0));
        nothing_is_left(machine);
        let ours = String::from_utf8(its.stdout.bytes).expect("a text");
        let theirs = part_of("node_again", &ABOUT_NODE_AGAIN, "w");
        assert_eq!(of(&ours), of(&theirs), "it isn't as on Windows");
    })
}
