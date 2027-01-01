//! How many records and packets a container can have, all of its programs together. The numbers are our own (`docs/windows.md`), so no program
//! asks real Windows about them.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[macro_use]
mod ours;
use carrick::{LaunchSpec, Machine, Output, Running, Stdio};
use carrick_arch::{PAGE, Rights};
use carrick_nt::Folder;
use carrick_nt_abi::{
    FileRights, GuestVa, NewNamedPipe, NtServiceId, NtStatus, OpenOptions, PipeRights,
    SocketAddress4,
};
use carrick_nt_payload::{Lie, Part, Region, Stretch};
use carrick_wire::bytes_of;
use common::*;
use ours::*;
use std::{io::Read, net::Ipv4Addr};

/// So many records, and so many packets.
const MOST: u64 = 65_536;
/// What a program has from its first step on: itself, its turn, its thread, three handles, the page with the time and its five parts.
const AT_FIRST: u64 = 12;
/// More than fit, so whoever comes this far has no limit.
const TOO_MANY: u64 = 200_000;
/// So many records are free when a test begins to make those that it's about.
const LEFT: u64 = 100;
const FULL: NtStatus = NtStatus::STATUS_INSUFFICIENT_RESOURCES;
const OK: NtStatus = NtStatus::STATUS_SUCCESS;
/// The first handle that a program gets by itself.
const FIRST: u64 = 16;
/// What the steps are, what they need, and what a new program begins with.
const STEPS: u64 = DATA + 2 * PAGE as u64;
const PATH: u64 = DATA + 3 * PAGE as u64;
const TABLES: u64 = PATH + 0x100;
const NEW: u64 = PATH + 0xe00;
const LIST: u64 = DATA + 8 * PAGE as u64;
/// Letters, each another one, so each place has a name of its own.
const NAMES: u64 = DATA + 40 * PAGE as u64;
/// A place for a region that nobody has.
const REGIONS: u64 = 0x10_0000_0000;

// It goes through its steps: each is one call, made again and again until it's refused or was made often enough. It notes how often each has
// worked, and the last answer. Behind the last step is a zero, and then a word that says with which step it begins once more. If that's 0, it goes on
// behind this code.
code!(
    goes_through_steps,
    "push rcx",
    "2: lea rsi, [rcx + 0x2000]",
    "lea rdi, [rcx + 0x1800]",
    "3: cmp qword ptr [rsi], 0",
    "je 7f",
    "mov r12, [rsi + 8]",
    "mov r13, [rsi + 16]",
    "xor r14d, r14d",
    "xor eax, eax",
    "4: cmp r14, [rsi + 56]",
    "je 6f",
    "mov r15, rsi",
    "mov rbp, rdi",
    "mov r10, r12",
    "mov rdx, r13",
    "mov r8, [rsi + 24]",
    "mov r9, [rsi + 32]",
    "mov rax, [rsi]",
    "syscall",
    "mov rsi, r15",
    "mov rdi, rbp",
    "test eax, eax",
    "jz 5f",
    "cmp qword ptr [rsi + 64], 0",
    "je 6f",
    "5: inc r14",
    "add r12, [rsi + 40]",
    "add r13, [rsi + 48]",
    "jmp 4b",
    "6: mov eax, eax",
    "mov [rdi], r14",
    "mov [rdi + 8], rax",
    "add rdi, 16",
    "add rsi, 72",
    "jmp 3b",
    "7: mov rax, [rsi + 8]",
    "test rax, rax",
    "jz 8f",
    "mov rcx, [rsp]",
    "lea rsi, [rcx + 0x2000]",
    "lea rdi, [rcx + 0x1800]",
    "imul rdx, rax, 72",
    "add rsi, rdx",
    "shl rax, 4",
    "add rdi, rax",
    "jmp 3b",
    "8: pop rcx",
);
/// One step.
#[derive(Clone, Copy, Debug)]
struct Step {
    call: Asks,
    /// So much the first two words grow with each call.
    grows: [u64; 2],
    times: u64,
    /// It's made so often also if it's refused.
    goes_on: bool,
}
impl Step {
    const WORDS: usize = 9;
    fn words(self) -> [u64; Step::WORDS] {
        let [a, b, c, d] = self.call.first;
        let [first, second] = self.grows;
        let goes_on = self.goes_on.into();
        let number = self.call.number;
        [number, a, b, c, d, first, second, self.times, goes_on]
    }
    fn of(call: Asks) -> Step {
        Step {
            call,
            grows: [0; 2],
            times: 1,
            goes_on: false,
        }
    }
    fn times(self, times: u64) -> Step {
        Step { times, ..self }
    }
    fn goes_on(self) -> Step {
        Step {
            goes_on: true,
            ..self
        }
    }
    /// The same, from the one that would be the `nth`.
    fn from(self, nth: u64) -> Step {
        let mut its = self;
        for (word, grows) in its.call.first.iter_mut().zip(self.grows) {
            *word += nth * grows
        }
        its
    }
}
/// A second handle of this thread: one record.
fn copies() -> Step {
    Step::of(asks(NtServiceId::CopiesHandle, [u64::MAX - 1])).times(TOO_MANY)
}
fn closes(from: u64, count: u64) -> Step {
    let its = Step::of(asks(NtServiceId::NtClose, [from])).times(count);
    Step {
        grows: [4, 0],
        ..its
    }
}
fn waits_for(handle: u64) -> Step {
    Step::of(asks(NtServiceId::WaitsForOne, [handle, 60_000]))
}
fn sleeps() -> Step {
    Step::of(asks(NtServiceId::Sleeps, [u32::MAX.into()]))
}

/// Something that a program can make, and what gives it back.
struct Kind {
    name: &'static str,
    makes: Step,
    /// How many records each has, with its handles.
    has: u64,
    /// The first one that was made, if its handle is this one.
    ends_first: Box<dyn Fn(u64) -> Vec<Step>>,
}
impl Kind {
    fn new<const N: usize>(name: &'static str, has: u64, of: NtServiceId, words: [u64; N]) -> Kind {
        Kind {
            name,
            makes: Step::of(asks(of, words)),
            has,
            ends_first: Box::new(|handle| vec![closes(handle, 1)]),
        }
    }
    fn grows(mut self, by: [u64; 2]) -> Kind {
        self.makes.grows = by;
        self
    }
    fn ends(self, ends_first: impl Fn(u64) -> Vec<Step> + 'static) -> Kind {
        let ends_first = Box::new(ends_first);
        Kind { ends_first, ..self }
    }
    fn ends_with<const N: usize>(self, of: NtServiceId, words: [u64; N]) -> Kind {
        let end = Step::of(asks(of, words));
        self.ends(move |_| vec![end])
    }
}
/// Those that need nothing but this program.
fn kinds() -> Vec<Kind> {
    use NtServiceId as Of;
    const RESERVES: u64 = 0x2000;
    const RELEASES: u64 = 0x8000;
    const READS: u64 = 2;
    let file = opens_file(PATH, 1, FileRights::TO_READ, OpenOptions::NO_FOLDER);
    let region = [REGIONS, STEP, RESERVES, READS];
    vec![
        Kind::new("handles", 1, Of::CopiesHandle, [u64::MAX - 1]),
        Kind::new("files", 2, Of::OpensFile, file.first),
        Kind::new("ports", 2, Of::MakesPort, []),
        Kind::new("jobs", 2, Of::MakesJob, []),
        Kind::new("sockets", 2, Of::MakesSocket, []),
        Kind::new("events", 2, Of::MakesEvent, []),
        Kind::new("semaphores", 2, Of::MakesSemaphore, [1, 1]),
        Kind::new("mutexes", 2, Of::MakesMutex, []),
        Kind::new("names", 3, Of::MakesMutex, [0, NAMES, 1, 0]).grows([0, 2]),
        Kind::new("timers", 2, Of::MakesTimer, []),
        Kind::new("pipes", 5, Of::MakesPipe, []).ends(|handle| vec![closes(handle, 2)]),
        Kind::new("regions", 1, Of::AllocatesMemory, region)
            .grows([STEP, 0])
            .ends_with(Of::FreesMemory, [REGIONS, 0, RELEASES]),
        Kind::new("handlers", 1, Of::AddsHandler, [0, 0, CODE])
            .ends_with(Of::RemovesHandler, [0, 1]),
        Kind::new("tables", 1, Of::AddsTable, [TABLES])
            .grows([TABLE, 0])
            .ends_with(Of::RemovesTable, [1]),
        // It never begins, until somebody lets it go. Then it ends at once.
        Kind::new(
            "threads",
            5,
            Of::MakesStoppedThread,
            [ENDS_AT_ONCE, 0, 0, STEP],
        )
        .ends(|handle| {
            let goes = Step::of(asks(Of::LetsThreadGo, [handle]));
            vec![goes, waits_for(handle), closes(handle, 1)]
        }),
    ]
}
/// A program that begins with the list at [`NEW`], and gets three handles. It has as much as this one, and two handles belong to its maker.
fn programs() -> Kind {
    Kind::new("programs", AT_FIRST + 2, NtServiceId::StartsProgram, [NEW]).ends(|handle| {
        let ends = Step::of(asks(NtServiceId::NtTerminateProcess, [handle, 5]));
        vec![ends, waits_for(handle), closes(handle, 2)]
    })
}
/// Four words each.
const TABLE: u64 = 32;
// The code of a thread.
code!(
    ends_at_once,
    "xor r10d, r10d",
    "mov eax, 12",
    "syscall",
    "ud2",
);
/// It lies in the page of the code, far behind it.
const ENDS_AT_ONCE: u64 = CODE + 0x800;
fn code() -> Vec<u8> {
    let mut code = [goes_through_steps(), makes_calls()].concat();
    assert!(code.len() <= 0x800);
    code.resize(0x800, 0xcc);
    code.extend(ends_at_once());
    code
}
/// All that such a program finds as it begins. After its steps it makes these calls.
fn data(steps: &[Step], again: u64, calls: &[Asks]) -> Vec<u8> {
    let words = |words: &[u64]| -> Vec<u8> { words.iter().flat_map(bytes_of).copied().collect() };
    let mut data = the_calls(calls);
    let mut put = |at: u64, bytes: Vec<u8>, end: u64| {
        let at = (at - DATA) as usize;
        assert!(data.len() <= at && at + bytes.len() <= (end - DATA) as usize);
        data.resize(at, 0);
        data.extend(bytes)
    };
    assert!(16 * steps.len() <= PAGE / 2, "no room for the answers");
    let mut all = steps
        .iter()
        .flat_map(|step| step.words())
        .collect::<Vec<_>>();
    all.extend([0, again]);
    put(STEPS, words(&all), PATH);
    put(PATH, words(&[u64::from(b'n')]), TABLES);
    let table = |nth| [NAMES, 0, nth, nth + 1];
    let tables: Vec<_> = (1..=LEFT + 2).flat_map(table).collect();
    put(TABLES, words(&tables), NEW);
    data
}
/// The same with a list for new programs, to which all marked handles go, and with names.
fn program_of_steps(steps: &[Step], calls: &[Asks], list: &[u8]) -> LaunchSpec {
    let mut data = data(steps, 0, calls);
    data.resize((NEW - DATA) as usize, 0);
    let new = [LIST, list.len() as u64, 1, 0, 0];
    data.extend(new.iter().flat_map(bytes_of));
    data.resize((LIST - DATA) as usize, 0);
    data.extend(list);
    assert!(data.len() <= (NAMES - DATA) as usize);
    data.resize((NAMES - DATA) as usize, 0);
    data.extend((1..40_000u16).flat_map(|letter| *bytes_of(&letter).as_array::<2>().expect("two")));
    let mut files = Folder::default();
    files.file("n", b"1".as_slice()).expect("a name");
    let hears = ends_with_its_code();
    program_with(&code(), hears, DATA, THREAD, &data, DATA_PAGES, &files)
}
/// How often each step has worked, and the last answer.
fn answers(steps: &[Step], calls: &[Asks], output: Output) -> Vec<(u64, NtStatus)> {
    let its = found(calls, output);
    assert_eq!(its.end, DONE);
    let status = |its: u64| NtStatus::from_raw(u32::try_from(its).expect("a status"));
    (0..steps.len() as u64)
        .map(|nth| its.block(BLOCKS + 16 * nth))
        .map(|[count, last]| (count, status(last)))
        .collect()
}
fn goes_through(machine: &Machine, steps: &[Step], list: &[u8]) -> Vec<(u64, NtStatus)> {
    answers(steps, &[], run(machine, program_of_steps(steps, &[], list)))
}
/// A new program that goes through these steps.
fn list_of_steps(steps: &[Step], again: u64) -> Vec<u8> {
    list_with(&code(), &[], data(steps, again, &[]))
}

/// All kinds count together. So first there are handles until there's no room, then a hundred of them go, and what is left is exact for each kind.
/// Once one has gone, there is room for one more, and for no second one.
fn has_a_limit(machine: &Machine, kind: &Kind, list: &[u8]) {
    let name = kind.name;
    let ends = (kind.ends_first)(FIRST);
    let some = [
        copies(),
        closes(FIRST, LEFT),
        kind.makes.times(2 * LEFT),
        copies(),
    ];
    let more = [kind.makes, kind.makes.from(LEFT + 1)];
    let steps = [&some[..], &ends, &more].concat();
    let all = goes_through(machine, &steps, list);
    assert_eq!(all[0], (MOST - AT_FIRST, FULL), "so many handles fit");
    assert_eq!(all[1], (LEFT, OK), "they are closed");
    assert_eq!(all[2], (LEFT / kind.has, FULL), "so many {name} fit");
    assert_eq!(
        all[3],
        (LEFT % kind.has, FULL),
        "so much is left by the {name}"
    );
    let (ended, more) = all[4..].split_at(ends.len());
    for (nth, end) in ended.iter().enumerate() {
        assert_eq!(
            *end,
            (ends[nth].times, OK),
            "one of the {name} goes, step {nth}"
        );
    }
    let again = [(1, OK), (0, FULL)];
    assert_eq!(
        more, again,
        "one of the {name} has gone, so there's room for one"
    );
}
#[test]
fn each_kind_of_record_has_a_limit() {
    alone(|| {
        let machine = machine(1);
        for kind in kinds() {
            has_a_limit(&machine, &kind, &[]);
        }
        let sleeps = list_of_steps(&[sleeps()], 0);
        has_a_limit(&machine, &programs(), &sleeps);
        nothing_is_left(machine);
    })
}

/// Two ports, and the packets of both count together. One that is taken makes room for one, and a port that is closed for all of its own.
#[test]
fn the_packets_of_all_ports_have_a_limit() {
    alone(|| {
        const SOME: u64 = 40_000;
        const SECOND: u64 = FIRST + 4;
        let machine = machine(1);
        let port = Step::of(asks(NtServiceId::MakesPort, []));
        let put = |port| Step::of(asks(NtServiceId::PutsPacket, [port, 1, 2, 3]));
        let take = asks(NtServiceId::TakesPackets, [FIRST, BLOCKS + 0x400, 1, 0]);
        let steps = [
            port,
            port,
            put(FIRST).times(SOME),
            put(SECOND).times(TOO_MANY),
            Step::of(take),
            put(SECOND).times(2),
            closes(SECOND, 1),
            put(FIRST).times(TOO_MANY),
        ];
        let all = goes_through(&machine, &steps, &[]);
        let rest = MOST - SOME;
        let says = [
            (1, OK),
            (1, OK),
            (SOME, OK),
            (rest, FULL),
            (1, OK),
            (1, FULL),
            (1, OK),
            (rest + 1, FULL),
        ];
        assert_eq!(all, says, "so many packets fit");
        nothing_is_left(machine);
    })
}

/// Waits for somebody at one server's side, each of which goes on after its call. Each is a record, so they end where all records do, and before the next one has
/// begun. All of them go with the last handle, and then there is as much room as before.
///
/// **The room isn't there yet when the close comes back.** A thread of the kernel's own ends one operation after the other, in the order in which they have begun, and an operation's record goes after its
/// event is set and before the next one ends. So there is a second pipe with one operation that is younger than all of them. Once the program has cancelled it and hears its event, all others have
/// given back what they had. Only the record of that one may still count, and the test doesn't ask about it. There are two CPUs, so the program doesn't have to stop for the kernel's thread.
#[test]
fn operations_that_go_on_have_a_limit() {
    alone(|| {
        /// A handle, both sides, their ends, the door, and what each side knows of its operations.
        const A_PIPE: u64 = 19;
        /// The second pipe with its operation, and an event.
        const TO_HEAR: u64 = A_PIPE + 1 + 2;
        const LEFT: u64 = MOST - AT_FIRST - A_PIPE - TO_HEAR;
        const SECOND: u64 = FIRST + 4;
        const EVENT: u64 = SECOND + 4;
        const ITS_RECORD: u64 = BLOCKS + 0x480;
        let machine = machine(2);
        let name = LIST + 2 * size_of::<NewNamedPipe>() as u64;
        let new = |nth: u64| NewNamedPipe {
            name: GuestVa::new(name + 2 * nth),
            units: 1,
            rights: PipeRights::TO_READ.with(PipeRights::TO_WRITE),
            goes_on: 1,
            is_first: 1,
            most: 0,
            patience: 50,
            to_server: 0,
            from_server: 0,
            unused: 0,
        };
        let list = [bytes_of(&new(0)), bytes_of(&new(1)), &[b'a', 0, b'b', 0]].concat();
        let make = Step::of(asks(NtServiceId::MakesNamedPipe, [LIST]));
        let second = LIST + size_of::<NewNamedPipe>() as u64;
        let meet = Step::of(asks(
            NtServiceId::MeetsAtPipe,
            [FIRST, BLOCKS + 0x400, 0, 0],
        ));
        let steps = [
            make,
            Step::of(asks(NtServiceId::MakesNamedPipe, [second])),
            Step::of(asks(NtServiceId::MakesEvent, [1, 0])),
            copies(),
            closes(EVENT + 4, LEFT + 1),
            // Each says that it goes on, and that is no success.
            meet.times(LEFT).goes_on(),
            Step::of(asks(
                NtServiceId::MeetsAtPipe,
                [SECOND, ITS_RECORD, EVENT, 0],
            )),
            meet,
            closes(FIRST, 1),
            Step::of(asks(NtServiceId::CancelsCall, [SECOND, ITS_RECORD, 0])),
            waits_for(EVENT),
            make,
            // The very first one finds room, and the last one too.
            meet,
            meet.times(LEFT - 1).goes_on(),
        ];
        let all = goes_through(&machine, &steps, &list);
        let go_on = |times| (times, NtStatus::STATUS_PENDING);
        assert_eq!(all[3], (LEFT + 1, FULL), "so many records are free");
        assert_eq!(
            all[5..7],
            [go_on(LEFT), go_on(0)],
            "so many operations go on"
        );
        assert_eq!(all[7], (0, FULL), "one more has begun");
        assert_eq!(all[8..11], [(1, OK); 3], "the last one is over");
        assert_eq!(
            all[11..],
            [(1, OK), go_on(0), go_on(LEFT - 1)],
            "there is room again"
        );
        nothing_is_left(machine);
    })
}

/// A program goes into one job after the other. Each time that's one record in the job's list and one in the program's, and they go with the job.
#[test]
fn a_programs_place_in_a_job_has_a_limit() {
    alone(|| {
        const JOBS: u64 = 300;
        let machine = machine(1);
        let joins = Step {
            grows: [4, 0],
            ..Step::of(asks(NtServiceId::JoinsJob, [FIRST, u64::MAX]))
        };
        let steps = [
            Step::of(asks(NtServiceId::MakesJob, [])).times(JOBS),
            joins.times(JOBS),
            copies(),
            closes(FIRST, JOBS),
            copies(),
        ];
        let all = goes_through(&machine, &steps, &[]);
        let says = [
            (JOBS, OK),
            (JOBS, OK),
            (MOST - AT_FIRST - 4 * JOBS, FULL),
            (JOBS, OK),
            (4 * JOBS, FULL),
        ];
        assert_eq!(all, says, "so much is left beside the jobs");
        nothing_is_left(machine);
    })
}
/// A socket with an address is one record more. Two thousand of them come and go, and then there is as much room as before, for them and for anything else.
#[test]
fn a_taken_port_counts_too() {
    alone(|| {
        const SOCKETS: u64 = 125;
        const ROUNDS: usize = 16;
        let machine = machine(1);
        let any = SocketAddress4 {
            family: SocketAddress4::FAMILY,
            port: 0,
            address: u32::from(Ipv4Addr::LOCALHOST).to_be(),
            zeros: [0; 8],
        };
        let len = size_of::<SocketAddress4>() as u64;
        let binds = Step {
            grows: [4, 0],
            ..Step::of(asks(NtServiceId::BindsSocket, [FIRST, LIST, len]))
        };
        let round = [
            Step::of(asks(NtServiceId::MakesSocket, [])).times(SOCKETS),
            binds.times(SOCKETS),
            closes(FIRST, SOCKETS),
        ];
        let steps = [&round.repeat(ROUNDS)[..], &round[..2], &[copies()]].concat();
        let all = goes_through(&machine, &steps, bytes_of(&any));
        let (last, others) = all.split_last().expect("there are some");
        assert!(others.iter().all(|its| *its == (SOCKETS, OK)), "{others:?}");
        let left = MOST - AT_FIRST - 3 * SOCKETS;
        assert_eq!(*last, (left, FULL), "so many bound sockets fit");
        nothing_is_left(machine);
    })
}
/// Each of these calls asks for room, and then finds that something else is wrong. Afterwards there's as much room as before.
#[test]
fn what_never_was_counts_for_nothing() {
    alone(|| {
        const OFTEN: u64 = 300;
        const HANDLERS: u64 = 4096;
        let machine = machine(1);
        let of = |of, words: [u64; 4]| Step::of(asks(of, words));
        let fails = |step: Step| step.times(OFTEN).goes_on();
        let table = of(NtServiceId::AddsTable, [TABLES, 0, 0, 0]);
        let handler = of(NtServiceId::AddsHandler, [0, 0, CODE, 0]);
        let taken = [CODE, STEP, 0x2000, 2];
        let too_long = [ENDS_AT_ONCE, 0, 0, 1 << 47];
        let steps = [
            table,
            fails(table),
            handler.times(HANDLERS),
            fails(handler),
            fails(of(NtServiceId::AllocatesMemory, taken)),
            fails(of(NtServiceId::MakesThread, too_long)),
            fails(programs().makes),
            copies(),
        ];
        // The new program has a part that isn't in its file.
        let part = Part {
            pages: pages(CODE, 1),
            rights: Some(Rights {
                write: false,
                execute: true,
            }),
            begins: Some(Region::Own),
            bytes: Stretch::new(1 << 40, PAGE as u64).expect("a place in a file"),
            lie: Lie::InTheFile,
        };
        let all = goes_through(&machine, &steps, &with_parts(&[part], &[]));
        let says = [
            (1, OK),
            (OFTEN, NtStatus::STATUS_CONFLICTING_ADDRESSES),
            (HANDLERS, OK),
            (OFTEN, FULL),
            (OFTEN, NtStatus::STATUS_CONFLICTING_ADDRESSES),
            (OFTEN, NtStatus::STATUS_NO_MEMORY),
            (OFTEN, NtStatus::STATUS_INVALID_IMAGE_FORMAT),
            (MOST - AT_FIRST - 1 - HANDLERS, FULL),
        ];
        assert_eq!(all, says, "what has failed still counts");
        nothing_is_left(machine);
    })
}

/// The event by which a new program says that it's at it. Both have it under this number.
const IS_AT_IT: u64 = FIRST;
/// A program that never ends by itself. It makes some, sets the event, and then goes on: it makes more and gives one back, again and again.
fn makes_for_ever(kind: &Kind) -> Vec<u8> {
    const SOME: u64 = LEFT / 2;
    let its_first = IS_AT_IT + 4;
    let mut steps = vec![
        kind.makes.times(SOME),
        Step::of(asks(NtServiceId::SetsEvent, [IS_AT_IT, 1])),
        kind.makes.from(SOME).times(SOME),
    ];
    steps.extend((kind.ends_first)(its_first).into_iter().map(Step::goes_on));
    list_of_steps(&steps, 2)
}
/// Starts such a program, and comes back once it's at it.
fn starts_it() -> [Step; 4] {
    [
        Step::of(asks(NtServiceId::MakesEvent, [1, 0])),
        Step::of(asks(NtServiceId::MarksHandle, [IS_AT_IT, 1])),
        programs().makes,
        waits_for(IS_AT_IT),
    ]
}
/// There is one CPU. So whoever hears that the other program is over finds nothing of it any more.
#[test]
fn a_killed_program_gives_everything_back() {
    alone(|| {
        let machine = machine(1);
        const ITS: u64 = IS_AT_IT + 4;
        for kind in kinds() {
            let ends = [
                Step::of(asks(NtServiceId::NtTerminateProcess, [ITS, 5])),
                waits_for(ITS),
                closes(IS_AT_IT, 3),
                copies(),
            ];
            let before = [copies(), closes(FIRST, MOST - AT_FIRST)];
            let steps = [&before[..], &starts_it(), &ends].concat();
            let all = goes_through(&machine, &steps, &makes_for_ever(&kind));
            let name = kind.name;
            assert_eq!(all[0], (MOST - AT_FIRST, FULL), "so many handles fit");
            for (nth, its) in all[1..9].iter().enumerate() {
                assert_eq!(*its, (steps[nth + 1].times, OK), "{name}, step {}", nth + 1);
            }
            assert_eq!(all[9], all[0], "the {name} of a killed program still count");
        }
        nothing_is_left(machine);
    })
}

/// A program that goes through its steps, writes a byte, and sleeps. It comes back once the byte is there.
fn sleeps_after(machine: &Machine, steps: &[Step], list: &[u8]) -> Running {
    let calls = [Asks::write(8, DATA, 1, BLOCKS + 0x400), sleeps().call];
    let what = LaunchSpec {
        stdout: Stdio::Piped,
        ..program_of_steps(steps, &calls, list)
    };
    let mut running = machine.run(what).expect("it starts");
    let mut its = running.take_stdout().expect("its output");
    its.read_exact(&mut [0])
        .expect("it has gone through its steps");
    running
}
/// The kernel itself looks: once the last program of a container has gone, nothing may count.
#[test]
fn a_killed_container_gives_everything_back() {
    alone(|| {
        let machine = machine(2);
        for kind in kinds().iter().chain([&programs()]) {
            let running = sleeps_after(&machine, &starts_it(), &makes_for_ever(kind));
            running.kill(LIMIT.time()).expect("it ends");
            running.wait().expect("it has ended");
        }
        nothing_is_left(machine);
    })
}

/// What one container has doesn't count for the next: there a program starts another one, and both end well.
#[test]
fn each_container_has_its_own_room() {
    alone(|| {
        let machine = machine_with(2, 256 << 20);
        let long_names = Kind::new("long names", 3, NtServiceId::MakesMutex, [0, NAMES, 260, 0]);
        let port = Step::of(asks(NtServiceId::MakesPort, []));
        let packet = Step::of(asks(NtServiceId::PutsPacket, [FIRST, 1, 2, 3]));
        let all = kinds().into_iter().chain([long_names.grows([0, 2])]);
        // A pipe's pages and a thread's stacks count as its container's memory.
        let all = all.filter(|kind| !["pipes", "threads"].contains(&kind.name));
        let mut all: Vec<_> = all.map(|kind| (kind.name, vec![kind.makes])).collect();
        all.push(("packets", vec![port, packet]));
        for (name, mut steps) in all {
            if let Some(last) = steps.last_mut() {
                last.times = 2_000_000
            }
            let full = sleeps_after(&machine, &steps, &[]);
            let new = [programs().makes, waits_for(FIRST), closes(FIRST, 2)];
            let ends = list_with(ends_at_once(), &[], Vec::new());
            let output = run(&machine, program_of_steps(&new, &[], &ends));
            let its = found(&[], output);
            assert_eq!(its.end, DONE, "beside {name}");
            let worked = [0, 1, 2].map(|nth| its.block(BLOCKS + 16 * nth));
            assert_eq!(worked, [[1, 0], [1, 0], [2, 0]], "beside {name}");
            full.kill(LIMIT.time()).expect("it ends");
            full.wait().expect("it has ended");
        }
        nothing_is_left(machine);
    })
}
