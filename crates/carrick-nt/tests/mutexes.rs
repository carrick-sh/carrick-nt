//! Mutexes, from a program's own calls. What several threads do that wait for one already, `carrick-guest-nt` asks.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[macro_use]
mod ours;
use carrick::How;
use carrick_nt::{Parameters, Program};
use carrick_nt_abi::{NtServiceId, NtStatus};
use carrick_wire::bytes_of;
use common::*;
use ours::*;

const OK: NtStatus = NtStatus::STATUS_SUCCESS;
const LEFT: NtStatus = NtStatus::STATUS_ABANDONED_WAIT_0;
const NOT_OWNED: NtStatus = NtStatus::STATUS_MUTANT_NOT_OWNED;
const NO_HANDLE: NtStatus = NtStatus::STATUS_INVALID_HANDLE;
const FOR_EVER: u64 = u32::MAX as u64;
/// The handles that a program gets here, one after the other.
const HANDLES: [u64; 4] = [16, 20, 24, 28];

fn mutex(is_owned: u64) -> Asks {
    asks(NtServiceId::MakesMutex, [is_owned, 0, 0, 0])
}
/// Its name is at this address.
fn named(is_owned: u64, name: u64, units: u64, is_global: u64) -> Asks {
    asks(NtServiceId::MakesMutex, [is_owned, name, units, is_global])
}
fn wait(object: u64, milliseconds: u64) -> Asks {
    asks(NtServiceId::WaitsForOne, [object, milliseconds])
}
fn let_go(mutex: u64) -> Asks {
    asks(NtServiceId::LetsMutexGo, [mutex])
}
fn close(handle: u64) -> Asks {
    asks(NtServiceId::NtClose, [handle])
}
fn copy(handle: u64) -> Asks {
    asks(NtServiceId::CopiesHandle, [handle])
}

// It takes the mutex whose handle it got, and ends.
code!(
    takes_and_ends,
    "mov r10, rcx",
    "xor edx, edx",
    "mov eax, 14",
    "syscall",
    "mov r10, rax",
    "mov rdx, rax",
    "mov eax, 12",
    "syscall",
    "ud2",
);
/// Whoever hears of a thread's end finds its mutexes at once, and hears that it has left them.
#[test]
fn a_mutex_is_free_before_its_owner_has_ended() {
    alone(|| {
        let [mutex_, thread, event, _] = HANDLES;
        let (what, all) = beside_with(
            &[],
            takes_and_ends(),
            bytes_of_words(&[event, mutex_]).as_slice(),
            || {
                vec![
                    mutex(0),
                    make([mutex_, 0]),
                    asks(NtServiceId::MakesEvent, [0, 0]),
                    wait(thread, FOR_EVER),
                    wait(mutex_, 0),
                    wait(mutex_, 0),
                    let_go(mutex_),
                    let_go(mutex_),
                    let_go(mutex_),
                    // Once more, and the mutex is the second of two.
                    close(thread),
                    make([mutex_, 0]),
                    wait(thread, FOR_EVER),
                    asks(NtServiceId::WaitsForAny, [2, BLOCKS, 0]),
                    asks(NtServiceId::WaitsForAny, [2, BLOCKS, 0]),
                ]
            },
        );
        let machine = machine(2);
        let found = found(&all, run(&machine, what));
        expect(
            &found,
            &[
                (OK, "a mutex"),
                (OK, "a thread"),
                (OK, "an event"),
                (OK, "it has ended"),
                (
                    LEFT,
                    "its mutex isn't free yet, or nobody says that it was left",
                ),
                (OK, "only the first one hears that"),
                (OK, "it has it twice"),
                (OK, "it has it twice"),
                (NOT_OWNED, "it hasn't got it any more"),
                (OK, "its handle"),
                (OK, "a thread"),
                (OK, "it has ended"),
                (
                    LEFT,
                    "its mutex isn't free yet, or nobody says that it was left",
                ),
                (OK, "only the first one hears that"),
            ],
        );
        let which = [found.more[12][0], found.more[13][0]];
        assert_eq!(which, [1, 1], "which one it was");
        assert_eq!(found.end, DONE);
        nothing_is_left(machine);
    })
}
fn bytes_of_words(all: &[u64]) -> Vec<u8> {
    all.iter().flat_map(bytes_of).copied().collect()
}

/// A name belongs to its handles, and the last one takes it along, even if a thread has the mutex. What Windows says of names is in
/// `rust_names.json`. It wasn't asked about a mutex that somebody has and nobody has a handle of.
#[test]
fn a_name_goes_with_its_last_handle() {
    alone(|| {
        const NAMES: &str = "one name";
        const LEN: u64 = NAMES.len() as u64;
        let [first, second, third, _] = HANDLES;
        let one = |is_owned| named(is_owned, BLOCKS, LEN, 0);
        let all = [
            one(0),
            one(1),
            // Its maker doesn't have it, because it was there.
            let_go(second),
            wait(first, 0),
            let_go(second),
            // Another name, the same name for all sessions, and none at all.
            named(0, BLOCKS, LEN - 1, 0),
            close(third),
            named(0, BLOCKS, LEN, 1),
            close(third),
            named(0, BLOCKS, 0, 0),
            close(third),
            // A copy is a handle like others.
            copy(first),
            close(first),
            close(second),
            one(1),
            close(third),
            // It's the last one now, and nobody has the mutex.
            wait(first, 0),
            close(first),
            // This thread has the last one still, and can't find it any more.
            one(0),
            let_go(first),
            close(first),
            // What can't be a name.
            named(0, BLOCKS, 261, 0),
            named(0, BLOCKS, 260, 0),
            named(0, 0x10, 1, 0),
            close(first),
            let_go(first),
            // Its maker has this one, and the program ends with it.
            one(1),
            wait(first, 0),
        ];
        let units: Vec<u16> = NAMES.encode_utf16().collect();
        let words: Vec<u64> = (units.chunks(4))
            .map(|some| (some.iter().rev()).fold(0, |word, unit| word << 16 | u64::from(*unit)))
            .collect();
        let machine = machine(1);
        let found = found(&all, run(&machine, calls_with(&all, &words)));
        expect(
            &found,
            &[
                (OK, "a name"),
                (OK, "the same name"),
                (NOT_OWNED, "whoever finds a mutex has it"),
                (OK, "it's free"),
                (OK, "both handles are for the same one"),
                (OK, "another name"),
                (OK, "its handle"),
                (OK, "a name for all sessions"),
                (OK, "its handle"),
                (OK, "no name"),
                (OK, "its handle"),
                (OK, "a copy"),
                (OK, "the first handle"),
                (OK, "the second handle"),
                (OK, "the copy keeps the name"),
                (OK, "the copy"),
                (OK, "it's free"),
                (OK, "the last handle"),
                (OK, "a new one"),
                (NOT_OWNED, "it isn't the old one"),
                (OK, "its handle"),
                (NtStatus::STATUS_NAME_TOO_LONG, "a name that is too long"),
                (OK, "the longest name"),
                (NtStatus::STATUS_ACCESS_VIOLATION, "a name that isn't there"),
                (OK, "its handle"),
                (NO_HANDLE, "a closed handle"),
                (OK, "one that its maker has"),
                (OK, "its owner takes it again"),
            ],
        );
        let was_there = [0, 1, 5, 7, 9, 14, 18, 22, 26].map(|nth| found.more[nth][1]);
        assert_eq!(
            was_there,
            [0, 1, 0, 0, 0, 1, 0, 0, 0],
            "whose name was there"
        );
        assert_eq!(found.end, DONE);
        nothing_is_left(machine);
    })
}

// A thread takes a mutex and ends. Then the program looks at the mutex alone, and again after a second such thread, behind an event that isn't
// set. The exit code has both answers, 16 bits each.
file!(
    a_left_mutex_file,
    [
        50 "CreateMutexW",
        51 "CreateThread",
        52 "WaitForSingleObject",
        53 "WaitForMultipleObjects",
        54 "CreateEventW",
        55 "ExitProcess",
        56 "ReleaseMutex",
    ],
    "sub rsp, 0x58",
    "xor ecx, ecx",
    "xor edx, edx",
    "xor r8d, r8d",
    "call qword ptr [rip + 50f]",
    "mov rbx, rax",
    "mov [rsp + 0x48], rax",
    "xor ecx, ecx",
    "xor edx, edx",
    "xor r8d, r8d",
    "xor r9d, r9d",
    "call qword ptr [rip + 54f]",
    "mov [rsp + 0x40], rax",
    "call 22f",
    "mov rcx, rbx",
    "xor edx, edx",
    "call qword ptr [rip + 52f]",
    "mov esi, eax",
    "mov rcx, rbx",
    "call qword ptr [rip + 56f]",
    "call 22f",
    "mov ecx, 2",
    "lea rdx, [rsp + 0x40]",
    "xor r8d, r8d",
    "xor r9d, r9d",
    "call qword ptr [rip + 53f]",
    "shl esi, 16",
    "lea ecx, [rsi + rax]",
    "call qword ptr [rip + 55f]",
    "ud2",
    // It waits until such a thread has ended.
    "22: sub rsp, 0x38",
    "xor ecx, ecx",
    "xor edx, edx",
    "lea r8, [rip + 23f]",
    "mov r9, rbx",
    "mov qword ptr [rsp + 0x20], 0",
    "mov qword ptr [rsp + 0x28], 0",
    "call qword ptr [rip + 51f]",
    "mov rcx, rax",
    "mov edx, -1",
    "call qword ptr [rip + 52f]",
    "add rsp, 0x38",
    "ret",
    "23: sub rsp, 0x28",
    "xor edx, edx",
    "call qword ptr [rip + 52f]",
    "add rsp, 0x28",
    "ret",
);
/// 0x80 alone is what `waits_many.json` has. For one of several, Microsoft's page adds its place.
#[test]
fn a_left_mutex_through_kernel32() {
    alone(|| {
        let machine = machine(1);
        let what = Program::new(a_left_mutex_file()).expect("it can start");
        let what = what.launch(&Parameters::default()).expect("it can start");
        let end = run(&machine, what).end;
        assert_eq!(end.how, How::Exited);
        assert_eq!(end.code, 0x80 << 16 | 0x81, "{:#x}", end.code);
        nothing_is_left(machine);
    })
}
