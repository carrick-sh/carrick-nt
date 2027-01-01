//! What changes a file, its name or its times. Only its length can change yet, so each good call for the rest ends with error 5. What is wrong with a call comes before that, as on Windows.
//!
//! What may take which name is in `carrick_nt_user::changes`, where it can be tested. Here are the calls.
use crate::{
    files::{by_its_handle, done, facts_by_name, facts_of, in_its_folder, open, place_of, yes},
    taken, NtReadFile, NtWriteFile,
};
use carrick_nt_abi::{
    file::FOLDER, BasicInfo, FileFacts, FileMarks, FileRights, FileTime, GuestVa, IoStatusBlock,
    NtHandle, NtStatus, RenameFlags, RenameHead, Win32Error,
};
use carrick_nt_user::{
    changes::{
        copies_from, has_second_name, moves_by, Another, Below, ByThisName, Copies, Name, New, Old,
        Renames, What,
    },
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
    fn carrick_close(handle: NtHandle) -> NtStatus;
}

pub(crate) unsafe fn sets(
    file: NtHandle,
    class: u32,
    what: GuestVa,
    len: u32,
) -> Result<(), Win32Error> {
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
/// Makes a file end where the handle is, shorter or longer.
///
/// Who calls it: programs in C. Node and Go say the length themselves (`NtSetInformationFile` and `SetFileInformationByHandle`).
///
/// Citations:
/// - Microsoft Learn: SetEndOfFile function
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn SetEndOfFile(file: NtHandle) -> i32 {
    let len = place_of(file);
    yes(len.and_then(|len| {
        let what = GuestVa::new((&raw const len) as u64);
        sets(file, 20, what, size_of::<u64>() as u32)
    }))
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
        })),
        Err(Win32Error::FILE_NOT_FOUND) => Ok(New::Nothing),
        Err(Win32Error::PATH_NOT_FOUND) => Ok(New::InNoFolder),
        Err(why) => Err(why),
    }
}
/// `FILE_RENAME_INFORMATION` with a name.
///
/// Bare: a name in UTF-16.
#[repr(C)]
struct Called {
    flags: RenameFlags,
    unused: u32,
    root: NtHandle,
    len: u32,
    name: [u16; LONGEST_NAME],
}
#[expect(
    clippy::disallowed_macros,
    reason = "it stops the build, and never a program"
)]
const _: () = assert!(core::mem::offset_of!(Called, name) == RenameHead::NAME_AT);
/// No file has a longer one.
///
/// Bare: a count of units.
const LONGEST_NAME: usize = 256;
/// The file gets this name, in a folder that is opened for that and that nobody has to share.
unsafe fn gets_a_name(
    file: NtHandle,
    to: *const u16,
    flags: RenameFlags,
) -> Result<(), Win32Error> {
    in_its_folder(to, |root, name| {
        let mut called = Called {
            flags,
            unused: 0,
            root,
            len: size_of_val(name) as u32,
            name: [0; LONGEST_NAME],
        };
        let no_name = Win32Error::INVALID_NAME;
        let room = called.name.get_mut(..name.len()).ok_or(no_name)?;
        for (to, unit) in room.iter_mut().zip(name) {
            *to = *unit
        }
        let what = GuestVa::new((&raw const called) as u64);
        sets(file, 65, what, size_of::<Called>() as u32)
    })
}
/// Gives a file another name. Outside of the folder in memory it says what is wrong with the old name first, then with the new one, and then that nobody can. A folder keeps its name for now.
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
    let moved = (|| {
        let flags = moves_by(flags)?;
        let rights = FileRights::DELETE.with(FileRights::TO_ASK);
        // Who may delete it may give it another name. Outside of the folder in memory nobody may, and then the rest says what else is wrong.
        match open(from, by_its_handle(rights)) {
            Ok((file, _)) => {
                let moved = gets_a_name(file, to, flags);
                let closed = done(carrick_close(file));
                return moved.and(closed);
            }
            Err(Win32Error::ACCESS_DENIED) => {}
            Err(why) => return Err(why),
        }
        let its = facts_by_name(from)?;
        let old = Old {
            what: what(&its),
            name: Name::There,
            below: Below::AllIsClosed,
        };
        let asked = Renames {
            flags,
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
/// Copies a file: its bytes and its marks. It says what is wrong with the first name, and then with the second one.
///
/// Who calls it: libuv, for `fs.copyFile` (`fs__copyfile` in `deps/uv/src/win/fs.c` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: CopyFileW function
///
/// # Safety
/// Each name has to end with a zero.
#[no_mangle]
pub unsafe extern "system" fn CopyFileW(from: *const u16, to: *const u16, only_new: i32) -> i32 {
    let how = if only_new == 0 {
        Copies::Over
    } else {
        Copies::OnlyNew
    };
    yes(is_copied(from, to, how))
}
unsafe fn is_copied(from: *const u16, to: *const u16, how: Copies) -> Result<(), Win32Error> {
    let [alone, beside_a_writer] = copies_from();
    let (first, _) = match open(from, alone) {
        Err(Win32Error::SHARING_VIOLATION) => open(from, beside_a_writer),
        its => its,
    }?;
    let second = facts_of(first).and_then(|facts| {
        let (opening, asked) = how.onto(FileMarks::of(facts.attributes))?;
        let (second, _) = open(to, asked).map_err(|why| opening.is_refused(why))?;
        Ok((second, FileTime(facts.changed.cast_signed())))
    });
    let (second, written) = match second {
        Ok(second) => second,
        Err(why) => {
            done(carrick_close(first))?;
            return Err(why);
        }
    };
    let copied = all_goes(first, second).and_then(|()| was_written(second, written));
    done(carrick_close(first))?;
    done(carrick_close(second))?;
    copied
}
/// The file was last written to then.
unsafe fn was_written(file: NtHandle, then: FileTime) -> Result<(), Win32Error> {
    let info = BasicInfo {
        made: FileTime(0),
        read: FileTime(0),
        written: then,
        changed: FileTime(0),
        marks: 0,
        unused: 0,
    };
    let what = GuestVa::new((&raw const info) as u64);
    sets(file, 4, what, size_of::<BasicInfo>() as u32)
}
/// From where the one handle is to its end, to where the other one is.
unsafe fn all_goes(from: NtHandle, to: NtHandle) -> Result<(), Win32Error> {
    // It lies on the program's stack, and a page more would need a look at each page of that.
    let mut some = [0u8; 2_048];
    let (nobody, none, key) = (NtHandle::NULL, GuestVa::NULL, core::ptr::null());
    loop {
        let mut block = IoStatusBlock::default();
        let (at, len) = (some.as_mut_ptr(), some.len() as u32);
        let status = NtReadFile(from, nobody, none, none, &mut block, at, len, none, key);
        if status == NtStatus::STATUS_END_OF_FILE {
            return Ok(());
        }
        done(status)?;
        let came = block.information as u32;
        let status = NtWriteFile(to, nobody, none, none, &mut block, at, came, none, key);
        done(status)?;
        if block.information != u64::from(came) {
            // Only a full disk takes a part.
            return Err(Win32Error::DISK_FULL);
        }
    }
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
