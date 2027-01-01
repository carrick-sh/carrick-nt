//! Every line of `open_rules.json` about dispositions, kinds, marks, rights and sharing is read here, and the rules have to say the same. A line that nobody understands is an error too.
use carrick_nt_abi::{FileMarks, FileRights, FileShares, NtStatus};
use carrick_nt_user::{Claim, Comes, FileAsked, FileDone, NewNames, Openers, There, may_name};

const RECORDED: &str = include_str!("../../../tests/oracle/receipts/open_rules.json");
/// All lines of the program, as it has written them.
fn lines() -> Vec<String> {
    let (_, from) = RECORDED
        .split_once("\"stdout_raw\": \"")
        .expect("it says something");
    let (its, _) = from.split_once("\",\n").expect("it ends");
    let lines = its.split("\\r\\n").map(|line| line.replace("\\\\", "\\"));
    lines.collect()
}
/// Those that follow the one that begins like this, for as long as they belong to it. No other one may begin so.
fn below(head: &str) -> Vec<String> {
    let all = lines();
    let mut heads = (0..all.len()).filter(|at| format!("{}\n", all[*at]).starts_with(head));
    let at = heads.next().expect("somebody says so");
    assert_eq!(heads.next(), None, "`{head}` is there twice");
    let found = all[at + 1..]
        .iter()
        .take_while(|line| line.starts_with("  "));
    let found: Vec<String> = found.map(|line| line.trim().to_owned()).collect();
    assert!(!found.is_empty(), "nothing is below `{head}`");
    found
}
const READ: u32 = 0x8000_0000;
const WRITE: u32 = 0x4000_0000;
const DELETE: u32 = 0x1_0000;
const WAIT: u32 = 0x10_0000;
const WAITS: u32 = 0x20;
const ALL: u32 = 7;
/// By the word that the program has for it.
fn right(word: &str) -> u32 {
    match word {
        "nothing" => 0,
        "read" => 0x1,
        "write" => 0x2,
        "append" => 0x4,
        "execute" => 0x20,
        "delete" => DELETE,
        "read marks" => 0x80,
        "write marks" => 0x100,
        "read more marks" => 0x8,
        "write more marks" => 0x10,
        "see who may" => 0x2_0000,
        "say who may" => 0x4_0000,
        "all reading" => READ,
        "all writing" => WRITE,
        "all that it may" => 0x0200_0000,
        _ => panic!("nobody knows the right `{word}`"),
    }
}
/// What such a handle gets on Windows. `CreateFileW` adds two, and this program may do everything.
fn granted(said: u32) -> FileRights {
    let its = FileRights::of(said);
    if its.has(FileRights::AS_MUCH_AS_IT_MAY) {
        FileRights::ALL
    } else {
        its.with(FileRights::TO_ASK)
    }
}
#[test]
fn a_right_stands_for_those_of_windows() {
    let all = lines();
    let mut seen = 0;
    for line in all.iter().filter(|line| line.contains(": it has 0x")) {
        let (word, rest) = line.split_once(": it has 0x").expect("two parts");
        let (has, rest) = rest.split_once(", it reads ").expect("a number");
        let has = u32::from_str_radix(has, 16).expect("a number");
        let its = granted(right(word));
        assert_eq!(its.as_u32(), has, "{word}");
        assert_eq!(
            its.has(FileRights::READ),
            rest.starts_with("0,"),
            "{word}: it reads"
        );
        let writes = its.has_one_of(FileRights::WRITE.with(FileRights::APPEND));
        assert_eq!(writes, rest.contains("it writes 0,"), "{word}: it writes");
        let asked =
            FileAsked::of(right(word) | 0x10_0080, 0x80, ALL, 1, WAITS).expect("a way to open");
        let read_only = asked.finds(Some(There::File(FileMarks::READ_ONLY)));
        assert_eq!(
            read_only.is_ok(),
            rest.ends_with("a read-only file 0"),
            "{word}: read-only"
        );
        seen += 1
    }
    assert!(seen > 0, "no line is about rights")
}

fn claim(said: u32, shares: FileShares) -> Option<Claim> {
    Claim::of(granted(said), shares)
}
/// Whether the second one may come while the first one is there, in error numbers.
fn beside(first: Option<Claim>, second: Option<Claim>) -> u32 {
    let mut there = Openers::default();
    if let Some(first) = first {
        there.enters(first).expect("nobody else is there")
    }
    let before = there;
    match second.map_or(Ok(()), |second| there.enters(second)) {
        Ok(()) => 0,
        Err(why) => {
            assert_eq!(why, NtStatus::STATUS_SHARING_VIOLATION);
            assert_eq!(there, before, "whoever is refused leaves something");
            32
        }
    }
}
fn number(word: &str) -> u32 {
    word.parse()
        .unwrap_or_else(|_| panic!("no number: `{word}`"))
}
#[test]
fn whoever_shares_nothing_is_alone() {
    let nothing = FileShares::NOTHING;
    for line in below("somebody reads and shares nothing, and then one") {
        let (word, rest) = line.split_once(": it comes ").expect("two parts");
        let (comes, rest) = rest.split_once("; it was there ").expect("two parts");
        let right = right(word);
        let its = beside(claim(READ, nothing), claim(right, FileShares::ALL));
        assert_eq!(its, number(comes), "{word}: it comes to a reader");
        let there: Vec<u32> = rest.split(' ').map(number).collect();
        let ours = [READ, WRITE, DELETE]
            .map(|its| beside(claim(right, nothing), claim(its, FileShares::ALL)));
        assert_eq!(there, ours, "{word}: it was there first")
    }
    let its = lines();
    let copy = its
        .iter()
        .find(|line| line.starts_with("a handle that shares nothing, and its copy"));
    assert_eq!(
        copy.expect("a copy").as_str(),
        "a handle that shares nothing, and its copy: 32, the first closed 32, both 0"
    )
}
#[test]
fn one_thing_is_shared_and_not_the_others() {
    let shares = |word: &str| match word {
        "reading" => FileShares::READING,
        "writing" => FileShares::WRITING,
        "deleting" => FileShares::DELETING,
        "both of these" => FileShares::READING.with(FileShares::WRITING),
        "all" => FileShares::ALL,
        _ => panic!("nobody shares `{word}`"),
    };
    for line in below("somebody reads and shares only one thing") {
        let (word, rest) = line.split_once(": it appends ").expect("two parts");
        let words = rest
            .replace(" it executes ", " ")
            .replace(" all that it may ", " ");
        let theirs: Vec<u32> = words
            .split(", ")
            .flat_map(|its| its.split(','))
            .map(str::trim)
            .map(number)
            .collect();
        let ours = ["append", "execute", "all that it may"]
            .map(|its| beside(claim(1, shares(word)), claim(right(its), FileShares::ALL)));
        assert_eq!(theirs, ours, "it shares {word}")
    }
    for line in below("somebody has it open, and another one wants it empty") {
        let rest = line.strip_prefix("it shares ").expect("a share");
        let (word, rest) = rest.split_once(", ").expect("two parts");
        let (_, rest) = rest.split_once(": ").expect("two parts");
        let (error, _) = rest.split_once(';').expect("two parts");
        let its = beside(claim(READ, shares(word)), claim(WRITE, FileShares::ALL));
        assert_eq!(its, number(error), "it shares {word}")
    }
}
/// All that somebody can do and share, against all of another one. The rule is said once more here, one thing after the other.
#[test]
fn each_one_lets_the_other_do_what_it_does() {
    let does = [1, 2, DELETE];
    let one = |bits: u32| {
        let rights = (0..3).filter(|nr| bits & 1 << nr != 0).map(|nr| does[nr]);
        let shares = FileShares::of(bits >> 3).expect("three bits");
        (
            rights.fold(FileRights::of(0), |all, its| all.with(FileRights::of(its))),
            shares,
        )
    };
    for (first, second) in (0..64).flat_map(|first| (0..64).map(move |second| (first, second))) {
        let lets = |who: u32, other: u32| {
            (0..3).all(|nr| other >> nr & 1 == 0 || who >> (nr + 3) & 1 == 1)
        };
        let counts = first & 7 != 0 && second & 7 != 0;
        let fits = !counts || (lets(first, second) && lets(second, first));
        let [a, b] = [first, second]
            .map(one)
            .map(|(rights, shares)| Claim::of(rights, shares));
        assert_eq!(
            beside(a, b),
            if fits { 0 } else { 32 },
            "{first:#o} and then {second:#o}"
        )
    }
}
/// Three are there, and go in another order. Nobody is left, and each of them counts for as long as it's there.
#[test]
fn whoever_goes_counts_no_more() {
    let reads = Claim::of(FileRights::READ, FileShares::READING).expect("it counts");
    let alone = Claim::of(FileRights::READ, FileShares::NOTHING).expect("it counts");
    let mut there = Openers::default();
    for _ in 0..3 {
        there.enters(reads).expect("all of them share it")
    }
    for left in (0..3).rev() {
        assert!(there.enters(alone).is_err(), "somebody is still there");
        there.leaves(reads);
        assert_eq!(there.is_empty(), left == 0)
    }
    assert_eq!(there, Openers::default());
    there.enters(alone).expect("nobody is there");
    assert!(there.enters(reads).is_err())
}

fn there(word: &str) -> Option<There> {
    let marks = |bits| Some(There::File(FileMarks::of(bits)));
    match word {
        "nothing" => None,
        "a file" => marks(0x20),
        "a read-only file" => marks(0x21),
        "a hidden file" => marks(0x22),
        "a file of the system" => marks(0x24),
        "a folder" => Some(There::Folder),
        _ => panic!("nobody knows `{word}`"),
    }
}
fn disposition(word: &str) -> u32 {
    match word {
        "supersede" => 0,
        "open" => 1,
        "create" => 2,
        "open or create" => 3,
        "overwrite" => 4,
        "overwrite or create" => 5,
        "a sixth one" => 6,
        _ => panic!("nobody knows `{word}`"),
    }
}
/// As a line has it: the status, and the number in the block, which stays 77 if nothing was done.
fn said(its: Result<carrick_nt_user::FileDone, NtStatus>) -> String {
    match its {
        Ok(done) => format!("0x0, the block says {}", done as u8),
        Err(why) => format!("{:#x}, the block says 77", why.as_u32()),
    }
}
fn asks(rights: u32, marks: u32, how: u32, options: u32) -> Result<FileAsked, NtStatus> {
    let its = FileAsked::of(rights, marks, ALL, how, options)?;
    its.kinds_agree()?;
    Ok(its)
}
#[test]
fn each_disposition_does_what_windows_does() {
    let mut seen = 0;
    for before in [
        "nothing",
        "a file",
        "a read-only file",
        "a hidden file",
        "a file of the system",
        "a folder",
    ] {
        let head = format!("`NtCreateFile`, and before it was {before}\n");
        for line in below(&head) {
            let (how, rest) = line.split_once(", to ").expect("two parts");
            let (wants, rest) = rest.split_once(": ").expect("two parts");
            let rights = if wants == "read" { READ } else { WRITE } | WAIT;
            let its = asks(rights, 0x80, disposition(how), WAITS);
            let its = its.and_then(|its| its.finds(there(before)));
            let (theirs, _) = rest.split_once(';').expect("two parts");
            assert_eq!(said(its), theirs, "{before}: {how}, to {wants}");
            seen += 1
        }
    }
    assert!(seen > 0)
}
#[test]
fn a_mark_has_to_be_said_again() {
    for line in below("the marks that a program says count") {
        let (before, rest) = line.split_once(", ").expect("two parts");
        let (marks, rest) = rest.split_once(": ").expect("two parts");
        let bits = match marks {
            "read-only" => 1,
            "hidden" => 2,
            "both others" => 6,
            _ => panic!("nobody knows `{marks}`"),
        };
        let its = asks(WRITE | WAIT, bits, 5, WAITS).and_then(|its| its.finds(there(before)));
        let status = its.map_or_else(|why| why.as_u32(), |_| 0);
        let (theirs, _) = rest.split_once(',').expect("two parts");
        assert_eq!(format!("{status:#x}"), theirs, "{before}, {marks}")
    }
}
#[test]
fn a_folder_is_no_file() {
    let mut seen = 0;
    for line in lines().iter().filter(|line| line.starts_with("there is ")) {
        let rest = line.strip_prefix("there is ").expect("a line");
        let (before, rest) = rest.split_once(", ").expect("two parts");
        let (how, rest) = rest.split_once(", and it wants ").expect("two parts");
        let (wants, rest) = rest.split_once(": ").expect("two parts");
        let options = match wants {
            "either" => 0,
            "a folder" => 0x1,
            "a file" => 0x40,
            "both" => 0x41,
            "either, for a backup" => 0x4000,
            _ => panic!("nobody wants `{wants}`"),
        };
        let its = asks(READ | WAIT, 0x80, disposition(how), options | WAITS);
        let its = its.and_then(|its| its.finds(there(before)));
        let (theirs, _) = rest.split_once(';').expect("two parts");
        assert_eq!(said(its), theirs, "{before}, {how}, {wants}");
        seen += 1
    }
    assert!(seen > 0)
}
/// One thing is wrong with each of these, and a file is there.
#[test]
fn a_wrong_number_is_refused() {
    let all = lines();
    let good = [READ | WAIT, 0x80, ALL, 1, WAITS];
    for (what, asked) in [
        ("nothing wrong", good),
        ("a sixth disposition", [good[0], 0x80, ALL, 6, WAITS]),
        (
            "an option that nobody has",
            [good[0], 0x80, ALL, 1, WAITS | 0x8000_0000],
        ),
        ("both kinds", [good[0], 0x80, ALL, 1, WAITS | 0x41]),
        ("a share that nobody has", [good[0], 0x80, 8, 1, WAITS]),
        (
            "a mark that nobody has",
            [good[0], 0x8000_0000, ALL, 1, WAITS],
        ),
        (
            "a right that nobody has",
            [0x0c00_0000 | WAIT, 0x80, ALL, 1, WAITS],
        ),
        ("it waits without the right to", [1, 0x80, ALL, 1, WAITS]),
        ("both ways to wait", [good[0], 0x80, ALL, 1, WAITS | 0x10]),
        (
            "it goes with its handle, without the right to",
            [good[0], 0x80, ALL, 1, WAITS | 0x1000],
        ),
        (
            "a folder that is overwritten",
            [good[0], 0x80, ALL, 4, WAITS | 1],
        ),
        (
            "a folder that is superseded",
            [good[0], 0x80, ALL, 0, WAITS | 1],
        ),
        (
            "a sixth disposition, a share that nobody has",
            [good[0], 0x80, 8, 6, WAITS],
        ),
    ] {
        let [rights, marks, shares, how, options] = asked;
        let its = FileAsked::of(rights, marks, shares, how, options);
        let its = its.and_then(|its| its.kinds_agree().map(|()| its));
        let its = its.and_then(|its| its.finds(there("a file")));
        let line = format!("{what}: {}", said(its));
        assert!(all.contains(&line), "Windows doesn't say `{line}`")
    }
    // `NtCreateFile` with nothing, and calls that don't wait: "they don't 0xc0000022".
    let nothing = FileAsked::of(0, 0x80, ALL, 1, 0).and_then(|its| its.finds(there("a file")));
    assert_eq!(nothing, Err(NtStatus::STATUS_ACCESS_DENIED));
    let theirs = "`NtCreateFile` to nothing: its calls wait 0xc000000d with 0x0, they don't 0xc0000022 with 0x0";
    assert!(all.iter().any(|line| line == theirs))
}
/// The file is open and shared with nobody. What else is wrong is named before that.
#[test]
fn sharing_is_asked_last() {
    let lines = below("the file is open, and shared with nobody");
    for line in lines {
        let (marks, line) = line
            .strip_prefix("read-only, ")
            .map_or((0x20, line.as_str()), |its| (0x21, its));
        let (what, theirs) = line.split_once(": ").expect("two parts");
        let (rights, said_marks, how, options) = match what {
            "read it" => (READ, 0x80, 1, 0),
            "write it" => (WRITE, 0x80, 1, 0),
            "make it" => (READ, 0x80, 2, 0),
            "open it as a folder" => (READ, 0x80, 1, 1),
            "overwrite it" => (READ, 0x80, 4, 0),
            "overwrite it with another mark" => (READ, 2, 4, 0),
            "supersede it" => (READ, 0x80, 0, 0),
            _ => panic!("nobody knows `{what}`"),
        };
        let its = asks(rights | WAIT, said_marks, how, options | WAITS)
            .expect("nothing is wrong with it");
        let done = its.finds(Some(There::File(FileMarks::of(marks))));
        let mut there = Openers::default();
        there
            .enters(claim(READ, FileShares::NOTHING).expect("it counts"))
            .expect("nobody is there");
        let done = done.and_then(|done| {
            Claim::of(its.rights, its.shares).map_or(Ok(()), |claim| there.enters(claim))?;
            Ok(done)
        });
        assert_eq!(said(done), theirs, "{marks:#x}: {what}")
    }
}
/// Ours, and not Windows': all files stay as they are, and new ones come only where there is a place for them. Whoever wants a handle to change one hears that they may not.
#[test]
fn a_file_changes_only_in_the_folder_in_memory() {
    let refused = Err(NtStatus::STATUS_ACCESS_DENIED);
    let opened = |rights| asks(rights | WAIT, 0x80, 1, WAITS).expect("nothing is wrong with it");
    for word in [
        "write",
        "append",
        "delete",
        "write marks",
        "write more marks",
        "say who may",
        "all writing",
    ] {
        let its = opened(right(word)).only_reads(FileDone::Opened);
        assert_eq!(its, refused, "{word}: it may change something")
    }
    for word in [
        "read",
        "execute",
        "read marks",
        "read more marks",
        "see who may",
        "all reading",
    ] {
        let its = opened(right(word)).only_reads(FileDone::Opened);
        assert_eq!(its, Ok(FileRights::of(right(word) | WAIT)), "{word}")
    }
    // A program that takes whatever it gets.
    let its = opened(right("all that it may")).only_reads(FileDone::Opened);
    let its = its.expect("something is left");
    assert!(
        its.has(FileRights::READ.with(FileRights::EXECUTE)),
        "{its:?}"
    );
    assert!(!its.has_one_of(FileRights::TO_CHANGE), "{its:?}");
    for done in [
        FileDone::Created,
        FileDone::Overwritten,
        FileDone::Superseded,
    ] {
        assert_eq!(
            opened(READ).only_reads(done),
            refused,
            "a new one: {done:?}"
        )
    }
    // In the folder in memory new ones come, and somebody can write to them.
    let here = |rights, done| opened(rights).may_here(done, NewNames::Come);
    let reads = Ok(FileRights::of(READ | WAIT));
    assert_eq!(here(READ, FileDone::Created), reads, "a new one");
    assert_eq!(here(READ, FileDone::Opened), reads);
    for done in [FileDone::Overwritten, FileDone::Superseded] {
        assert_eq!(here(READ, done), reads, "{done:?}")
    }
    for word in ["write", "append"] {
        for done in [FileDone::Created, FileDone::Opened] {
            let its = here(right(word), done);
            let both = FileRights::of(right(word) | WAIT);
            assert_eq!(its, Ok(both), "{word}: {done:?}")
        }
    }
    let goes = here(DELETE, FileDone::Opened);
    let may = Ok(FileRights::of(DELETE | WAIT));
    assert_eq!(goes, may, "a name can go there");
    // `FILE_DELETE_CHILD`, `WRITE_DAC` and `WRITE_OWNER`.
    for right in [0x40, 0x4_0000, 0x8_0000] {
        assert_eq!(here(right, FileDone::Opened), refused, "{right:#x}")
    }
    let goes = asks(READ | DELETE | WAIT, 0x80, 1, WAITS | 0x1000).expect("it may ask for that");
    assert_eq!(
        goes.only_reads(FileDone::Opened),
        refused,
        "it goes with its handle"
    );
    let may = goes.may_here(FileDone::Opened, NewNames::Come);
    assert_eq!(may, Ok(goes.rights), "and there it may");
    let read_only = Err(NtStatus::STATUS_CANNOT_DELETE);
    assert_eq!(goes.may_go(FileMarks::READ_ONLY), read_only);
    assert_eq!(goes.may_go(FileMarks::NONE), Ok(()));
    assert_eq!(
        opened(DELETE).may_go(FileMarks::READ_ONLY),
        Ok(()),
        "it's only opened"
    )
}
/// Each name of a path alone. The whole path is asked in our kernel.
#[test]
fn a_name_has_no_star_and_no_points() {
    let none = Err(NtStatus::STATUS_OBJECT_NAME_INVALID);
    let no_folder = Err(NtStatus::STATUS_OBJECT_PATH_NOT_FOUND);
    for (name, called) in [
        ("file*", "a star"),
        ("file?txt", "a question mark"),
        ("a|b", "a bar"),
        ("a<b", "a smaller sign"),
        (".", "a point"),
        ("..", "two points"),
        ("", "no letters"),
    ] {
        let units: Vec<u16> = name.encode_utf16().collect();
        assert_eq!(may_name(&units, Comes::AtTheEnd), none, "{called}");
        let as_a_folder = if name == "." { no_folder } else { none };
        assert_eq!(
            may_name(&units, Comes::OnTheWay),
            as_a_folder,
            "{called}, and it goes on"
        )
    }
    for name in ["file.txt", ".a", "a.", "...", "nul", " "] {
        let units: Vec<u16> = name.encode_utf16().collect();
        assert_eq!(may_name(&units, Comes::OnTheWay), Ok(()), "`{name}`")
    }
}
