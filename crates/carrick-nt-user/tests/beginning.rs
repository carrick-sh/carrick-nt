//! What a program is told, as it finds it. The host and our `kernel32` write it with the same code.
use carrick_nt_abi::{
    GuestVa, NtHandle, OurParameters, RtlUserProcessParameters, StartsLike, UnicodeString,
};
use carrick_nt_user::{Block, Line, Told};
use carrick_wire::Cursor;

const AT: GuestVa = GuestVa(0x7ffc_0000_0000);
fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}
fn written(told: &Told<'_>) -> Vec<u8> {
    let mut all = vec![0xff; told.room().expect("a length")];
    told.write(AT, &mut all).expect("there is room");
    all
}
/// So many units from there on.
fn there(all: &[u8], at: GuestVa, len: usize) -> Vec<u16> {
    let from = usize::try_from(at.as_u64() - AT.as_u64()).expect("behind the beginning");
    let mut from = Cursor::new(&all[from..]);
    (0..len).map(|_| from.take().expect("a unit")).collect()
}
fn text(all: &[u8], its: UnicodeString) -> Vec<u16> {
    assert_eq!(its.maximum_length, its.length + 2, "its zero doesn't count");
    let len = usize::from(its.length) / 2;
    let mut units = there(all, its.buffer, len + 1);
    assert_eq!(units.pop(), Some(0), "no zero behind it");
    units
}

#[test]
fn each_text_is_where_the_block_says() {
    let ours = OurParameters {
        standard_input: NtHandle::from_raw(20),
        heap: GuestVa::new(0x7000_0000),
        ..OurParameters::default()
    };
    let environment = units("A=1\0B=2\0\0");
    for path in ["x", "xy", "xyz", r"C:\foo.exe", "C:\\a\\b\\\u{1f600}.exe"] {
        for line in ["", "a", "ab", "abc", "abcd", "abcde"] {
            let (path, line, folder) = (units(path), units(line), units(line));
            let all = written(&Told {
                path: &path,
                command_line: Line::said(&line),
                folder: &folder,
                environment: &environment,
                block: Block::NONE,
                ours,
            });
            let head: RtlUserProcessParameters = Cursor::new(&all).take().expect("the block");
            assert_eq!(text(&all, head.image_path_name), path);
            assert_eq!(text(&all, head.command_line), line);
            assert_eq!(text(&all, head.ours.folder), folder);
            let at = head.ours.environment;
            assert_eq!(there(&all, at, environment.len()), environment);
            for at in [head.image_path_name.buffer, head.command_line.buffer, at] {
                assert_eq!(at.as_u64() % 8, 0);
            }
            assert_eq!(head.ours.standard_input, ours.standard_input);
            assert_eq!(head.ours.heap, ours.heap);
        }
    }
}
/// A `UNICODE_STRING` counts bytes in 16 bits, and its zero counts too.
#[test]
fn a_text_may_be_so_long_and_no_longer() {
    let long = vec![b'x'.into(); 32_767];
    let told = |path| Told {
        path,
        command_line: Line::said(&[]),
        folder: &[],
        environment: &[0, 0],
        block: Block::NONE,
        ours: OurParameters::default(),
    };
    let writes = |its: Told<'_>, room| its.write(AT, &mut vec![0; room]).is_some();
    let its = told(&long[1..]);
    let len = its.room().expect("a length");
    assert!(writes(its, len));
    assert!(!writes(its, len - 1), "it has no room");
    assert!(
        !writes(told(&long), len + 8),
        "nobody can say how long it is"
    );
}
/// Of any length that Windows can say, whatever is before it, and never the one that its maker was given.
#[test]
fn a_block_is_for_one_program() {
    let its_own = StartsLike {
        flags: 0x101,
        show: 10,
        block_len: 40,
        block: GuestVa::new(0x1234),
        ..StartsLike::default()
    };
    let bytes: Vec<u8> = (0..65_536_u32).map(|at| (at % 251) as u8).collect();
    let environment = units("A=1\0\0");
    for len in [0, 1, 2, 7, 8, 9, 40, 4096, 65_535] {
        for path in ["x", "xy", "xyz", "wxyz"] {
            let all = written(&Told {
                path: &units(path),
                command_line: Line::said(&[]),
                folder: &[],
                environment: &environment,
                block: Block::of(&bytes[..len]).expect("Windows can say that"),
                ours: OurParameters {
                    start: its_own,
                    ..OurParameters::default()
                },
            });
            let head: RtlUserProcessParameters = Cursor::new(&all).take().expect("the block");
            let start = head.ours.start;
            assert_eq!(usize::from(start.block_len), len, "its maker's own block");
            assert_eq!((start.flags, start.show), (0x101, 10));
            if len == 0 {
                assert!(start.block.is_null(), "nothing lies somewhere");
                continue;
            }
            let from = usize::try_from(start.block.as_u64() - AT.as_u64()).expect("behind it");
            assert_eq!(from % 8, 0);
            assert_eq!(all[from..from + len], bytes[..len]);
            assert_eq!(all.len(), (from + len).next_multiple_of(8));
            let environment = there(&all, head.ours.environment, 5);
            assert_eq!(environment, units("A=1\0\0"));
        }
    }
    assert!(Block::of(&bytes).is_none(), "nobody can say how long it is");
}
#[test]
fn nobody_prints_what_a_program_is_told() {
    let secret = units("secret");
    let told = Told {
        path: &secret,
        command_line: Line::said(&secret),
        folder: &secret,
        environment: &secret,
        block: Block::of(b"secret").expect("a short one"),
        ours: OurParameters::default(),
    };
    let says = format!("{told:?}");
    assert!(!says.contains("115") && says.contains('6'), "{says}");
}
