//! What a program hears that wants more of a file than to read it.
use carrick_nt_abi::{Opens, Win32Error};
use carrick_nt_user::Opening;

const READ: u32 = 0x8000_0000;
const WRITE: u32 = 0x4000_0000;
const NO: Win32Error = Win32Error::ACCESS_DENIED;

#[test]
fn what_a_program_wants_of_a_file() {
    let none = Win32Error::FILE_NOT_FOUND;
    for (access, how, flags, there, missing) in [
        (READ, 3, 0, Ok(Win32Error::NONE), none),
        (0, 3, 0, Ok(Win32Error::NONE), none),
        (READ, 4, 0, Ok(Win32Error::ALREADY_EXISTS), NO),
        (READ, 1, 0, Err(Win32Error::FILE_EXISTS), NO),
        (READ, 2, 0, Err(NO), NO),
        (WRITE, 5, 0, Err(NO), none),
        (WRITE, 3, 0, Err(NO), none),
        (READ | WRITE, 4, 0, Err(NO), NO),
        (0x1_0000, 3, 0, Err(NO), none),
        (READ, 3, 0x0400_0000, Err(NO), none),
        // Not "all rights": writing is one of them.
        (0x1000_0000, 3, 0, Err(NO), none),
    ] {
        let its = Opening::of(access, how, flags).expect("a way to open");
        let words = format!("nobody can write: {access:#x} {how} {flags:#x}");
        assert_eq!(its.is_there(), there, "{words}");
        assert_eq!(its.is_missing(none), missing, "{words}");
        let path = Win32Error::PATH_NOT_FOUND;
        assert_eq!(
            its.is_missing(path),
            path,
            "a folder on the way isn't there"
        );
    }
    for (access, how, flags, why) in [
        (READ, 0, 0, Win32Error::INVALID_PARAMETER),
        (READ, 9, 0, Win32Error::INVALID_PARAMETER),
        (READ, 5, 0, Win32Error::INVALID_PARAMETER),
        (READ, 3, 0x0100_0000, Win32Error::INVALID_FUNCTION),
    ] {
        assert_eq!(Opening::of(access, how, flags), Err(why));
    }
    let opens = |access, flags| Opening::of(access, 3, flags).map(|its| its.opens);
    assert_eq!(opens(0x80, 0x80), Ok(Opens::TO_ASK));
    let all = Opens::TO_READ
        .with(Opens::FOLDERS_TOO)
        .with(Opens::WITHOUT_A_PLACE);
    assert_eq!(opens(READ, 0x4200_0080), Ok(all));
}
/// It's always there, also for whoever wants a new one (`null_device.json`). For Go's `os/exec` and the tests of its `os`.
#[test]
fn everybody_may_write_to_the_empty_device() {
    for (access, how, flags, its) in [
        (READ, 3, 0x0200_0080, Ok(Win32Error::NONE)),
        (READ | WRITE, 3, 0x80, Ok(Win32Error::NONE)),
        // `os.OpenFile` with `O_CREATE`, and `os.Create`, which looks at the last error then.
        (WRITE, 4, 0x80, Ok(Win32Error::NONE)),
        // For whoever wants an empty one, and `os.OpenFile` with `O_EXCL`.
        (READ | WRITE, 2, 0x80, Ok(Win32Error::NONE)),
        (WRITE, 1, 0x80, Ok(Win32Error::NONE)),
        (WRITE, 5, 0x80, Err(Win32Error::INVALID_FUNCTION)),
        (READ, 3, 0x4000_0000, Err(Win32Error::INVALID_FUNCTION)),
    ] {
        let wants = Opening::of(access, how, flags).expect("a way to open");
        assert_eq!(wants.is_the_device(), its, "{access:#x} {how} {flags:#x}");
        assert_eq!(wants.opens.has(Opens::TO_WRITE), access & WRITE != 0);
    }
}
/// Go's `O_APPEND` asks for `FILE_APPEND_DATA` and not for `GENERIC_WRITE`. Whoever wants to delete it or to change its attributes can't write.
#[test]
fn a_handle_writes_if_it_was_opened_for_that() {
    for (access, writes) in [
        (WRITE, true),
        (0x1000_0000, true),
        (0x2, true),
        (0x4, true),
        // What `os.OpenFile` wants with `O_APPEND` and `O_WRONLY`.
        (0x0012_0114, true),
        (READ, false),
        (0x10, false),
        (0x100, false),
        (0x1_0000, false),
        (0x4_0000, false),
        (0x8_0000, false),
    ] {
        let wants = Opening::of(access, 3, 0).expect("a way to open");
        assert_eq!(wants.opens.has(Opens::TO_WRITE), writes, "{access:#x}");
        assert_eq!(wants.is_the_device(), Ok(Win32Error::NONE), "{access:#x}");
    }
}
