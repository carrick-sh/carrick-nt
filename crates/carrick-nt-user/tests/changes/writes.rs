//! `write_rules.exe`, asked on paper.
use crate::{
    But, Said,
    paper::{ALL, Buffer, EMPTIED, Handle, Paper, THERE, error, status},
    say,
};
use carrick_nt_abi::FileLen;
use carrick_nt_user::changes::{FilePlace, SaidPlace, Writes};

const RECORDED: &str = include_str!("../../../../tests/oracle/receipts/write_rules.json");
const FILE: &str = "file.txt";
/// `FILE_GENERIC_READ` and `FILE_GENERIC_WRITE`, and the second one without the right to write anywhere.
const READS: u32 = 0x12_0089;
const WRITES: u32 = 0x12_0116;
const APPENDS: u32 = 0x12_0114;
const LATER: u32 = 0x4000_0000;
/// The last error before each call. A good one leaves it.
const BEFORE: u32 = 777;

fn has(paper: &Paper, what: &[u8]) {
    let its = paper.sure(FILE, WRITES, ALL, EMPTIED, 0);
    assert_eq!(its.writes_these(Buffer::whole(what), None), Ok(what.len()))
}
fn opens(paper: &Paper, rights: u32) -> Handle {
    paper.sure(FILE, rights, ALL, THERE, 0)
}
/// A call's answer as the program prints it, for an error or 0.
fn after(error: u32) -> String {
    match error {
        0 => format!("1 error {BEFORE}"),
        error => format!("0 error {error}"),
    }
}
fn place(at: u64) -> Option<SaidPlace> {
    Some(SaidPlace(at.cast_signed()))
}
fn at(its: &Handle) -> u64 {
    its.place().0
}
fn moves(out: &mut Said, its: &Handle, question: &str, to: u64) {
    its.goes_to(FilePlace(to));
    say!(out, "{question}: {}, it's at {to}", after(0))
}
fn writes(out: &mut Said, its: &Handle, question: &str, what: &[u8], says: Option<SaidPlace>) {
    writes_from(out, its, question, Buffer::whole(what), says)
}
fn writes_from(
    out: &mut Said,
    its: &Handle,
    question: &str,
    what: Buffer<'_>,
    says: Option<SaidPlace>,
) {
    let did = its.writes_these(what, says);
    let (error, count) = (did.err().map_or(0, error), did.unwrap_or(0));
    // `WriteFile` puts "not yet" into the program's record first, and a call that is refused leaves it there.
    let record = match (says, did) {
        (None, _) => String::new(),
        (Some(_), Ok(count)) => format!(", status 0x0 {count}"),
        (Some(_), Err(_)) => ", status 0x103 0".to_owned(),
    };
    say!(
        out,
        "{question}: {} count {count}{record}, it's at {}",
        after(error),
        at(its)
    )
}
/// Behind the end that is no bytes, and error 38 if the call says a place.
fn reads(out: &mut Said, its: &Handle, question: &str, len: usize, says: Option<u64>) {
    let did = its.reads_from(says.map(FilePlace), len);
    let error = match &did {
        Ok(bytes) if bytes.is_empty() && says.is_some() => 38,
        Ok(_) => 0,
        Err(error) => *error,
    };
    let bytes = did.unwrap_or_default();
    say!(
        out,
        "{question}: {} count {} `{:-<16}`, it's at {}",
        after(error),
        bytes.len(),
        letters(&bytes),
        at(its)
    )
}
fn size(out: &mut Said, its: &Handle, question: &str) {
    say!(out, "{question}: {}, {}", after(0), its.len())
}
fn cuts(out: &mut Said, its: &Handle, question: &str, len: i64) {
    let error = its.has_length(len.cast_unsigned());
    say!(out, "{question}: {}, it's at {}", after(error), at(its))
}
fn cuts_like_libuv(out: &mut Said, its: &Handle, question: &str, len: i64) {
    let status = status(its.is_cut(FileLen(len.cast_unsigned())));
    say!(
        out,
        "{question}: {:#x}, it's at {}",
        status.as_u32(),
        at(its)
    )
}
fn ends_here(out: &mut Said, its: &Handle, question: &str) {
    let error = its.has_length(at(its));
    say!(out, "{question}: {}, it's at {}", after(error), at(its))
}
/// A point stands for a zero.
fn letters(bytes: &[u8]) -> String {
    let its = bytes.iter().map(|byte| match byte {
        0 => '.',
        byte => char::from(*byte),
    });
    its.collect()
}
fn all_of_it(paper: &Paper) -> Vec<u8> {
    let its = opens(paper, READS);
    its.reads_from(None, usize::MAX).expect("it may read")
}
fn shows(out: &mut Said, paper: &Paper, question: &str) {
    let its = all_of_it(paper);
    say!(out, "{question}: {} bytes `{}`", its.len(), letters(&its))
}
fn shows_rows(out: &mut Said, paper: &Paper, question: &str) {
    say!(out, "{question}:");
    for row in all_of_it(paper).chunk_by(|one, next| one == next) {
        say!(out, "    {} times `{}`", row.len(), letters(&row[..1]))
    }
}

fn appending(out: &mut Said) {
    let paper = Paper::default();
    has(&paper, b"hello");
    let its = opens(&paper, APPENDS);
    say!(
        out,
        "a handle that may only append: it's at {}",
        its.place().0
    );
    writes(out, &its, "  a write", b"abc", None);
    moves(out, &its, "  a move to 2", 2);
    writes(out, &its, "  a write then", b"de", None);
    writes(out, &its, "  a write with the place 1", b"fg", place(1));
    writes(
        out,
        &its,
        "  a write with the place 40, far behind the end",
        b"hi",
        place(40),
    );
    shows(out, &paper, "    the file");
    let other = opens(&paper, WRITES);
    other.goes_to(FilePlace(20));
    writes(out, &other, "  somebody else writes at 20", b"XY", None);
    writes(out, &its, "  a write", b"jk", None);
    shows(out, &paper, "    the file");
    cuts(out, &other, "  somebody else cuts it to 3", 3);
    writes(out, &its, "  a write", b"lm", None);
    shows(out, &paper, "    the file");
    moves(out, &its, "  a move to 50", 50);
    writes(out, &its, "  a write of 0 bytes then", b"", None);
    reads(out, &its, "  a read", 4, None);
    size(out, &its, "  its length");

    has(&paper, b"hello");
    let its = opens(&paper, READS | APPENDS);
    say!(
        out,
        "a handle that may read and append: it's at {}",
        at(&its)
    );
    reads(out, &its, "  a read of 2", 2, None);
    writes(out, &its, "  a write", b"abc", None);
    reads(out, &its, "  a read of 2", 2, None);
    moves(out, &its, "  a move to 1", 1);
    reads(out, &its, "  a read of 2 then", 2, None);
    writes(out, &its, "  a write with the place 0", b"de", place(0));
    reads(out, &its, "  a read of 2", 2, None);
    shows(out, &paper, "    the file");

    has(&paper, b"hello");
    let its = opens(&paper, WRITES);
    say!(
        out,
        "a handle that may append and write, as Go's with `O_TRUNC`"
    );
    writes(out, &its, "  a write", b"ab", None);
    let other = opens(&paper, APPENDS);
    writes(out, &other, "  somebody else appends", b"cd", None);
    writes(out, &its, "  a write", b"ef", None);
    shows(out, &paper, "    the file")
}

fn behind(out: &mut Said) {
    let paper = Paper::default();
    has(&paper, b"hello");
    let its = opens(&paper, READS | WRITES);
    moves(out, &its, "a move to 10, 5 behind the end", 10);
    size(out, &its, "  its length then");
    writes(out, &its, "  a write of 0 bytes", b"", None);
    size(out, &its, "  its length then");
    writes(
        out,
        &its,
        "  a write of 0 bytes with the place 20",
        b"",
        place(20),
    );
    size(out, &its, "  its length then");
    writes(out, &its, "  a write of 0 bytes from nowhere", b"", None);
    writes(out, &its, "  a write of 1", b"x", None);
    shows(out, &paper, "    the file");
    writes(out, &its, "  a write with the place 20", b"y", place(20));
    shows(out, &paper, "    the file");
    moves(out, &its, "  a move by 3 from its end", its.len() + 3);

    has(&paper, &[b'a'; 20]);
    let its = opens(&paper, READS | WRITES);
    cuts(out, &its, "20 letters are cut to 5", 5);
    cuts(out, &its, "  and are 15 again", 15);
    shows(out, &paper, "    the file");
    cuts(out, &its, "  it's cut to 3", 3);
    writes(out, &its, "  a write with the place 10", b"b", place(10));
    shows(out, &paper, "    the file");
    has(&paper, &[b'a'; 20_000]);
    shows_rows(out, &paper, "20000 letters");
    let its = opens(&paper, READS | WRITES);
    cuts(out, &its, "  they are cut to 5000", 5_000);
    cuts(out, &its, "  and are 15000 again", 15_000);
    shows_rows(out, &paper, "    the file");
    cuts(out, &its, "  it's cut to 4096", 4_096);
    writes(
        out,
        &its,
        "  a write with the place 9000",
        b"b",
        place(9_000),
    );
    shows_rows(out, &paper, "    the file")
}

fn places(out: &mut Said) {
    let paper = Paper::default();
    has(&paper, b"abcdefghij");
    let its = opens(&paper, READS | WRITES);
    its.goes_to(FilePlace(3));
    writes(out, &its, "a write at 3", b"AB", None);
    reads(out, &its, "  a read of 2 with the place 0", 2, Some(0));
    writes(out, &its, "  a write with the place 7", b"CD", place(7));
    writes(out, &its, "  a write without one", b"E", None);
    shows(out, &paper, "    the file");
    its.goes_to(FilePlace(3));
    writes(
        out,
        &its,
        "  a write with a place of -5 after a move to 3",
        b"F",
        Some(SaidPlace(-5)),
    );
    shows(out, &paper, "    the file");

    has(&paper, b"abcdefghij");
    let one = opens(&paper, READS | WRITES);
    let two = opens(&paper, READS | WRITES);
    writes(
        out,
        &one,
        "two handles of one file, the first writes 4",
        b"ABCD",
        None,
    );
    writes(out, &two, "  the second writes 2", b"xy", None);
    writes(out, &one, "  the first writes 1", b"E", None);
    let copied = one.copy();
    say!(out, "  a copy of the first is at {}", at(&copied));
    writes(out, &copied, "  the copy writes 1", b"F", None);
    let both = |out: &mut Said| {
        say!(
            out,
            "  the first is at {}, the second at {}",
            at(&one),
            at(&two)
        )
    };
    both(out);
    one.goes_to(FilePlace(9));
    writes(
        out,
        &copied,
        "  the first moves to 9, and the copy writes 2",
        b"GH",
        None,
    );
    both(out);
    shows(out, &paper, "    the file");
    drop(one);
    writes(
        out,
        &copied,
        "  the first is closed, and the copy writes 1",
        b"I",
        None,
    );
    shows(out, &paper, "    the file");

    has(&paper, b"abcdefghij");
    let its = paper.sure(FILE, READS | WRITES, ALL, THERE, LATER);
    writes(
        out,
        &its,
        "a handle that doesn't wait, a write without a place",
        b"X",
        None,
    );
    its.goes_to(FilePlace(3));
    for (question, from) in [
        ("  a write with the place 5", 5),
        ("  a write with the place 14, behind the end", 14),
    ] {
        let did = its.writes_these(Buffer::whole(b"YZ"), place(from));
        // `GetOverlappedResult` sets the last error to 0.
        say!(
            out,
            "{question}: at once or later {}, in the end 1 error 0 count {}, it's at {}",
            did.is_ok(),
            did.unwrap_or(0),
            at(&its)
        )
    }
    shows(out, &paper, "    the file")
}

fn cutting(out: &mut Said) {
    let paper = Paper::default();
    has(&paper, b"abcdefghij");
    let its = opens(&paper, READS | WRITES);
    let other = opens(&paper, READS | WRITES);
    reads(out, &other, "another handle reads 8", 8, None);
    cuts(out, &its, "the file is cut to 4", 4);
    size(out, &other, "  its length by the other handle");
    say!(out, "  the other handle is at {}", at(&other));
    reads(out, &other, "  it reads 2", 2, None);
    reads(out, &other, "  it reads 2 with the place 8", 2, Some(8));
    reads(out, &other, "  it reads 2 with the place 4", 2, Some(4));
    other.goes_to(FilePlace(8));
    writes(out, &other, "  it writes at 8", b"Z", None);
    shows(out, &paper, "    the file");
    its.goes_to(FilePlace(6));
    cuts(out, &its, "a handle at 6 cuts it to 2", 2);
    cuts(out, &its, "  the same length once more", 2);
    writes(out, &its, "  and writes", b"Y", None);
    shows(out, &paper, "    the file");
    cuts(out, &its, "  a length of -1", -1);
    cuts_like_libuv(out, &its, "  the same as libuv says it", -1);
    cuts_like_libuv(out, &its, "  a length of 3", 3);
    cuts_like_libuv(out, &its, "  a length of 6", 6);
    shows(out, &paper, "    the file");
    cuts(out, &its, "  a length of 0", 0);
    shows(out, &paper, "    the file");

    has(&paper, b"abcdefghij");
    let its = opens(&paper, READS | WRITES);
    its.goes_to(FilePlace(4));
    ends_here(out, &its, "`SetEndOfFile` at 4");
    shows(out, &paper, "    the file");
    its.goes_to(FilePlace(8));
    ends_here(out, &its, "  at 8, behind the end");
    shows(out, &paper, "    the file");
    ends_here(out, &its, "  once more");
    its.goes_to(FilePlace(0));
    ends_here(out, &its, "  at 0");
    shows(out, &paper, "    the file")
}

fn rights(out: &mut Said) {
    for (question, rights) in [
        ("the right to write", WRITES),
        ("only the right to append", APPENDS),
        ("only the right to read", READS),
        ("only the right to write its attributes", 0x100),
        ("only the right to read its attributes", 0x80),
        ("`GENERIC_WRITE`, as Go says it", 0x4000_0000),
        ("`GENERIC_READ`, as Go says it", 0x8000_0000),
    ] {
        let paper = Paper::default();
        has(&paper, b"abcdefghij");
        let its = opens(&paper, rights);
        say!(out, "{question}");
        moves(out, &its, "  a move to 2", 2);
        writes(out, &its, "  a write", b"X", None);
        writes(out, &its, "  a write with the place 5", b"Y", place(5));
        writes(out, &its, "  a write of 0 bytes", b"", None);
        say!(out, "  a flush: {}", after(its.flushes()));
        size(out, &its, "  its length");
        cuts(out, &its, "  a length of 9", 9);
        cuts_like_libuv(out, &its, "  a length of 8, as libuv says it", 8);
        cuts(out, &its, "  a length of 12", 12);
        moves(out, &its, "  a move to 7", 7);
        ends_here(out, &its, "  `SetEndOfFile` then");
        shows(out, &paper, "    the file")
    }
}

/// How many bytes get into the file before somebody notices that the others aren't there is no rule, and Windows promises nothing about it. So the paper is told: as few as the recording shows. All else
/// has to follow from that.
fn buffers(out: &mut Said) {
    let paper = Paper::default();
    has(&paper, b"hello");
    let its = opens(&paper, READS | WRITES);
    its.goes_to(FilePlace(2));
    let nothing = Buffer {
        asked: 4,
        bytes: b"",
    };
    writes_from(
        out,
        &its,
        "a write of 4 from a page that isn't there",
        nothing,
        None,
    );
    writes_from(out, &its, "  with the place 1", nothing, place(1));
    writes(out, &its, "  of 0 bytes", b"", None);
    writes(
        out,
        &its,
        "  of 4 that are there, up to the last one",
        b"bbbb",
        None,
    );
    shows(out, &paper, "    the file");
    for (good, came) in [(10, 0), (4_096, 3), (5_000, 3), (262_144, 3)] {
        say!(out, "{good} bytes are there, and 16 more aren't");
        let half = |came: usize| Buffer {
            asked: good + 16,
            bytes: &[b'b'; 4_096][..came],
        };
        has(&paper, b"hello");
        let its = opens(&paper, READS | WRITES);
        its.goes_to(FilePlace(2));
        let question = "  a write at 2 into a file of 5";
        writes_from(out, &its, question, half(came), None);
        size(out, &its, "    its length");
        shows_rows(out, &paper, "    the file");
        has(&paper, b"hello");
        let its = opens(&paper, APPENDS);
        // Whatever comes in here lies behind the old end. So nobody can see how much it was.
        let question = "  a write by a handle that may only append";
        writes_from(out, &its, question, half(good.min(4_096)), None);
        size(out, &its, "    its length");
        shows_rows(out, &paper, "    the file");
        writes(out, &its, "    and a good one", b"z", None);
        size(out, &its, "    its length")
    }
    has(&paper, &[b'a'; 10_000]);
    let its = opens(&paper, READS | WRITES);
    let half = Buffer {
        asked: 5_016,
        bytes: &[b'b'; 4_928],
    };
    writes_from(out, &its, "the same into a file of 10000", half, None);
    shows_rows(out, &paper, "    the file")
}

const EACH: usize = 2_000;
fn line(letter: char, nth: usize) -> Vec<u8> {
    format!("{letter}{nth:05}\r\n").into_bytes()
}
fn counts_lines(out: &mut Said, paper: &Paper) {
    let all = all_of_it(paper);
    let (mut whole, mut others, mut turns, mut last) = ([0; 2], 0, 0, 0);
    let mut in_order = [0; 2];
    for its in all.chunks(8) {
        let who = usize::from(its[0] == b'b');
        let text = str::from_utf8(its).unwrap_or("");
        let nth = text.get(1..6).and_then(|nth| nth.parse::<usize>().ok());
        let Some(nth) = nth.filter(|nth| line(['a', 'b'][who], *nth) == its) else {
            others += 1;
            continue;
        };
        whole[who] += 1;
        in_order[who] += usize::from(in_order[who] == nth);
        turns += usize::from(last != its[0]);
        last = its[0]
    }
    say!(out, "  the file: {}, {}", after(0), all.len());
    say!(
        out,
        "    whole lines {} and {}, each thread's in their order {} and {}, anything else {others}",
        whole[0],
        whole[1],
        in_order[0],
        in_order[1]
    );
    say!(out, "    they came by turns more than once: {}", turns > 2)
}
/// Each time both have asked where their line goes before one of them writes, and now this one is first and now the other. So nobody may have remembered a place.
fn both_append(out: &mut Said, paper: &Paper, question: &str, handles: [&Handle; 2]) {
    let mut failed = [0; 2];
    for nth in 0..EACH {
        let goes: [Writes; 2] = handles.map(|its| its.may_write(8, None).expect("it may write"));
        let turns = if nth % 2 == 0 { [0, 1] } else { [1, 0] };
        for who in turns {
            let line = line(['a', 'b'][who], nth);
            let did = handles[who].does(goes[who], Buffer::whole(&line));
            failed[who] += usize::from(did != Ok(line.len()))
        }
    }
    say!(
        out,
        "{question}: writes that failed {} and {}",
        failed[0],
        failed[1]
    );
    counts_lines(out, paper)
}
fn together(out: &mut Said) {
    let paper = Paper::default();
    has(&paper, b"");
    let its = opens(&paper, APPENDS);
    for letter in ['a', 'b'] {
        for nth in 0..EACH {
            let line = line(letter, nth);
            assert_eq!(its.writes_these(Buffer::whole(&line), None), Ok(8))
        }
    }
    say!(
        out,
        "one thread writes the lines of both, one after the other"
    );
    counts_lines(out, &paper);
    has(&paper, b"");
    let two = opens(&paper, APPENDS);
    both_append(
        out,
        &paper,
        "two threads append, each with a handle",
        [&its, &two],
    );
    has(&paper, b"");
    both_append(
        out,
        &paper,
        "two threads append with one handle",
        [&its, &its],
    );
    has(&paper, b"");
    let its = opens(&paper, WRITES);
    both_append(
        out,
        &paper,
        "two threads write with one handle, at its place",
        [&its, &its],
    )
}

/// `SetFilePointerEx` has this rule, and that isn't one about writes.
static OF_A_MOVE: [&str; 1] = ["  a move by -30 from there: 0 error 131, it's at -99"];
#[test]
fn bytes_go_where_they_go_on_windows() {
    let mut out = Said::default();
    for part in [
        appending, behind, places, cutting, rights, buffers, together,
    ] {
        part(&mut out)
    }
    say!(out, "the folder goes: true");
    out.is_what_windows_says(
        RECORDED,
        &But {
            unchecked: &OF_A_MOVE,
            ..But::default()
        },
    )
}
