//! Clean-room NT ABI wire types, status codes, and Carrick system call service IDs.
//!
//! Citations:
//! - docs/design/ntdll-bootstrap.md Section 2.3 & 6.4 (Milestone M2, Work Package NT-008)
//! - Microsoft Learn: NTSTATUS values, WDK headers
//! - Microsoft PE and COFF Specification (Rev 11.0)
//! - AGENTS.md clean-room rules: 100% clean-room, no Wine/ReactOS, no leaked Microsoft code.

#![no_std]

pub mod error;
pub mod exception;
pub mod exports;
pub mod file;
pub mod handle;
pub mod handlers;
pub mod image;
pub mod machine;
pub mod memory;
pub mod pointer;
pub mod port;
pub mod service;
pub mod slots;
pub mod sockets;
pub mod status;
pub mod wire;

// Re-export primary types for ease of use
pub use error::Win32Error;
pub use file::{FileFacts, FolderEntry, Opens};
pub use handle::NtHandle;
pub use handlers::{End, List, Turn};
pub use image::{Bytes, Image, NoText, Part, Rva};
pub use machine::{HandleKind, SystemInfo, VersionInformation};
pub use memory::{MemoryInformation, PageKind, Protection};
pub use pointer::{ByteCount, GuestPtr, GuestVa, UserLength};
pub use port::OverlappedEntry;
pub use service::NtServiceId;
pub use slots::ThreadSlots;
pub use sockets::{SocketsBegin, SocketsVersion};
pub use status::NtStatus;
pub use wire::{
    eq_ignore_ascii_case_utf16, find_environment_variable, IoStatusBlock, LoadedImage,
    ObjectAttributes, OurParameters, Peb, RtlUserProcessParameters, Teb, ThreadData, UnicodeString,
};

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem::{align_of, offset_of, size_of};

    #[test]
    fn test_ntstatus_semantics() {
        assert!(NtStatus::STATUS_SUCCESS.is_success());
        assert!(!NtStatus::STATUS_SUCCESS.is_error());
        assert_eq!(NtStatus::STATUS_SUCCESS.as_u32(), 0);

        assert!(!NtStatus::STATUS_INVALID_HANDLE.is_success());
        assert!(NtStatus::STATUS_INVALID_HANDLE.is_error());
        assert_eq!(NtStatus::STATUS_INVALID_HANDLE.as_u32(), 0xC000_0008);

        assert!(!NtStatus::STATUS_END_OF_FILE.is_success());
        assert!(NtStatus::STATUS_END_OF_FILE.is_error());
        assert_eq!(NtStatus::STATUS_END_OF_FILE.as_u32(), 0xC000_0011);
    }

    #[test]
    fn test_nthandle_semantics() {
        assert!(NtHandle::NULL.is_null());
        assert!(NtHandle::NULL.is_invalid());
        assert!(NtHandle::INVALID.is_invalid());
        assert!(NtHandle::CURRENT_PROCESS.is_pseudo());
        assert!(NtHandle::CURRENT_THREAD.is_pseudo());
        assert!(!NtHandle::FIRST_OUTPUT.is_pseudo());
        assert_eq!(NtHandle::CURRENT_PROCESS.as_u64(), 0xFFFF_FFFF_FFFF_FFFF);
        assert_eq!(NtHandle::FIRST_OUTPUT.as_u64(), 8);
    }

    #[test]
    fn test_nt_service_id_conversions() {
        assert_eq!(
            NtServiceId::from_u32(1),
            Some(NtServiceId::NtTerminateProcess)
        );
        assert_eq!(NtServiceId::from_u32(2), Some(NtServiceId::NtWriteFile));
        assert_eq!(NtServiceId::from_u32(3), Some(NtServiceId::NtClose));
        assert_eq!(NtServiceId::from_u32(0), None);
        // One behind the other from 1 on, and each number is its own.
        let is_one = |nr: &u32| NtServiceId::from_u32(*nr).is_some_and(|its| its as u32 == *nr);
        let behind = (1..).find(|nr| !is_one(nr)).expect("it ends");
        assert!((behind..behind + 1000).all(|nr| NtServiceId::from_u32(nr).is_none()));
    }

    #[test]
    fn test_wire_struct_layouts() {
        // Assert exact sizes and alignments matching x86_64 Windows NT standards
        assert_eq!(size_of::<IoStatusBlock>(), 16);
        assert_eq!(align_of::<IoStatusBlock>(), 8);
        assert_eq!(offset_of!(IoStatusBlock, status), 0);
        assert_eq!(offset_of!(IoStatusBlock, information), 8);

        assert_eq!(size_of::<UnicodeString>(), 16);
        assert_eq!(align_of::<UnicodeString>(), 8);
        assert_eq!(offset_of!(UnicodeString, length), 0);
        assert_eq!(offset_of!(UnicodeString, maximum_length), 2);
        assert_eq!(offset_of!(UnicodeString, buffer), 8);

        assert_eq!(size_of::<ObjectAttributes>(), 48);
        assert_eq!(align_of::<ObjectAttributes>(), 8);
        assert_eq!(offset_of!(ObjectAttributes, length), 0);
        assert_eq!(offset_of!(ObjectAttributes, root_directory), 8);
        assert_eq!(offset_of!(ObjectAttributes, object_name), 16);
        assert_eq!(offset_of!(ObjectAttributes, attributes), 24);
        assert_eq!(offset_of!(ObjectAttributes, security_descriptor), 32);
        assert_eq!(
            offset_of!(ObjectAttributes, security_quality_of_service),
            40
        );
    }

    #[test]
    fn test_environment_variable_lookup() {
        // Build sample UTF-16 environment block:
        // "PATH=C:\\bin\0FOO=BarBaz\0=C:=C:\\\0\0"
        let mut env: [u16; 34] = [0; 34];
        let entries = "PATH=C:\\bin\0FOO=BarBaz\0=C:=C:\\\0\0";
        for (i, c) in entries.encode_utf16().enumerate() {
            env[i] = c;
        }

        let path_name: [u16; 4] = ['p' as u16, 'A' as u16, 't' as u16, 'H' as u16];
        let val = find_environment_variable(&env, &path_name);
        assert!(val.is_some());
        let expected_val: [u16; 6] = [
            'C' as u16,
            ':' as u16,
            '\\' as u16,
            'b' as u16,
            'i' as u16,
            'n' as u16,
        ];
        assert_eq!(val.unwrap(), &expected_val);

        let foo_name: [u16; 3] = ['f' as u16, 'o' as u16, 'o' as u16];
        let val = find_environment_variable(&env, &foo_name);
        assert!(val.is_some());
        let expected_foo: [u16; 6] = [
            'B' as u16, 'a' as u16, 'r' as u16, 'B' as u16, 'a' as u16, 'z' as u16,
        ];
        assert_eq!(val.unwrap(), &expected_foo);

        // Not found
        let missing: [u16; 4] = ['N' as u16, 'O' as u16, 'P' as u16, 'E' as u16];
        assert!(find_environment_variable(&env, &missing).is_none());

        // Empty environment
        let empty_env: [u16; 2] = [0, 0];
        assert!(find_environment_variable(&empty_env, &path_name).is_none());

        // Empty variable name
        assert!(find_environment_variable(&env, &[]).is_none());
    }
}
