//! What a program wants of a pipe with a name. The rights are in `named_pipes.json`.
use carrick_nt_abi::Win32Error;
use carrick_nt_user::{Coming, Making};

/// `PIPE_ACCESS_INBOUND`, `PIPE_ACCESS_OUTBOUND` and `PIPE_ACCESS_DUPLEX`.
const IN: u32 = 1;
const OUT: u32 = 2;
const BOTH: u32 = 3;
const OVERLAPPED: u32 = 0x4000_0000;
/// `WRITE_DAC`.
const CHANGES: u32 = 0x0004_0000;
/// `FILE_FLAG_FIRST_PIPE_INSTANCE`.
const FIRST: u32 = 0x0008_0000;
const READS: u32 = 0x8000_0000;
const WRITES: u32 = 0x4000_0000;

#[test]
fn a_handle_has_the_rights_that_windows_gives() {
    let server = |open| {
        let its = Making::of(open, 0, 1, 0).expect("nothing is wrong");
        assert!(its.goes_on && its.is_first, "both flags are there");
        its.rights.as_u32()
    };
    let as_libuv = OVERLAPPED | CHANGES | FIRST;
    assert_eq!(
        server(BOTH | as_libuv),
        0x1e_019f,
        "a server that does both"
    );
    assert_eq!(server(IN | as_libuv), 0x1e_0089, "a server that reads");
    // `node_pipes.json`, there without the right to change who may.
    assert_eq!(server(OUT | as_libuv), 0x1e_0116, "a server that writes");
    let comes = |access| {
        let its = Coming::of(access, 3, 0).expect("nothing is wrong");
        assert!(!its.goes_on, "nobody has said so");
        its.rights.as_u32()
    };
    for (access, rights, who) in [
        (READS | WRITES, 0x12_019f, "`net`"),
        (READS | 0x100 | CHANGES, 0x16_0189, "a child that reads"),
        (WRITES | 0x80 | CHANGES, 0x16_0196, "a child that writes"),
        (READS, 0x12_0089, "somebody who only reads"),
    ] {
        assert_eq!(comes(access), rights, "{who}")
    }
    // Nobody has asked Windows for these two. The page about generic rights has them.
    assert_eq!(comes(0x1000_0000), 0x1f_01ff, "all rights");
    assert_eq!(comes(1), 0x10_0081, "`FILE_READ_DATA` by itself");
}
#[test]
fn a_pipe_is_one_of_bytes_that_waits() {
    let made = |open, mode, most| Making::of(open, mode, most, 0).map(|its| its.most);
    let (bad, unwritten) = (Win32Error::INVALID_PARAMETER, Win32Error::INVALID_FUNCTION);
    for (open, mode, most, says, what) in [
        (OUT, 0, 1, Ok(1), "one"),
        (OUT, 8, 254, Ok(254), "nobody from another machine"),
        (OUT, 0, 255, Ok(0), "as many as there are"),
        (OUT, 0, 0, Err(bad), "none"),
        (OUT, 0, 256, Err(bad), "too many"),
        (0, 0, 1, Err(bad), "no direction"),
        (OUT | 4, 0, 1, Err(bad), "a bit without a meaning"),
        (OUT, 16, 1, Err(bad), "another one"),
        (OUT, 4, 1, Err(unwritten), "messages"),
        (OUT, 6, 1, Err(unwritten), "messages, and they are read so"),
        (OUT, 1, 1, Err(unwritten), "it never waits"),
        (OUT | 0x0100_0000, 0, 1, Err(unwritten), "who is watched"),
    ] {
        assert_eq!(made(open, mode, most), says, "{what}")
    }
    let waits = |said| Making::of(IN, 0, 1, said).map(|its| its.patience);
    assert_eq!(waits(0), Ok(50), "the page says so");
    assert_eq!(waits(3_000), Ok(3_000));
    assert_eq!(waits(u32::MAX), Ok(u32::MAX), "for ever");
}
#[test]
fn whoever_comes_takes_what_is_there() {
    let says = |how| Coming::of(READS, how, OVERLAPPED).map(|its| its.goes_on);
    assert_eq!(says(3), Ok(true));
    for how in [1, 2, 4, 5] {
        assert_eq!(says(how), Err(Win32Error::INVALID_FUNCTION), "{how}")
    }
    for how in [0, 6] {
        assert_eq!(says(how), Err(Win32Error::INVALID_PARAMETER), "{how}")
    }
}
