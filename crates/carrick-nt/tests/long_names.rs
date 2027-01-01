//! `GetLongPathNameW`: the names of a path as they are in their folders. libuv looks up each name with it that `fs.watch` tells. All answers are those of the last part of `folder_changes.json`. That
//! program makes its own files, so it can't run here yet, and another one asks the same.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[macro_use]
mod ours;
use carrick::Machine;
use carrick_nt::{Folder, Parameters, Program};
use carrick_wire::bytes_of;
use common::*;
use ours::*;

const RECORDED: &str = include_str!("../../../tests/oracle/receipts/folder_changes.json");

// Reads what to ask from `C:\table`, 128 bytes each time: how much room there is, where the answer goes, and a name of 60 units with its zero. It says what the call has said, the last error, which was 77
// before, and the 60 units of the place, which all were `#`.
file!(
    asks_for_long_names,
    [
        50 "CreateFileW",
        51 "ReadFile",
        52 "WriteFile",
        53 "GetLongPathNameW",
        54 "GetStdHandle",
        55 "SetLastError",
        56 "GetLastError",
        57 "ExitProcess",
    ],
    "sub rsp, 0x1a8",
    "mov ecx, -11",
    "call qword ptr [rip + 54f]",
    "mov r12, rax",
    "lea rcx, [rip + 7f]",
    "mov edx, 0x80000000",
    "mov r8d, 7",
    "xor r9d, r9d",
    "mov qword ptr [rsp + 0x20], 3",
    "mov [rsp + 0x28], r9",
    "mov [rsp + 0x30], r9",
    "call qword ptr [rip + 50f]",
    "mov r13, rax",
    "2: mov rcx, r13",
    "lea rdx, [rsp + 0x80]",
    "mov r8d, 128",
    "lea r9, [rsp + 0x40]",
    "mov qword ptr [rsp + 0x20], 0",
    "call qword ptr [rip + 51f]",
    "mov ecx, 1",
    "test eax, eax",
    "jz 6f",
    "mov ecx, 77",
    "cmp dword ptr [rsp + 0x40], 128",
    "jne 6f",
    "call qword ptr [rip + 55f]",
    "lea rdi, [rsp + 0x108]",
    "mov ecx, 60",
    "mov eax, '#'",
    "rep stosw",
    "lea rcx, [rsp + 0x88]",
    "lea rdx, [rsp + 0x108]",
    "cmp dword ptr [rsp + 0x84], 1",
    "jb 4f",
    "je 3f",
    // The name itself is there.
    "mov rsi, rcx",
    "mov rdi, rdx",
    "mov ecx, 60",
    "rep movsw",
    "mov rcx, rdx",
    "jmp 4f",
    "3: xor edx, edx",
    "4: mov r8d, [rsp + 0x80]",
    "call qword ptr [rip + 53f]",
    "mov [rsp + 0x100], eax",
    "call qword ptr [rip + 56f]",
    "mov [rsp + 0x104], eax",
    "mov rcx, r12",
    "lea rdx, [rsp + 0x100]",
    "mov r8d, 128",
    "lea r9, [rsp + 0x40]",
    "mov qword ptr [rsp + 0x20], 0",
    "call qword ptr [rip + 52f]",
    "jmp 2b",
    "6: call qword ptr [rip + 57f]",
    "ud2",
    ".balign 2",
    "7: .word 't', 'a', 'b', 'l', 'e', 0",
);

/// Where the answer goes.
#[derive(Clone, Copy, Debug)]
enum To {
    Elsewhere,
    Nowhere,
    /// To where the name is.
    There,
}
type Asked<'a> = (&'a str, u32, To);
struct Answer {
    says: u32,
    error: u32,
    place: Vec<u16>,
}
impl Answer {
    /// The name that it has written.
    fn name(&self) -> String {
        let len = self.place.iter().position(|unit| *unit == 0);
        String::from_utf16_lossy(&self.place[..len.expect("a zero")])
    }
}
fn answers(all: &[Asked<'_>]) -> Vec<Answer> {
    let mut table = vec![];
    for (name, room, to) in all {
        let mut units: Vec<u16> = name.encode_utf16().collect();
        assert!(units.len() < 60, "a long name");
        units.resize(60, 0);
        table.extend([*room, *to as u32].iter().flat_map(bytes_of));
        table.extend(units.iter().flat_map(bytes_of));
    }
    let mut files = Folder::default();
    files.file("w/one", b"bytes".as_slice()).expect("a name");
    files.file("w/place/in", b"".as_slice()).expect("a name");
    files.file("table", table).expect("a name");
    let machine: Machine = machine(1);
    let program = Program::with_files(asks_for_long_names(), &files).expect("a program");
    let told = Parameters {
        command_line: "p".into(),
        ..Parameters::default()
    };
    let output = run(&machine, program.launch(&told).expect("it can start"));
    assert_eq!(output.end, DONE, "how the program ends");
    nothing_is_left(machine);
    let said = output.stdout.bytes.chunks(128).map(|its| {
        let units: Vec<u16> = its
            .chunks(2)
            .map(|unit| u16::from_le_bytes([unit[0], unit[1]]))
            .collect();
        let [low, high, error, above, place @ ..] = units.as_slice() else {
            panic!("a short answer")
        };
        let both = |low: u16, high: u16| u32::from(low) | u32::from(high) << 16;
        Answer {
            says: both(*low, *high),
            error: both(*error, *above),
            place: place.to_vec(),
        }
    });
    let said: Vec<_> = said.collect();
    assert_eq!(said.len(), all.len(), "an answer for each");
    said
}
/// The lines of the last part, without the one that says what it's about and the one that says that all is deleted again.
fn windows_lines() -> Vec<String> {
    let (_, from) = RECORDED
        .split_once("names as GetLongPathNameW gives them back\\r\\n")
        .expect("the last part");
    let (its, _) = from.split_once("the folder goes: ").expect("its end");
    let lines = its.split_terminator("\\r\\n");
    lines.map(|line| line.replace("\\\\", "\\")).collect()
}

#[test]
fn a_path_gets_the_names_that_are_there() {
    alone(|| {
        let lines = windows_lines();
        let head = r"`W\ONE`, which needs 5 letters and a zero, with room for";
        let at = lines.iter().position(|line| line == head);
        let (names, rest) = lines.split_at(at.expect("the room"));
        let (rooms, rest) = rest[1..].split_at(4);
        let [without, whole] = rest else {
            panic!("other lines: {rest:?}")
        };
        let asked_name = |line: &String| {
            let (name, _) = line.trim_start().split_once(": ").expect("a question");
            if name == "no name" { "" } else { name }.to_owned()
        };
        let asked_room = |line: &String| {
            let (room, _) = line.trim_start().split_once(": ").expect("a question");
            room.parse().expect("a number")
        };
        let said: Vec<String> = names.iter().map(asked_name).collect();
        let mut all: Vec<Asked<'_>> = said.iter().map(|its| (&**its, 60, To::Elsewhere)).collect();
        all.extend(
            rooms
                .iter()
                .map(|line| (r"W\ONE", asked_room(line), To::Elsewhere)),
        );
        all.push((r"W\ONE", 0, To::Nowhere));
        all.push((r"C:\W\ONE", 60, To::Elsewhere));
        let mut ours = answers(&all).into_iter();
        for (line, name) in names.iter().zip(&said) {
            let its = ours.next().expect("an answer");
            let is = if its.says == 0 {
                String::new()
            } else {
                its.name()
            };
            let name = if name.is_empty() { "no name" } else { name };
            let our = format!(
                "  {name}: {} letters, last error {}; is `{is}`",
                its.says, its.error
            );
            assert_eq!(our, *line, "our answer, and Windows'")
        }
        for (line, its) in rooms.iter().zip(&mut ours) {
            let room = asked_room(line);
            let is_written = its.place[0] != u16::from(b'#');
            let our = format!(
                "  {room}: {}, last error {}, something is written: {is_written}",
                its.says, its.error
            );
            assert_eq!(our, *line, "our answer, and Windows'");
            let behind = &its.place[room as usize..];
            assert!(
                behind.iter().all(|unit| *unit == u16::from(b'#')),
                "room for {room}"
            )
        }
        let its = ours.next().expect("an answer");
        let our = format!("without a place, as libuv asks: {}", its.says);
        assert_eq!(our, *without, "our answer, and Windows'");
        let is_found = ours.next().expect("an answer").name().ends_with(r"\w\one");
        let our = format!("a whole path ends with the names as they are: {is_found}");
        assert_eq!(our, *whole, "our answer, and Windows'")
    })
}
/// Nobody has asked Windows about these.
#[test]
fn other_ways_to_write_a_path_stay_as_they_are() {
    alone(|| {
        let wanted = [
            (r"\\?\C:\W\ONE", r"\\?\C:\w\one"),
            (r"c:W\ONE", r"c:w\one"),
            (r"W\PLACE\..\ONE", r"w\place\..\one"),
            (r"W\\ONE", r"w\\one"),
            // No point ends a name, so this is `one`. The answer names the same file.
            (r"W\ONE.", r"w\ONE."),
            (r"C:\", r"C:\"),
        ];
        for to in [To::Elsewhere, To::There] {
            let asked: Vec<Asked<'_>> = wanted.iter().map(|(said, _)| (*said, 60, to)).collect();
            for (its, (said, is)) in answers(&asked).iter().zip(wanted) {
                let len = is.len() as u32;
                assert_eq!((its.says, its.error), (len, 77), "{said}, {to:?}");
                assert_eq!(its.name(), is, "{said}, {to:?}")
            }
        }
        // A name on the way has to be there, also if the path leaves it again.
        let its = &answers(&[(r"w\nobody\..\ONE", 60, To::Elsewhere)])[0];
        assert_eq!((its.says, its.error), (0, 2))
    })
}
