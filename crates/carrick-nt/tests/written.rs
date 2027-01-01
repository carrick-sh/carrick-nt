//! Files in the folder in memory have bytes: what is written there, where the handle is then, and when the disk is full. What it should be is from `write_rules.json`.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[macro_use]
mod ours;
mod opening;
use carrick_arch::PAGE;
use carrick_nt::{Folder, Room};
use carrick_nt_abi::{BasicInfo, FileFacts, FileTime, NtServiceId as Of, NtStatus};
use carrick_wire::bytes_of;
use common::*;
use opening::*;
use ours::*;

const FULL: NtStatus = NtStatus::STATUS_DISK_FULL;
const OVER: NtStatus = NtStatus::STATUS_END_OF_FILE;
/// `FILE_GENERIC_WRITE` without the right to write anywhere: `O_APPEND`, as libuv says it.
const APPENDS: u32 = 0x12_0114;
/// The handles that come after the drive's own.
const FIRST_FILE: u64 = ROOT + 4;
const SECOND_FILE: u64 = ROOT + 8;
/// Where the calls have their status block, and a read its bytes: 16 each.
const THEIRS: u64 = BLOCKS + 1024;
/// Where it's written what is known of a file. Before that there is room for the handles.
const FACTS: u64 = ROOM + 1024;
/// And what a handle says of itself, 128 bytes each.
const SAID: u64 = FACTS + 1024;
/// So many zeros, for a long write.
const ZEROS: u64 = DATA + 64 * PAGE as u64;

fn has_room(bytes: u64) -> Folder {
    let mut files = files();
    let files_too = 10.try_into().expect("room for some");
    let room = Room {
        files: files_too,
        bytes,
    };
    files.in_memory(room).expect("nobody else is called so");
    files
}
/// What a program does with its files, and what each step has to come to.
struct Steps {
    calls: Calls,
    /// Which call it is, what it says, how many bytes its block counts, and the bytes that a read has got.
    wanted: Vec<(usize, NtStatus, u64, Vec<u8>, String)>,
    known: Vec<(&'static str, Knows)>,
    /// How many questions there are, and what the first answers begin with.
    said: u64,
    first: Vec<Vec<u8>>,
}
/// What has to be so of a file.
type Knows = fn(&FileFacts) -> bool;
impl Steps {
    fn new() -> Steps {
        Steps {
            calls: Calls::new(),
            wanted: vec![],
            known: vec![],
            said: 0,
            first: vec![],
        }
    }
    fn opens(&mut self, name: &[u16], how: u32, rights: u32) {
        self.calls.open(&Open {
            how,
            rights: rights | WAIT,
            ..Open::of(name)
        })
    }
    /// These bytes lie with the names.
    fn lies(&mut self, bytes: &[u8]) -> u64 {
        let names = &mut self.calls.names;
        let at = NAMES + names.len() as u64;
        names.extend(bytes);
        names.resize(names.len().next_multiple_of(8), 0);
        at
    }
    fn block(&self) -> u64 {
        THEIRS + 32 * self.wanted.len() as u64
    }
    fn place(&mut self, at: Option<i64>) -> u64 {
        at.map_or(0, |at| self.lies(bytes_of(&at)))
    }
    fn also(&mut self, call: Asks, (status, count, bytes): (NtStatus, u64, &[u8]), what: &str) {
        let nth = self.calls.all.len();
        self.calls.also(call);
        let wanted = (nth, status, count, bytes.to_vec(), what.to_owned());
        self.wanted.push(wanted);
        assert!(self.wanted.len() <= 32, "more than there is room for");
    }
    fn writes(&mut self, file: u64, bytes: &[u8], at: Option<i64>, what: &str) {
        let (from, len) = (self.lies(bytes), bytes.len() as u64);
        self.writes_from(file, (from, len), at, (GOOD, len), what)
    }
    fn writes_from(
        &mut self,
        file: u64,
        (from, len): (u64, u64),
        at: Option<i64>,
        (status, count): (NtStatus, u64),
        what: &str,
    ) {
        let at = self.place(at);
        let call = Asks {
            number: Of::NtWriteFile.as_u32().into(),
            first: [file, 0, 0, 0],
            more: [self.block(), from, len, at, 0],
        };
        self.also(call, (status, count, b""), what)
    }
    /// Up to 15 bytes, and `wanted` is all that comes.
    fn reads(&mut self, file: u64, at: Option<i64>, wanted: &[u8], what: &str) {
        let at = self.place(at);
        let status = if wanted.is_empty() { OVER } else { GOOD };
        let block = self.block();
        let call = Asks {
            number: Of::NtReadFile.as_u32().into(),
            first: [file, 0, 0, 0],
            more: [block, block + 16, 15, at, 0],
        };
        self.also(call, (status, wanted.len() as u64, wanted), what)
    }
    fn is_cut(&mut self, file: u64, len: u64, status: NtStatus, what: &str) {
        let len = self.lies(bytes_of(&len));
        let call = Asks {
            number: Of::NtSetInformationFile.as_u32().into(),
            first: [file, self.block(), len, 8],
            more: [20, 0, 0, 0, 0],
        };
        self.also(call, (status, 0, b""), what)
    }
    /// `NtSetInformationFile` with this class and this record.
    fn sets(&mut self, file: u64, class: u64, (record, status): (&[u8], NtStatus), what: &str) {
        let its = self.lies(record);
        let call = Asks {
            number: Of::NtSetInformationFile.as_u32().into(),
            first: [file, self.block(), its, record.len() as u64],
            more: [class, 0, 0, 0, 0],
        };
        self.also(call, (status, 0, b""), what)
    }
    /// `NtQueryInformationFile` with this class and room for so many bytes.
    fn says(
        &mut self,
        file: u64,
        (class, room): (u64, u64),
        (status, count): (NtStatus, u64),
        what: &str,
    ) {
        let at = SAID + 128 * self.said;
        self.said += 1;
        let call = Asks {
            number: Of::TellsFile.as_u32().into(),
            first: [file, self.block(), at, room],
            more: [class, 0, 0, 0, 0],
        };
        self.also(call, (status, count, b""), what)
    }
    /// What the answers begin with.
    fn is_said(&mut self, wanted: &[&[u8]]) {
        self.first = wanted.iter().map(|its| its.to_vec()).collect()
    }
    /// When it was made and written to, and its marks and names then.
    fn is_known(&mut self, file: u64, what: &'static str, wanted: Knows) {
        let at = FACTS + (self.known.len() * size_of::<FileFacts>()) as u64;
        self.calls.also(asks(Of::TellsFacts, [file, at]));
        self.known.push((what, wanted))
    }
    fn are_as_wanted(self, room: u64) {
        let machine = machine(1);
        let (came, found) = self.calls.run(&machine, &has_room(room));
        for its in came {
            assert_eq!(its.status, GOOD, "it opens")
        }
        for (nth, (call, status, count, bytes, what)) in self.wanted.iter().enumerate() {
            let is = NtStatus::from_raw(u32::try_from(found.answers[*call]).expect("a status"));
            assert_eq!(is, *status, "{what}");
            let block = THEIRS + 32 * nth as u64;
            assert_eq!(found.block(block)[1], *count, "how many: {what}");
            let at = usize::try_from(block + 16 - ROOM).expect("in the room");
            let got = &found.room[at..at + bytes.len()];
            assert_eq!(got, &bytes[..], "{what}")
        }
        for (nth, wanted) in self.first.iter().enumerate() {
            let at = usize::try_from(SAID - ROOM).expect("in the room") + 128 * nth;
            let got = &found.room[at..at + wanted.len()];
            assert_eq!(got, &wanted[..], "answer {nth}")
        }
        for (nth, (what, is_so)) in self.known.iter().enumerate() {
            let its = facts_at(&found, FACTS, nth);
            assert!(is_so(&its), "{what}: {its:?}")
        }
        nothing_is_left(machine);
    }
}

/// Two handles of one file, each with a place of its own. What the one writes, the other one reads at once.
#[test]
fn what_is_written_is_there() {
    alone(|| {
        let name = letters("t\\f");
        let mut its = Steps::new();
        its.opens(&name, 2, WRITES);
        its.opens(&name, 1, READS);
        let (writes, reads) = (FIRST_FILE, SECOND_FILE);
        its.reads(reads, None, b"", "a new file is empty");
        its.writes(writes, b"hello", None, "the first five");
        its.reads(reads, None, b"hello", "what has come since it was opened");
        its.reads(reads, None, b"", "the end");
        its.writes(writes, b"x", Some(7), "behind the end");
        its.reads(reads, None, b"\0\0x", "zeros are between");
        its.writes(writes, b"y", None, "the handle is behind what it wrote");
        its.reads(reads, Some(0), b"hello\0\0xy", "all of it");
        its.writes(writes, b"", Some(100), "no bytes change nothing");
        its.reads(reads, Some(6), b"\0xy", "as long as before");
        its.is_cut(writes, 2, GOOD, "shorter");
        its.reads(reads, Some(0), b"he", "what is left");
        its.is_cut(writes, 4, GOOD, "longer");
        its.reads(reads, Some(0), b"he\0\0", "what was there has gone");
        its.is_cut(
            writes,
            u64::MAX,
            NtStatus::STATUS_INVALID_PARAMETER,
            "a length of -1",
        );
        its.is_cut(reads, 1, DENIED, "a handle that only reads");
        its.writes_from(reads, (ZEROS, 1), None, (DENIED, 0), "nor does it write");
        its.are_as_wanted(1 << 20)
    })
}
/// The answers of Windows to "a handle that may only append".
#[test]
fn an_append_goes_to_the_end() {
    alone(|| {
        let name = letters("t\\f");
        let mut its = Steps::new();
        its.opens(&name, 2, WRITES);
        its.opens(&name, 1, APPENDS);
        let (writes, appends) = (FIRST_FILE, SECOND_FILE);
        its.writes(writes, b"hello", None, "five bytes");
        its.writes(appends, b"abc", None, "from its first place");
        its.writes(appends, b"de", Some(1), "the place that it says");
        its.writes(writes, b"XY", Some(12), "somebody else writes further on");
        its.writes(appends, b"j", None, "behind that");
        its.is_cut(appends, 1, DENIED, "it can't cut");
        its.is_cut(writes, 3, GOOD, "somebody else can");
        its.writes(appends, b"lm", None, "at the new end");
        its.opens(&name, 1, READS);
        its.reads(ROOT + 12, None, b"hellm", "the file");
        its.are_as_wanted(1 << 20)
    })
}
/// If some of a program's bytes aren't there, nothing is written and no handle moves.
#[test]
fn half_a_buffer_changes_no_file() {
    alone(|| {
        let name = letters("t\\f");
        let mut its = Steps::new();
        its.opens(&name, 2, WRITES);
        its.opens(&name, 1, READS);
        let end = DATA + (DATA_PAGES * PAGE) as u64;
        let wrong = (NtStatus::STATUS_INVALID_USER_BUFFER, 0);
        its.writes(FIRST_FILE, b"hello", None, "five bytes");
        its.writes_from(FIRST_FILE, (end - 2, 4), None, wrong, "two are there");
        its.writes_from(FIRST_FILE, (0x5000_0000, 4), None, wrong, "none is there");
        its.reads(SECOND_FILE, None, b"hello", "as before");
        its.writes_from(
            FIRST_FILE,
            (0x5000_0000, 0),
            None,
            (GOOD, 0),
            "no bytes from nowhere",
        );
        its.writes(FIRST_FILE, b"!", None, "the handle has stayed");
        its.reads(SECOND_FILE, None, b"!", "behind the five");
        its.are_as_wanted(1 << 20)
    })
}
/// Whoever starts the program says how many bytes there can be. The first write beyond that puts in what has room, and the next one none.
#[test]
fn a_full_disk_takes_what_has_room() {
    alone(|| {
        let [name, other] = ["t\\f", "t\\g"].map(letters);
        let mut its = Steps::new();
        its.opens(&name, 2, WRITES);
        its.opens(&other, 2, WRITES);
        let (first, second) = (FIRST_FILE, SECOND_FILE);
        let page = PAGE as u64;
        let two = (GOOD, 2 * page);
        its.writes_from(first, (ZEROS, 3 * page), None, two, "two of three pages");
        its.writes_from(first, (ZEROS, 1), None, (FULL, 0), "one byte more");
        its.writes_from(second, (ZEROS, 1), None, (FULL, 0), "in another file");
        its.writes(first, b"over", Some(0), "over what is there");
        its.is_cut(first, 1, GOOD, "a page goes");
        its.writes(second, b"now", None, "and has room again");
        its.are_as_wanted(2 * page)
    })
}
const BASICS: u64 = 4;
const OLD: i64 = 126_444_736_001_234_567;
const SET: i64 = 126_700_000_007_654_321;
/// The times of making and of writing, and the marks.
fn says(made: i64, written: i64, marks: u32) -> BasicInfo {
    BasicInfo {
        made: FileTime(made),
        read: FileTime(0),
        written: FileTime(written),
        changed: FileTime(0),
        marks,
        unused: 0,
    }
}
/// A handle sets times and marks, and leaves alone from then on what it has set. Another handle of the same file doesn't (`time_rules.json`).
#[test]
fn times_and_marks_are_as_somebody_says() {
    /// To write, and to set marks.
    const SETS: u32 = WRITES | 0x100;
    alone(|| {
        let file = letters(r"t\f");
        let mut steps = Steps::new();
        steps.opens(&file, 2, SETS);
        steps.opens(&file, 1, SETS);
        let mut sets = |file, its: &BasicInfo, status, what: &str| {
            steps.sets(file, BASICS, (bytes_of(its), status), what)
        };
        let refused = NtStatus::STATUS_INVALID_PARAMETER;
        sets(
            FIRST_FILE,
            &says(OLD, SET, 2),
            GOOD,
            "both times, and hidden",
        );
        sets(FIRST_FILE, &says(-3, 0, 0x20), refused, "no such time");
        sets(FIRST_FILE, &says(0, 0, 0x10), refused, "no folder");
        sets(FIRST_FILE, &says(0, 0, 0), GOOD, "nothing at all");
        steps.is_known(FIRST_FILE, "as it was said", |its| {
            (its.made, its.changed, its.attributes) == (OLD as u64, SET as u64, 2)
        });
        steps.writes(FIRST_FILE, b"new", None, "it writes");
        steps.is_known(FIRST_FILE, "this handle leaves it alone", |its| {
            its.changed == SET as u64
        });
        steps.writes(SECOND_FILE, b"new", None, "another one writes");
        steps.is_known(FIRST_FILE, "the other one doesn't", |its| {
            its.made == OLD as u64 && its.changed > SET as u64 && its.attributes == 2
        });
        // Now the first one changes it again, and that is later still.
        steps.sets(
            SECOND_FILE,
            BASICS,
            (bytes_of(&says(0, OLD, 1)), GOOD),
            "read-only",
        );
        steps.sets(
            FIRST_FILE,
            BASICS,
            (bytes_of(&says(0, -2, 0)), GOOD),
            "let go",
        );
        steps.writes(FIRST_FILE, b"new", None, "once more");
        steps.is_known(FIRST_FILE, "it's now", |its| {
            its.changed > SET as u64 && its.attributes == 1
        });
        steps.are_as_wanted(1 << 20)
    })
}
const COPIES: &str = include_str!("../../../tests/oracle/receipts/copy_rules.json");
/// What a handle is for opens once more by it, also to change it, and who shares what counts as always.
#[test]
fn a_file_opens_again_as_on_windows() {
    const MARKS: u32 = 0x80;
    const OF_IT: u32 = 0x100;
    const DELETES: u32 = 0x1_0000;
    const WITH_ITS_HANDLE: u32 = 0x0400_0000;
    let rights = [READS, 0, WRITES, READS | WRITES, MARKS, OF_IT, DELETES];
    let name = r"C:\t\f";
    /// Makes the file, gives it marks, and has it open from the entry 3 on.
    fn begins<'a>(name: &'a str, marks: u32, rights: u32, shares: u32) -> Vec<Step<'a>> {
        let new = Step {
            how: 1,
            ..Step::opens(WRITES, 0, name)
        };
        let marked = Step::gets_marks(name, marks);
        let first = Step::opens(rights, shares, name);
        vec![new, Step::closes(0), marked, first]
    }
    let error = |its: (u64, u64)| if its.0 == NO_HANDLE { its.1 } else { 0 };
    alone(move || {
        let machine = machine(1);
        // Each of these opens, and closes again at once.
        let each = |mut steps: Vec<Step<'_>>, again: &[(u32, u32)]| {
            for (rights, shares) in again {
                let nth = steps.len();
                steps.extend([Step::again(3, *rights, *shares, 0), Step::closes(nth)])
            }
            let came = with_kernel32(&machine, has_room(1 << 20), &steps);
            assert_ne!(came[3].0, NO_HANDLE, "the first one");
            let its = came[4..].chunks(2).map(|both| error(both[0]));
            its.collect::<Vec<_>>()
        };
        for (marks, called) in [(0x80, "a file"), (1, "a read-only file")] {
            for (has, first) in [(READS, "reads"), (0, "may do nothing")] {
                let head = format!("{called}, and the first handle {first} and shares all");
                let both = rights.map(|its| [(its, ALL_SHARED), (its, 0)]);
                let ours = each(begins(name, marks, has, ALL_SHARED), &both.concat());
                for (line, ours) in below_of(COPIES, &head).iter().zip(ours.chunks(2)) {
                    let (_, its) = line.split_once(": ").expect("two parts");
                    let all = its.split([';', ' ']).next();
                    let alone = its.rsplit(' ').next();
                    let theirs = [all, alone].map(|its| its.expect("a number").to_string());
                    let ours = [ours[0], ours[1]].map(|its| its.to_string());
                    assert_eq!(ours, theirs, "{head}, {line}")
                }
            }
        }
        let head = "the first handle reads and shares only reading";
        let ours = each(
            begins(name, 0x80, READS, 1),
            &rights.map(|its| (its, ALL_SHARED)),
        );
        for (line, ours) in below_of(COPIES, head).iter().zip(ours) {
            assert!(
                line.ends_with(&format!(": {ours}")),
                "{head}, {line}: {ours}"
            )
        }
        // It goes with a handle that came in this way, and until the last one is closed the others open once more.
        let goes = "  it goes with its handle: 0, and then `one` is not in the list (2)";
        let last = "  it goes with the last handle: 0x0; again 0, and with that handle closed 0";
        for line in [goes, last] {
            assert!(COPIES.contains(&format!("\\n{line}\\r")), "{line}")
        }
        let mut steps = begins(name, 0x80, READS, ALL_SHARED);
        steps.extend([
            Step::again(3, READS, ALL_SHARED, WITH_ITS_HANDLE),
            Step::closes(4),
            Step::opens(READS, ALL_SHARED, name),
            Step::again(3, READS, ALL_SHARED, 0),
            Step::closes(3),
            Step::again(7, READS, ALL_SHARED, 0),
            Step::closes(7),
            Step::closes(9),
            Step::marks(name),
        ]);
        let came = with_kernel32(&machine, has_room(1 << 20), &steps);
        let [with_it, by_name, again, and_again] = [4, 6, 7, 9].map(|nth| error(came[nth]));
        assert_eq!([with_it, by_name, again, and_again], [0, 5, 0, 0]);
        assert_eq!(came[12], (u64::from(u32::MAX), 2), "the file has gone");
        nothing_is_left(machine);
    })
}
/// What libuv does for `fs.fchmod`: it opens the file once more by a handle that only writes, asks for its marks, and sets others. Then it has gone somewhere else, and that changes nothing.
#[test]
fn a_handle_sets_marks_once_it_is_open_again() {
    const NAMED: u64 = 65;
    alone(|| {
        let file = letters(r"t\f");
        let mut steps = Steps::new();
        steps.opens(&file, 2, WRITES | 0x1_0000);
        steps.sets(FIRST_FILE, NAMED, (&called(0, "g"), GOOD), "another name");
        for rights in [0x100, WRITES] {
            steps.calls.open(&Open {
                root: FIRST_FILE,
                rights: rights | WAIT,
                ..Open::of(&[])
            })
        }
        let (marks, writes) = (SECOND_FILE, ROOT + 12);
        let read_only = says(0, 0, 1);
        steps.sets(marks, BASICS, (bytes_of(&read_only), GOOD), "read-only");
        steps.writes(writes, b"new", None, "it may write already");
        steps.is_known(FIRST_FILE, "all three are of one file", |its| {
            (its.attributes & 1, its.len) == (1, 3)
        });
        steps.are_as_wanted(1 << 20)
    })
}
/// Four times that differ. Who asks by a handle gets each of them, and so does `GetFileAttributesExW` with the two that come first in `a_copy_is_as_old_as_its_file`.
#[test]
fn each_time_is_its_own() {
    /// `FileAllInformation`, which begins with the same record.
    const ALL: u64 = 18;
    alone(|| {
        let file = letters(r"t\f");
        let mut steps = Steps::new();
        steps.opens(&file, 2, WRITES | 0x100);
        let its = BasicInfo {
            read: FileTime(SET - 1),
            changed: FileTime(SET + 1),
            ..says(OLD, SET, 2)
        };
        steps.sets(FIRST_FILE, BASICS, (bytes_of(&its), GOOD), "all four");
        steps.says(FIRST_FILE, (BASICS, 40), (GOOD, 40), "the record alone");
        let too_short = NtStatus::STATUS_BUFFER_OVERFLOW;
        steps.says(FIRST_FILE, (ALL, 104), (too_short, 104), "all of it");
        let wrong = NtStatus::STATUS_INFO_LENGTH_MISMATCH;
        steps.says(FIRST_FILE, (BASICS, 39), (wrong, 0), "a byte too few");
        steps.is_said(&[bytes_of(&its), bytes_of(&its)]);
        steps.are_as_wanted(1 << 20)
    })
}
/// A copy was last written to when the first file was, and so was a copy of that one over another file. `copy_rules.json` says it of a file that somebody has written long ago.
#[test]
fn a_copy_is_as_old_as_its_file() {
    alone(|| {
        let machine = machine(1);
        let recorded = include_str!("../../../tests/oracle/receipts/copy_rules.json");
        assert!(recorded.contains(
            "CopyFileW onto nothing: 0; two is 5 bytes, marks 0x20, 1 names, written long ago"
        ));
        let (one, two) = (r"C:\t\1", r"C:\t\2");
        let steps = [
            Step {
                how: 1,
                ..Step::opens(WRITES, 0, two)
            },
            Step::closes(0),
            Step::was_written(two),
            Step::copies("C:\\file.txt\0C:\\t\\1"),
            Step::gets_marks(one, 0x80),
            Step::copies("C:\\t\\1\0C:\\t\\2"),
            Step::was_written(r"C:\file.txt"),
            Step::was_written(one),
            Step::was_written(two),
            Step::was_read(one),
        ];
        let came = with_kernel32(&machine, has_room(1 << 20), &steps);
        let [new, first, marks, second, a, b, c, read] = came[2..] else {
            panic!("an answer for each")
        };
        assert_eq!([first, marks, second].map(|its| its.0), [1; 3], "{came:?}");
        let times = [a, b, c].map(|its| its.0);
        assert!(times[0] != 0 && times[0] < new.0, "a file of the image");
        assert_eq!(times, [times[0]; 3], "when they were written to");
        assert!(read.0 > new.0, "it was made and read after that");
        nothing_is_left(machine);
    })
}
/// `FILE_RENAME_INFORMATION` with a name.
fn called(root: u64, name: &str) -> Vec<u8> {
    let name = letters(name);
    let words = [0, root, name.len() as u64 * 2];
    let head = words.iter().flat_map(bytes_of).copied();
    let mut its: Vec<u8> = head.take(20).collect();
    its.extend(name.iter().flat_map(bytes_of));
    // No record is shorter than its head.
    its.resize(its.len().max(24), 0);
    its
}
/// A name without a folder is for the folder where the file is. If another handle has taken the file away from there, it stays where it is, and nobody finds its new folder yet: Windows would.
#[test]
fn a_file_is_called_something_else_beside_its_old_name() {
    const NAMED: u64 = 65;
    const DELETES: u32 = 0x1_0000;
    const THIRD_FILE: u64 = ROOT + 12;
    alone(|| {
        let unwritten = NtStatus::STATUS_NOT_IMPLEMENTED;
        let (folder, file) = (letters(r"t\d"), letters(r"t\f"));
        let mut its = Steps::new();
        its.calls.open(&Open {
            how: 2,
            rights: READS | WAIT | DELETES,
            options: A_FOLDER,
            ..Open::of(&folder)
        });
        its.opens(&file, 2, WRITES | DELETES | 0x100);
        its.opens(&file, 1, READS | DELETES);
        let (first, second) = (SECOND_FILE, THIRD_FILE);
        its.sets(first, BASICS, (bytes_of(&says(0, 0, 0x80)), GOOD), "saved");
        let mut names = |file, root, name: &str, status, what: &str| {
            its.sets(file, NAMED, (&called(root, name), status), what)
        };
        names(second, 0, "g", GOOD, "beside");
        let no_name = NtStatus::STATUS_OBJECT_NAME_INVALID;
        names(second, 0, r"d\h", no_name, "a folder in the name");
        names(second, 0, "h*", no_name, "no name for a file");
        names(second, 0, r"\??\C:\t\h", unwritten, "a whole path");
        let wrong = NtStatus::STATUS_INVALID_PARAMETER;
        names(second, FIRST_FILE, r"\h", wrong, "a whole path with a root");
        names(second, first, "h", wrong, "the root is a file");
        names(first, FIRST_FILE, "g", GOOD, "into the folder");
        names(second, 0, "h", unwritten, "it isn't there any more");
        names(first, FIRST_FILE, "h", GOOD, "its folder is known");
        names(FIRST_FILE, ROOT, r"t\e", DENIED, "something in it is open");
        its.is_known(second, "it has one name, and nobody has saved it", |its| {
            (its.links, its.attributes) == (1, 0x20)
        });
        its.are_as_wanted(1 << 20)
    })
}
/// A folder keeps its name while something below it is open, also if that was opened below the folder's own handle and lies two folders further down. Who only looks for something there holds nothing.
#[test]
fn a_folder_moves_once_all_below_is_closed() {
    const NAMED: u64 = 65;
    const DELETES: u32 = 0x1_0000;
    /// Each of these comes after the drive's own handle, in this order.
    const FOLDER: u64 = ROOT + 4;
    const BELOW: u64 = ROOT + 8;
    const FILE: u64 = ROOT + 12;
    alone(|| {
        let [folder, below, file] = [r"t\d", "e", r"e\f"].map(letters);
        let mut its = Steps::new();
        let mut makes = |root, name, rights, options| {
            its.calls.open(&Open {
                root,
                how: 2,
                rights: rights | WAIT,
                options,
                ..Open::of(name)
            })
        };
        makes(ROOT, &folder, READS | DELETES, A_FOLDER);
        makes(FOLDER, &below, READS, A_FOLDER);
        makes(FOLDER, &file, WRITES, WAITS);
        let mut moves = |to: &str, status, what: &str| {
            its.sets(FOLDER, NAMED, (&called(ROOT, to), status), what)
        };
        moves(r"t\x", DENIED, "a folder and a file are open");
        its.calls.also(asks(Of::NtClose, [BELOW]));
        let mut moves = |to: &str, status, what: &str| {
            its.sets(FOLDER, NAMED, (&called(ROOT, to), status), what)
        };
        moves(r"t\x", DENIED, "only the file is open");
        its.writes(FILE, b"new", None, "it's as before");
        its.calls.also(asks(Of::NtClose, [FILE]));
        let missing = called(ROOT, r"t\d\e\nowhere\x");
        let no_path = NtStatus::STATUS_OBJECT_PATH_NOT_FOUND;
        its.sets(
            FOLDER,
            NAMED,
            (&missing, no_path),
            "a way that ends below it",
        );
        its.sets(
            FOLDER,
            NAMED,
            (&called(ROOT, r"t\x"), GOOD),
            "all is closed",
        );
        its.sets(
            FOLDER,
            NAMED,
            (&called(ROOT, r"t\d"), GOOD),
            "and back again",
        );
        its.are_as_wanted(1 << 20)
    })
}
/// Whoever empties a file as it's opened writes to it, also with a handle that only reads. So everybody else who has it open has to share that.
#[test]
fn who_empties_a_file_writes_to_it() {
    alone(|| {
        let machine = machine(1);
        let writes = below("somebody has it open, and another one wants it empty");
        let reads = below_of(
            include_str!("../../../tests/oracle/receipts/copy_rules.json"),
            "CREATE_ALWAYS by a handle that only reads, beside somebody who reads",
        );
        let writes = writes.into_iter().map(|line| (WRITES, line));
        let reads = reads.into_iter().map(|line| (READS, line));
        let mut refused = 0;
        for (rights, line) in writes.chain(reads) {
            let (what, rest) = line.split_once(": ").expect("two parts");
            let (theirs, _) = rest.split_once(';').expect("two parts");
            let (shares, how) = what.split_once(", ").unwrap_or((what, "CREATE_ALWAYS"));
            let shares = match shares {
                "it shares all" | "and shares all" => ALL_SHARED,
                "it shares reading" => 1,
                "it shares writing" => 2,
                "it shares both of these" | "and shares no deleting" => 3,
                "and shares no writing" => 5,
                other => panic!("nobody knows {other}"),
            };
            let name = r"C:\t\f";
            let first = Step {
                how: 1,
                ..Step::opens(READS, shares, name)
            };
            let second = Step {
                how: if how == "CREATE_ALWAYS" { 2 } else { 5 },
                ..Step::opens(rights, ALL_SHARED, name)
            };
            // Whoever comes then shares only reading.
            let third = Step::opens(READS, 1, name);
            let came = with_kernel32(&machine, has_room(1 << 20), &[first, second, third]);
            let error = match came[1] {
                (NO_HANDLE, error) => error,
                // Something was there, and a yes says so.
                (_, 0 | 183) => 0,
                (_, other) => panic!("{what}: a handle, and error {other}"),
            };
            assert_eq!(error.to_string(), theirs, "{what}");
            refused += usize::from(error == 32);
            let is_beside = came[2].0 != NO_HANDLE;
            if rights == READS {
                assert!(is_beside, "{what}: it's empty, and nobody writes any more")
            }
        }
        assert_eq!(refused, 3, "beside those who share no writing");
        nothing_is_left(machine);
    })
}
