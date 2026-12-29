//! Which function a program has touched that nobody has.
use carrick_nt_abi::{GuestVa, MissingFunctions, NtStatus, exception::ExceptionRecord};
use carrick_nt_user::touches;

const NOTHING: ExceptionRecord = ExceptionRecord {
    code: 0,
    flags: 0,
    before: 0,
    address: 0,
    count: 0,
    unused: 0,
    arguments: [0; 15],
};
const PAGES: u64 = 0x7000_0000;
const READS: u64 = 0;
const WRITES: u64 = 1;
const RUNS: u64 = 8;
fn failed(code: NtStatus, count: u32, how: u64, at: u64) -> Option<u64> {
    let mut record = ExceptionRecord {
        code: code.as_u32(),
        count,
        ..NOTHING
    };
    record.arguments[..2].copy_from_slice(&[how, at]);
    let missing = MissingFunctions {
        pages: GuestVa::new(PAGES),
        words: GuestVa::NULL,
        count: 3,
    };
    touches(&record, &missing)
}
#[test]
fn a_missing_function_is_known_by_its_page() {
    let no = NtStatus::STATUS_ACCESS_VIOLATION;
    for (nth, at) in [(0, PAGES), (1, PAGES + 0x1000), (2, PAGES + 0x2fff)] {
        assert_eq!(failed(no, 2, RUNS, at), Some(nth));
        for how in [READS, WRITES] {
            assert_eq!(
                failed(no, 2, how, at),
                Some(nth),
                "a read is no answer either"
            )
        }
    }
    assert_eq!(failed(no, 2, READS, PAGES - 1), None);
    assert_eq!(
        failed(no, 2, READS, PAGES + 0x3000),
        None,
        "there is nothing behind the last one"
    );
    // Another exception, and one that says no address.
    assert_eq!(
        failed(NtStatus::STATUS_IN_PAGE_ERROR, 2, READS, PAGES),
        None
    );
    assert_eq!(failed(no, 0, READS, PAGES), None);
    // A program that lacks nothing.
    let record = ExceptionRecord {
        code: no.as_u32(),
        count: 2,
        ..NOTHING
    };
    assert_eq!(touches(&record, &MissingFunctions::default()), None);
}
