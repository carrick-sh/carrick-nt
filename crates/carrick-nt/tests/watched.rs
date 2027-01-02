//! What a program reads that watches a folder in memory. What it should be is from `folder_changes.json`. No program can ask for it by `kernel32` yet, so these say it to the kernel.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[macro_use]
mod ours;
mod opening;
use carrick_nt::{Folder, Room};
use carrick_nt_abi::{NewsHead, NtServiceId as Of, NtStatus};
use carrick_wire::{Cursor, bytes_of};
use common::*;
use opening::*;
use ours::*;
use std::num::NonZeroU32;

/// The first handle behind the drive's: the folder that is watched.
const FOLDER: u64 = ROOT + 4;
const EVENT: u64 = ROOT + 8;
const NEXT: u64 = ROOT + 12;
/// What libuv wants to hear of.
const KINDS: u64 = 0x17f;
const PENDING: NtStatus = NtStatus::STATUS_PENDING;
/// Where the nth read has its block, and its news behind that.
fn at(nth: u64) -> u64 {
    BLOCKS + 800 + nth * 256
}
const LONG: u64 = 240;

fn room_for(most: u32) -> Folder {
    let mut files = files();
    let room = Room {
        files: NonZeroU32::new(most).expect("room for one"),
        bytes: 0,
    };
    files.in_memory(room).expect("nobody else is called so");
    files
}
/// By a handle whose reads go on after their call.
fn watches(name: &[u16]) -> Open<'_> {
    Open {
        options: A_FOLDER,
        rights: READS,
        ..Open::of(name)
    }
}
fn read(nth: u64, len: u64, whole: bool) -> Asks {
    Asks {
        number: Of::NtNotifyChangeDirectoryFile.as_u32().into(),
        first: [FOLDER, EVENT, 0, 0],
        more: [at(nth), at(nth) + 16, len, KINDS, whole.into()],
    }
}
fn an_event() -> Asks {
    asks(Of::MakesEvent, [0, 0])
}
fn is_told() -> Asks {
    asks(Of::WaitsForOne, [EVENT, 60_000])
}
fn closes(handle: u64) -> Asks {
    asks(Of::NtClose, [handle])
}
impl Calls {
    fn answers(&mut self, call: Asks) -> usize {
        self.also(call);
        self.all.len() - 1
    }
    /// It's new, and closed at once.
    fn is_new(&mut self, name: &str, options: u32) {
        let name = letters(name);
        self.open(&Open {
            how: 2,
            options: options | WAITS,
            ..Open::of(&name)
        });
        self.also(closes(NEXT))
    }
}
/// How the nth read has ended.
fn ends(found: &Found, nth: u64) -> (NtStatus, u64) {
    let [status, bytes] = found.block(at(nth));
    let status = u32::try_from(status).expect("a status");
    (NtStatus::from_raw(status), bytes)
}
/// Its news: where each lies, and what it says.
fn news(found: &Found, nth: u64) -> Vec<(usize, String)> {
    let (status, bytes) = ends(found, nth);
    assert_eq!(status, GOOD, "read {nth}");
    let from = usize::try_from(at(nth) + 16 - ROOM).expect("in the room");
    let (mut all, mut place) = (vec![], 0);
    loop {
        let mut its = Cursor::starting(&found.room, from + place).expect("a place");
        let head: NewsHead = its.take().expect("a head");
        let name = (0..head.len / 2).map(|_| its.take::<u16>().expect("a letter"));
        let name = String::from_utf16(&name.collect::<Vec<_>>()).expect("a name");
        let word = match head.action {
            1 => "new",
            3 => "changed",
            other => panic!("nobody has told {other}"),
        };
        all.push((place, format!("{word} {name}")));
        if head.next == 0 {
            let end = place + size_of::<NewsHead>() + head.len as usize;
            assert_eq!(end as u64, bytes, "how long all of it is");
            return all;
        }
        place += head.next as usize
    }
}
fn said(all: &[(usize, String)]) -> Vec<&str> {
    all.iter().map(|(_, its)| its.as_str()).collect()
}
const NOTHING: fn(&mut Calls) = |_| ();
/// A folder is watched, and then this happens.
fn hears(folder: &str, whole: bool, files: u32, does: impl FnOnce(&mut Calls)) -> (Calls, Found) {
    hears_after(NOTHING, folder, whole, files, does)
}
fn hears_after(
    before: impl FnOnce(&mut Calls),
    folder: &str,
    whole: bool,
    files: u32,
    does: impl FnOnce(&mut Calls),
) -> (Calls, Found) {
    let machine = machine(2);
    let folder = letters(folder);
    let mut calls = Calls::new();
    before(&mut calls);
    calls.open(&watches(&folder));
    calls.also(an_event());
    let first = calls.answers(read(0, LONG, whole));
    does(&mut calls);
    let (_, found) = calls.run(&machine, &room_for(files));
    assert_eq!(found.answers[first], u64::from(PENDING.as_u32()));
    nothing_is_left(machine);
    (calls, found)
}

/// A read waits, and is over with the first new name. All that is new after it is there for the next one, with the places that Windows gave them.
#[test]
fn a_read_hears_of_new_names() {
    alone(|| {
        let mut again = 0;
        let (_, found) = hears("t", false, 9, |calls| {
            calls.is_new(r"t\abc", 0);
            calls.also(is_told());
            for name in [r"t\a", r"t\bb", r"t\ccc", r"t\dddd"] {
                calls.is_new(name, 0)
            }
            // It's there by now, and this only opens it.
            let name = letters(r"t\bb");
            calls.open(&Open {
                how: 3,
                ..Open::of(&name)
            });
            calls.also(closes(NEXT));
            again = calls.answers(read(1, LONG, false));
            calls.also(is_told())
        });
        assert_eq!(ends(&found, 0), (GOOD, 18), "a name with 6 bytes");
        assert_eq!(said(&news(&found, 0)), ["new abc"]);
        assert_eq!(found.answers[again], u64::from(PENDING.as_u32()));
        let all = [
            (0, "new a"),
            (16, "new bb"),
            (32, "new ccc"),
            (52, "new dddd"),
        ];
        assert_eq!(
            news(&found, 1),
            all.map(|(at, its)| (at, its.to_owned())),
            "four changes while nobody reads"
        )
    })
}
/// Whoever watches all below hears the way from their folder, and a folder that has a new name is changed by that. The drive's own folder is in the image, and has the one in memory in it.
#[test]
fn a_watch_of_all_below_hears_the_way() {
    alone(|| {
        let does = |calls: &mut Calls| {
            calls.is_new(r"t\sub\x", 0);
            calls.is_new(r"t\sub\in", A_FOLDER);
            calls.is_new(r"t\sub\in\y", 0);
            calls.also(is_told());
            calls.also(read(1, LONG, true));
            calls.also(is_told())
        };
        let before = |calls: &mut Calls| {
            calls.is_new(r"t\sub", A_FOLDER);
            // The handles are the same as without it.
            calls.also(closes(FOLDER))
        };
        for (folder, way) in [("t", ""), (r"t\sub", "-"), ("", r"t\")] {
            let (_, found) = hears_after(before, folder, true, 9, does);
            let mut all = news(&found, 0);
            all.extend(news(&found, 1));
            let all: Vec<_> = said(&all);
            let its = |word: &str, name: &str| match way {
                "-" => name
                    .strip_prefix(r"sub\")
                    .map(|name| format!("{word} {name}")),
                way => Some(format!("{word} {way}{name}")),
            };
            let expected: Vec<String> = [
                its("new", r"sub\x"),
                its("changed", "sub"),
                its("new", r"sub\in"),
                its("changed", "sub"),
                its("new", r"sub\in\y"),
                its("changed", r"sub\in"),
            ]
            .into_iter()
            .flatten()
            .collect();
            assert_eq!(all, expected, "from `{folder}`")
        }
    })
}
/// Only the names in the folder itself, and a new one further down changes the folder that it's in.
#[test]
fn a_watch_of_one_folder_hears_of_nothing_below() {
    alone(|| {
        let (_, found) = hears("t", false, 9, |calls| {
            calls.is_new(r"t\sub", A_FOLDER);
            calls.is_new(r"t\sub\x", 0);
            calls.is_new(r"t\sub\in", A_FOLDER);
            calls.is_new(r"t\sub\in\y", 0);
            calls.is_new(r"t\z", 0);
            calls.also(is_told());
            calls.also(read(1, LONG, false));
            calls.also(is_told())
        });
        assert_eq!(said(&news(&found, 0)), ["new sub"]);
        assert_eq!(said(&news(&found, 1)), ["new z"])
    })
}
/// What is new is more than the read has room for, or than is kept. The program hears that it has to look for itself, and then goes on.
#[test]
fn news_without_room_are_lost_and_that_is_told() {
    alone(|| {
        let (_, found) = hears("t", false, 30, |calls| {
            calls.is_new(r"t\abc", 0);
            calls.also(is_told());
            for nth in 10..26 {
                calls.is_new(&format!(r"t\{nth}"), 0)
            }
            calls.also(read(1, LONG, false));
            calls.also(is_told());
            calls.also(read(2, 17, false));
            calls.is_new(r"t\def", 0);
            calls.also(is_told());
            calls.also(read(3, 18, false));
            calls.is_new(r"t\ghi", 0);
            calls.also(is_told())
        });
        let lost = (NtStatus::STATUS_NOTIFY_ENUM_DIR, 0);
        assert_eq!(ends(&found, 1), lost, "16 news, and room for 15");
        assert_eq!(ends(&found, 2), lost, "a byte too few");
        assert_eq!(said(&news(&found, 3)), ["new ghi"])
    })
}
/// `CancelIoEx`, and what is new before the next read isn't lost. The last handle ends a read too, and that is no error.
#[test]
fn a_read_ends_without_news() {
    alone(|| {
        let mut cancels = [0; 3];
        let (_, found) = hears("t", false, 9, |calls| {
            let cancel = |record| asks(Of::CancelsCall, [FOLDER, record, 0]);
            cancels[0] = calls.answers(cancel(at(0)));
            calls.also(is_told());
            cancels[1] = calls.answers(cancel(at(0)));
            calls.is_new(r"t\a", 0);
            calls.also(read(1, LONG, false));
            calls.also(is_told());
            calls.also(read(2, LONG, false));
            cancels[2] = calls.answers(cancel(0));
            calls.also(is_told());
            calls.also(read(3, LONG, false));
            calls.also(closes(FOLDER));
            calls.also(is_told())
        });
        let missing = u64::from(NtStatus::STATUS_NOT_FOUND.as_u32());
        assert_eq!(cancels.map(|nth| found.answers[nth]), [0, missing, 0]);
        for nth in [0, 2] {
            assert_eq!(ends(&found, nth), (NtStatus::STATUS_CANCELLED, 0))
        }
        assert_eq!(said(&news(&found, 1)), ["new a"]);
        assert_eq!(ends(&found, 3), (NtStatus::STATUS_NOTIFY_CLEANUP, 0))
    })
}
/// libuv hears of a read at a port, and gives no event. Each end is one packet, also if somebody takes the read back or closes the folder.
#[test]
fn a_port_hears_how_a_read_has_ended() {
    alone(|| {
        const KEY: u64 = 7;
        const ENTRY: u64 = 32;
        let machine = machine(2);
        let folder = letters("t");
        let name = letters(r"t\abc");
        let mut calls = Calls::new();
        calls.open(&watches(&folder));
        calls.also(asks(Of::MakesPort, []));
        let port = EVENT;
        calls.also(asks(Of::BindsToPort, [FOLDER, port, KEY]));
        let heard = |nth: u64| at(4) + nth * ENTRY;
        let reads = |nth: u64| Asks {
            first: [FOLDER, 0, 0, at(nth)],
            ..read(nth, LONG, false)
        };
        let hears = |nth| asks(Of::TakesPackets, [port, heard(nth), 1, 60_000]);
        calls.also(reads(0));
        calls.open(&Open {
            how: 2,
            ..Open::of(&name)
        });
        calls.also(hears(0));
        calls.also(reads(1));
        calls.also(asks(Of::CancelsCall, [FOLDER, at(1), 0]));
        calls.also(hears(1));
        calls.also(reads(2));
        calls.also(closes(FOLDER));
        calls.also(hears(2));
        let (_, found) = calls.run(&machine, &room_for(1));
        assert_eq!(said(&news(&found, 0)), ["new abc"]);
        let all = [
            (GOOD, 18),
            (NtStatus::STATUS_CANCELLED, 0),
            (NtStatus::STATUS_NOTIFY_CLEANUP, 0),
        ];
        for (nth, (status, bytes)) in (0..).zip(all) {
            let (to, how) = (found.block(heard(nth)), found.block(heard(nth) + 16));
            assert_eq!(to, [KEY, at(nth)], "packet {nth}");
            assert_eq!(how, [status.as_u32().into(), bytes], "packet {nth}");
            assert_eq!(ends(&found, nth), (status, bytes), "read {nth}")
        }
        nothing_is_left(machine);
    })
}
/// A program ends while its read waits, and nobody is left behind.
#[test]
fn a_read_goes_with_its_program() {
    alone(|| {
        let (_, found) = hears("t", true, 9, |calls| calls.is_new(r"x\y", 0));
        assert_eq!(ends(&found, 0).0, PENDING)
    })
}
// First there are handles of this thread until there's no room, and then so many of them go as the word behind the names says. From there on the program makes its calls, and its handles have the
// numbers that they always have.
code!(
    fills_its_room,
    "push rcx",
    "2: mov r10, -2",
    "xor edx, edx",
    "xor r8d, r8d",
    "xor r9d, r9d",
    "mov eax, 25",
    "syscall",
    "test eax, eax",
    "jz 2b",
    "mov rbx, [rsp]",
    "mov rbx, [rbx + 0x4000]",
    "mov r12d, 16",
    "3: test rbx, rbx",
    "jz 4f",
    "mov r10, r12",
    "xor edx, edx",
    "mov eax, 3",
    "syscall",
    "add r12, 4",
    "dec rbx",
    "jmp 3b",
    "4: pop rcx",
);
/// So many records are free as these calls begin.
fn with_so_much_left(free: u64, calls: &Calls) -> Found {
    let machine = machine(2);
    let code = [fills_its_room(), makes_calls()].concat();
    let mut data = calls.data();
    assert!(data.len() <= 0x4000, "the names are longer");
    data.resize(0x4000, 0);
    data.extend(bytes_of(&free));
    let hears = ends_with_its_code();
    let files = room_for(30);
    let its = program_with(&code, hears, DATA, THREAD, &data, DATA_PAGES, &files);
    let found = found(&calls.all, run(&machine, its));
    assert_eq!(found.end, DONE, "how the program ends");
    nothing_is_left(machine);
    found
}
/// Two for the drive's own folder, two for this one and two for the event. The read itself has eight: what the handle keeps about its reads, how they are told, the watch, its log, and the read with
/// its door.
#[test]
fn a_read_counts_for_its_container() {
    alone(|| {
        // Each time another one of its records is the first that has no room, and nothing is left of those before it.
        let refused = (6..14).map(|free| (free, NtStatus::STATUS_INSUFFICIENT_RESOURCES));
        for (free, says) in refused.chain([(14, PENDING)]) {
            let (calls, first) = begins_to_watch();
            let its = with_so_much_left(free, &calls).answers[first];
            assert_eq!(
                its,
                u64::from(says.as_u32()),
                "with {free}: one record too few"
            )
        }
        // The handle that goes has two.
        for free in [12, 13] {
            let (mut calls, _) = begins_to_watch();
            calls.also(closes(ROOT));
            let again = calls.answers(read(0, 1000, false));
            let its = with_so_much_left(free, &calls).answers[again];
            assert_eq!(its, u64::from(PENDING.as_u32()), "once there is room")
        }
    })
}
/// Sixteen files are new, and nobody reads that yet. Without the news there would be room for all in the first case too: the read, a file and its own news need 29 at most.
#[test]
fn news_that_nobody_reads_have_a_limit() {
    alone(|| {
        let lost = (NtStatus::STATUS_NOTIFY_ENUM_DIR, 0);
        // 12 bytes and one letter or two each, and the next one begins behind a multiple of four.
        for (free, says) in [(36, lost), (70, (GOOD, 256))] {
            let (mut calls, _) = begins_to_watch();
            calls.is_new(r"t\a", 0);
            calls.also(is_told());
            for nth in 0..16 {
                calls.is_new(&format!(r"t\{nth}"), 0)
            }
            calls.also(read(1, 1000, false));
            calls.also(is_told());
            let its = ends(&with_so_much_left(free, &calls), 1);
            assert_eq!(its, says, "with {free}: nothing is left for the last one")
        }
    })
}
fn begins_to_watch() -> (Calls, usize) {
    let mut calls = Calls::new();
    let folder = letters("t");
    calls.open(&watches(&folder));
    calls.also(an_event());
    let first = calls.answers(read(0, 1000, false));
    (calls, first)
}
/// By which handle, and for which changes (`folder_changes.json`). A second read isn't put behind the first one: that is ours.
#[test]
fn a_read_is_refused_as_on_windows() {
    alone(|| {
        let machine = machine(1);
        let [folder, file] = ["t", "file.txt"].map(letters);
        let mut calls = Calls::new();
        calls.open(&watches(&folder));
        calls.also(an_event());
        calls.open(&Open::of(&file));
        calls.open(&Open {
            rights: 0x80 | WAIT,
            ..watches(&folder)
        });
        let by = |handle| Asks {
            first: [handle, EVENT, 0, 0],
            ..read(0, LONG, false)
        };
        let of = |kinds| Asks {
            more: [at(0), at(0) + 16, LONG, kinds, 0],
            ..read(0, LONG, false)
        };
        let nowhere = Asks {
            more: [at(0), 8, LONG, KINDS, 0],
            ..read(0, LONG, false)
        };
        let all = [
            (by(NEXT), NtStatus::STATUS_INVALID_PARAMETER),
            (by(NEXT + 4), DENIED),
            (by(EVENT), NtStatus::STATUS_OBJECT_TYPE_MISMATCH),
            (by(NOBODYS), NtStatus::STATUS_INVALID_HANDLE),
            (of(0), NtStatus::STATUS_INVALID_PARAMETER),
            (of(0x1000), NtStatus::STATUS_INVALID_PARAMETER),
            (nowhere, NtStatus::STATUS_ACCESS_VIOLATION),
            (of(0xfff), PENDING),
            (of(0xfff), NtStatus::STATUS_NOT_IMPLEMENTED),
        ];
        let all = all.map(|(call, says)| (calls.answers(call), says));
        let (_, found) = calls.run(&machine, &room_for(1));
        for (nth, (call, says)) in all.into_iter().enumerate() {
            let is = u32::try_from(found.answers[call]).expect("a status");
            assert_eq!(NtStatus::from_raw(is), says, "read {nth}")
        }
        nothing_is_left(machine);
    })
}
