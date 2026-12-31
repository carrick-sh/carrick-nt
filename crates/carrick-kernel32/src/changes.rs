//! What changes a file, its name or its times. No file can change yet, so each good call ends with error 5. What is wrong with a call comes before that, as on Windows.
//!
//! What may take which name is in `carrick_nt_user::changes`, where it can be tested. Here are the calls.
use crate::{
    files::{done, facts_by_name, yes},
    taken,
};
use carrick_nt_abi::{
    file::FOLDER, BasicInfo, FileFacts, FileMarks, FileTime, GuestVa, IoStatusBlock, NtHandle,
    NtStatus, RenameFlags, Win32Error,
};
use carrick_nt_user::{
    changes::{has_second_name, Another, Below, ByThisName, Mapped, Name, New, Old, Renames, What},
    Openers,
};

#[link(name = "ntdll", kind = "raw-dylib")]
extern "system" {
    fn NtSetInformationFile(
        file: NtHandle,
        block: *mut IoStatusBlock,
        what: GuestVa,
        len: u32,
        class: u32,
    ) -> NtStatus;
}

unsafe fn sets(file: NtHandle, class: u32, what: GuestVa, len: u32) -> Result<(), Win32Error> {
    let mut block = IoStatusBlock::default();
    done(NtSetInformationFile(file, &mut block, what, len, class))
}
/// Who calls it: Go, to delete a file by its handle (`deleteatFallback` in `internal/syscall/windows/at_windows.go`, Go 1.27.5).
///
/// Citations:
/// - Microsoft Learn: SetFileInformationByHandle function
/// - Microsoft Learn: FILE_INFO_BY_HANDLE_CLASS enumeration
///
/// # Safety
/// The kernel looks at the record itself.
#[no_mangle]
pub unsafe extern "system" fn SetFileInformationByHandle(
    file: NtHandle,
    class: u32,
    what: GuestVa,
    len: u32,
) -> i32 {
    let class = match class {
        // `FileBasicInfo`.
        0 => 4,
        // `FileRenameInfo`.
        3 => 10,
        // `FileDispositionInfo`.
        4 => 13,
        // `FileEndOfFileInfo`.
        6 => 20,
        // `FileDispositionInfoEx`.
        21 => 64,
        // `FileRenameInfoEx`.
        22 => 65,
        // `FileAllocationInfo` and `FileIoPriorityHintInfo`. Nobody has written them.
        5 | 12 => return yes(Err(Win32Error::INVALID_FUNCTION)),
        // They only ask, or there is none.
        _ => return yes(Err(Win32Error::INVALID_PARAMETER)),
    };
    yes(sets(file, class, what, len))
}
/// Sets those times for which it gets one, and leaves the others.
///
/// Who calls it: libuv, for `fs.utimes` (`fs__utime_handle` in `deps/uv/src/win/fs.c` in Node v26.15.1), and Go's `os.Chtimes`.
///
/// Citations:
/// - Microsoft Learn: SetFileTime function
///
/// # Safety
/// Each time has to be there, or its place is null.
#[no_mangle]
pub unsafe extern "system" fn SetFileTime(
    file: NtHandle,
    made: *const FileTime,
    read: *const FileTime,
    written: *const FileTime,
) -> i32 {
    // 0 leaves a time as it is, and no marks leave them too.
    let time = |at: *const FileTime| if at.is_null() { FileTime(0) } else { taken(at) };
    let info = BasicInfo {
        made: time(made),
        read: time(read),
        written: time(written),
        changed: FileTime(0),
        marks: 0,
        unused: 0,
    };
    let what = GuestVa::new((&raw const info) as u64);
    yes(sets(file, 4, what, size_of::<BasicInfo>() as u32))
}

fn what(facts: &FileFacts) -> What {
    if facts.attributes & FOLDER == 0 {
        What::File
    } else {
        // Whether it's full only counts for a rename "at once", and none of the calls here says that.
        What::EmptyFolder
    }
}
/// What is there under a new name for this file.
unsafe fn new(name: *const u16, old: &FileFacts) -> Result<New, Win32Error> {
    if name.is_null() {
        return Err(Win32Error::INVALID_PARAMETER);
    }
    match facts_by_name(name) {
        Ok(its) if its.number == old.number => Ok(New::Itself),
        Ok(its) => Ok(New::Another(Another {
            what: what(&its),
            marks: FileMarks::of(its.attributes),
            // Nobody asks who has it open, as long as the call ends with a no all the same.
            by_this_name: ByThisName::Nobody,
            openers: Openers::default(),
            mapped: Mapped::No,
        })),
        Err(Win32Error::FILE_NOT_FOUND) => Ok(New::Nothing),
        Err(Win32Error::PATH_NOT_FOUND) => Ok(New::InNoFolder),
        Err(why) => Err(why),
    }
}
/// Gives a file or a folder another name. It says what is wrong with the old name first, then with the new one, and then that nobody can. `MOVEFILE_DELAY_UNTIL_REBOOT` isn't here, because no
/// machine starts again.
///
/// Who calls it: libuv, for `fs.rename` (`fs__rename` in `deps/uv/src/win/fs.c` in Node v26.15.1), and Go's `os.Rename`.
///
/// Citations:
/// - Microsoft Learn: MoveFileExW function
///
/// # Safety
/// Each name has to end with a zero.
#[no_mangle]
pub unsafe extern "system" fn MoveFileExW(from: *const u16, to: *const u16, flags: u32) -> i32 {
    const REPLACES: u32 = 1;
    /// It may be copied to another volume, and there is only one. And it comes back once that is on the disk.
    const KNOWN: u32 = REPLACES | 2 | 8;
    let moved = (|| {
        if flags & !KNOWN != 0 {
            return Err(Win32Error::INVALID_PARAMETER);
        }
        let its = facts_by_name(from)?;
        let old = Old {
            what: what(&its),
            name: Name::There,
            below: Below::AllIsClosed,
        };
        let asked = Renames {
            flags: if flags & REPLACES == 0 {
                RenameFlags::NOTHING
            } else {
                RenameFlags::REPLACES
            },
            root: None,
            units: 0,
        };
        match asked.finds(old, new(to, &its)?) {
            Ok(_) => Err(Win32Error::ACCESS_DENIED),
            Err(why) => done(why),
        }
    })();
    yes(moved)
}
/// Gives a file one more name.
///
/// Who calls it: libuv, for `fs.link` (`fs__link` in `deps/uv/src/win/fs.c` in Node v26.15.1), and Go's `os.Link`.
///
/// Citations:
/// - Microsoft Learn: CreateHardLinkW function
///
/// # Safety
/// Each name has to end with a zero.
#[no_mangle]
pub unsafe extern "system" fn CreateHardLinkW(
    name: *const u16,
    of: *const u16,
    _security: GuestVa,
) -> i32 {
    let linked =
        facts_by_name(of).and_then(|its| match has_second_name(what(&its), new(name, &its)?) {
            Ok(()) => Err(Win32Error::ACCESS_DENIED),
            Err(why) => done(why),
        });
    yes(linked)
}
