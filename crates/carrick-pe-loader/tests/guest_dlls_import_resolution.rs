//! Integration test verifying clean-room in-guest ntdll.dll and kernel32.dll with carrick-pe-loader.
//!
//! Citations:
//! - AGENTS.md clean-room rules (no Wine, no ReactOS, no leaked Microsoft code).
//! - docs/design/ntdll-bootstrap.md Section 2.3, 3.5, 6.4 (Milestone M2, issues NT-008 and NT-009).
//! - Microsoft PE and COFF Specification (Rev 11.0) Sections 6.3 (.edata) and 6.4 (.idata).

#[expect(dead_code, reason = "others use the rest")]
mod common;

use carrick_pe_loader::exports::{
    parse_export_directory, ExportDirectoryInfo, ExportTarget, PeExportProvider,
};
use carrick_pe_loader::headers::{
    PeHeaders, IMAGE_DIRECTORY_ENTRY_IMPORT, IMAGE_FILE_DLL, IMAGE_FILE_MACHINE_AMD64,
};
use carrick_pe_loader::imports::parse_and_resolve_imports;
use carrick_pe_loader::mapper::PeLoader;
use carrick_pe_loader::plan::VirtualAddress;
use common::kept;

/// All that a library offers, in the order of the alphabet.
fn names(its: &ExportDirectoryInfo) -> Vec<&str> {
    assert_eq!(its.names.len(), its.exports.len(), "each has one name");
    its.names.keys().map(String::as_str).collect()
}

#[test]
fn test_guest_dlls_architecture_and_exports() {
    // 1. Verify ntdll.dll
    let ntdll_bytes = kept("ntdll.dll");
    let ntdll_headers = PeHeaders::parse(&ntdll_bytes).expect("failed to parse ntdll.dll headers");

    assert_eq!(ntdll_headers.coff.machine, IMAGE_FILE_MACHINE_AMD64);
    assert!(
        ntdll_headers.coff.characteristics & IMAGE_FILE_DLL != 0,
        "ntdll.dll must declare IMAGE_FILE_DLL"
    );

    // Verify ntdll has no imports (direct syscall boundary)
    let ntdll_import_dir = ntdll_headers.data_directory(IMAGE_DIRECTORY_ENTRY_IMPORT);
    assert!(
        ntdll_import_dir.is_none() || !ntdll_import_dir.unwrap().is_present(),
        "ntdll.dll must have zero imports"
    );

    // Verify ntdll exports
    let ntdll_exports = parse_export_directory(&ntdll_headers, &ntdll_bytes)
        .expect("failed to parse ntdll exports")
        .expect("ntdll.dll missing export directory");

    assert_eq!(ntdll_exports.dll_name.to_ascii_lowercase(), "ntdll.dll");
    // Only these, and none by accident. `every_export_has_its_question` says why each may be there.
    assert_eq!(
        names(&ntdll_exports),
        [
            "NtCreateFile",
            "NtDeviceIoControlFile",
            "NtOpenFile",
            "NtQueryDirectoryFile",
            "NtQueryInformationFile",
            "NtQueryInformationProcess",
            "NtQuerySystemInformation",
            "NtQueryVolumeInformationFile",
            "NtReadFile",
            "NtSetInformationFile",
            "NtWriteFile",
            "RtlAddGrowableFunctionTable",
            "RtlCaptureStackBackTrace",
            "RtlDeleteGrowableFunctionTable",
            "RtlGetCurrentPeb",
            "RtlGetVersion",
            "RtlNtStatusToDosError",
            "VerSetConditionMask",
            "carrick_add_handler",
            "carrick_allocate",
            "carrick_bind_socket",
            "carrick_bind_to_port",
            "carrick_cancel",
            "carrick_cancel_thread",
            "carrick_capture",
            "carrick_close",
            "carrick_close_socket",
            "carrick_copy_handle",
            "carrick_end_process",
            "carrick_ends_now",
            "carrick_exception",
            "carrick_exit_process",
            "carrick_exit_thread",
            "carrick_fail_fast",
            "carrick_find_function",
            "carrick_find_library",
            "carrick_flush",
            "carrick_free",
            "carrick_free_library",
            "carrick_function_entry",
            "carrick_give_random",
            "carrick_give_slot_back",
            "carrick_heap",
            "carrick_heap_back",
            "carrick_heap_change",
            "carrick_heap_take",
            "carrick_heap_tell",
            "carrick_is_in_job",
            "carrick_join_job",
            "carrick_keep_folder",
            "carrick_let_more_through",
            "carrick_let_mutex_go",
            "carrick_let_thread_go",
            "carrick_library_with",
            "carrick_limit_job",
            "carrick_list_folder",
            "carrick_list_libraries",
            "carrick_listen",
            "carrick_load_library",
            "carrick_load_once_more",
            "carrick_lock_part",
            "carrick_look_at_program",
            "carrick_look_into_pipe",
            "carrick_make_event",
            "carrick_make_job",
            "carrick_make_mutex",
            "carrick_make_named_pipe",
            "carrick_make_pipe",
            "carrick_make_port",
            "carrick_make_semaphore",
            "carrick_make_socket",
            "carrick_make_thread",
            "carrick_make_timer",
            "carrick_mark_handle",
            "carrick_meet_at_pipe",
            "carrick_move_in_file",
            "carrick_open_file",
            "carrick_open_named_pipe",
            "carrick_open_nothing",
            "carrick_open_process",
            "carrick_process_start",
            "carrick_protect",
            "carrick_put_packet",
            "carrick_raise",
            "carrick_remove_handler",
            "carrick_sees_program",
            "carrick_set_event",
            "carrick_set_filter",
            "carrick_set_modes",
            "carrick_set_priority",
            "carrick_set_registers",
            "carrick_set_slot",
            "carrick_set_socket",
            "carrick_set_thread_priority",
            "carrick_set_timer",
            "carrick_sleep",
            "carrick_start_program",
            "carrick_step_up",
            "carrick_stop_thread",
            "carrick_stop_timer",
            "carrick_take_packets",
            "carrick_take_slot",
            "carrick_tell_facts",
            "carrick_tell_folder",
            "carrick_tell_free_memory",
            "carrick_tell_handle",
            "carrick_tell_job",
            "carrick_tell_library",
            "carrick_tell_machine",
            "carrick_tell_mark",
            "carrick_tell_memory",
            "carrick_tell_path",
            "carrick_tell_pipe",
            "carrick_tell_priority",
            "carrick_tell_process",
            "carrick_tell_registers",
            "carrick_tell_slot",
            "carrick_tell_socket",
            "carrick_tell_socket_address",
            "carrick_tell_thread",
            "carrick_tell_thread_priority",
            "carrick_tell_thread_times",
            "carrick_tell_time",
            "carrick_tell_times",
            "carrick_tell_use",
            "carrick_unlock_part",
            "carrick_unwind",
            "carrick_wait",
            "carrick_wait_for_any",
            "carrick_wait_for_pipe",
            "carrick_waits_for_lock",
            "carrick_wake_watchers",
            "carrick_watch",
        ]
    );

    // 2. Verify kernel32.dll
    let kernel32_bytes = kept("kernel32.dll");
    let kernel32_headers =
        PeHeaders::parse(&kernel32_bytes).expect("failed to parse kernel32.dll headers");

    assert_eq!(kernel32_headers.coff.machine, IMAGE_FILE_MACHINE_AMD64);
    assert!(
        kernel32_headers.coff.characteristics & IMAGE_FILE_DLL != 0,
        "kernel32.dll must declare IMAGE_FILE_DLL"
    );

    // Verify kernel32 exports
    let kernel32_exports = parse_export_directory(&kernel32_headers, &kernel32_bytes)
        .expect("failed to parse kernel32 exports")
        .expect("kernel32.dll missing export directory");

    assert_eq!(
        kernel32_exports.dll_name.to_ascii_lowercase(),
        "kernel32.dll"
    );
    assert_eq!(
        names(&kernel32_exports),
        [
            "AcquireSRWLockExclusive",
            "AcquireSRWLockShared",
            "AddVectoredContinueHandler",
            "AddVectoredExceptionHandler",
            "AreFileApisANSI",
            "AssignProcessToJobObject",
            "CancelIo",
            "CancelIoEx",
            "CancelSynchronousIo",
            "CancelWaitableTimer",
            "CloseHandle",
            "CompareStringOrdinal",
            "ConnectNamedPipe",
            "CopyFileW",
            "CreateDirectoryW",
            "CreateEventA",
            "CreateEventW",
            "CreateFileA",
            "CreateFileMappingW",
            "CreateFileW",
            "CreateHardLinkW",
            "CreateIoCompletionPort",
            "CreateJobObjectW",
            "CreateMutexA",
            "CreateMutexW",
            "CreateNamedPipeA",
            "CreateNamedPipeW",
            "CreatePipe",
            "CreateProcessW",
            "CreateSemaphoreA",
            "CreateThread",
            "CreateWaitableTimerA",
            "CreateWaitableTimerExW",
            "CreateWaitableTimerW",
            "DecodePointer",
            "DeleteCriticalSection",
            "DeleteFileW",
            "DeleteProcThreadAttributeList",
            "DuplicateHandle",
            "EncodePointer",
            "EnterCriticalSection",
            "ExitProcess",
            "ExitThread",
            "FileTimeToSystemTime",
            "FindClose",
            "FindFirstFileExW",
            "FindFirstFileW",
            "FindNextFileW",
            "FlsAlloc",
            "FlsFree",
            "FlsGetValue",
            "FlsSetValue",
            "FlushFileBuffers",
            "FormatMessageA",
            "FormatMessageW",
            "FreeEnvironmentStringsW",
            "FreeLibrary",
            "FreeLibraryAndExitThread",
            "GetACP",
            "GetCommandLineA",
            "GetCommandLineW",
            "GetConsoleMode",
            "GetConsoleOutputCP",
            "GetCurrentDirectoryW",
            "GetCurrentProcess",
            "GetCurrentProcessId",
            "GetCurrentThread",
            "GetCurrentThreadId",
            "GetCurrentThreadStackLimits",
            "GetDynamicTimeZoneInformation",
            "GetEnvironmentStringsW",
            "GetEnvironmentVariableW",
            "GetErrorMode",
            "GetExitCodeProcess",
            "GetExitCodeThread",
            "GetFileAttributesExW",
            "GetFileAttributesW",
            "GetFileInformationByHandle",
            "GetFileInformationByHandleEx",
            "GetFileSizeEx",
            "GetFileType",
            "GetFinalPathNameByHandleW",
            "GetFullPathNameW",
            "GetGeoInfoW",
            "GetHandleInformation",
            "GetLastError",
            "GetLocalTime",
            "GetLocaleInfoEx",
            "GetLogicalProcessorInformation",
            "GetLongPathNameW",
            "GetModuleFileNameW",
            "GetModuleHandleA",
            "GetModuleHandleExW",
            "GetModuleHandleW",
            "GetNamedPipeClientProcessId",
            "GetNamedPipeHandleStateA",
            "GetNamedPipeHandleStateW",
            "GetNamedPipeServerProcessId",
            "GetNativeSystemInfo",
            "GetOverlappedResult",
            "GetPriorityClass",
            "GetProcAddress",
            "GetProcessAffinityMask",
            "GetProcessHeap",
            "GetProcessId",
            "GetProcessIoCounters",
            "GetProcessTimes",
            "GetQueuedCompletionStatus",
            "GetQueuedCompletionStatusEx",
            "GetShortPathNameW",
            "GetStartupInfoW",
            "GetStdHandle",
            "GetSystemDirectoryA",
            "GetSystemDirectoryW",
            "GetSystemInfo",
            "GetSystemTime",
            "GetSystemTimeAsFileTime",
            "GetTempPathW",
            "GetThreadContext",
            "GetThreadPriority",
            "GetThreadTimes",
            "GetTickCount64",
            "GetTimeZoneInformation",
            "GetUserGeoID",
            "GetVolumeInformationByHandleW",
            "GlobalMemoryStatusEx",
            "HeapAlloc",
            "HeapFree",
            "HeapReAlloc",
            "HeapSize",
            "InitOnceBeginInitialize",
            "InitOnceComplete",
            "InitOnceExecuteOnce",
            "InitializeConditionVariable",
            "InitializeCriticalSection",
            "InitializeCriticalSectionAndSpinCount",
            "InitializeCriticalSectionEx",
            "InitializeProcThreadAttributeList",
            "InitializeSListHead",
            "InitializeSRWLock",
            "InterlockedFlushSList",
            "InterlockedPushEntrySList",
            "IsDebuggerPresent",
            "IsProcessInJob",
            "IsProcessorFeaturePresent",
            "IsValidCodePage",
            "K32EnumProcessModules",
            "K32GetModuleBaseNameW",
            "K32GetProcessMemoryInfo",
            "LeaveCriticalSection",
            "LoadLibraryA",
            "LoadLibraryExA",
            "LoadLibraryExW",
            "LoadLibraryW",
            "LocalAlloc",
            "LocalFree",
            "LockFile",
            "LockFileEx",
            "MoveFileExW",
            "MultiByteToWideChar",
            "NeedCurrentDirectoryForExePathW",
            "OpenFileMappingW",
            "OpenProcess",
            "PeekNamedPipe",
            "PostQueuedCompletionStatus",
            "QueryInformationJobObject",
            "QueryPerformanceCounter",
            "QueryPerformanceFrequency",
            "QueryThreadCycleTime",
            "QueueUserWorkItem",
            "RaiseException",
            "RaiseFailFastException",
            "ReOpenFile",
            "ReadFile",
            "RegisterWaitForSingleObject",
            "ReleaseMutex",
            "ReleaseSRWLockExclusive",
            "ReleaseSRWLockShared",
            "ReleaseSemaphore",
            "RemoveDirectoryW",
            "RemoveVectoredContinueHandler",
            "RemoveVectoredExceptionHandler",
            "ResetEvent",
            "ResumeThread",
            "RtlCaptureContext",
            "RtlLookupFunctionEntry",
            "RtlUnwindEx",
            "RtlVirtualUnwind",
            "SetConsoleCtrlHandler",
            "SetConsoleTitleW",
            "SetCurrentDirectoryW",
            "SetEndOfFile",
            "SetEnvironmentVariableW",
            "SetErrorMode",
            "SetEvent",
            "SetFileAttributesW",
            "SetFileCompletionNotificationModes",
            "SetFileInformationByHandle",
            "SetFilePointerEx",
            "SetFileTime",
            "SetHandleInformation",
            "SetInformationJobObject",
            "SetLastError",
            "SetNamedPipeHandleState",
            "SetPriorityClass",
            "SetProcessPriorityBoost",
            "SetThreadContext",
            "SetThreadPriority",
            "SetThreadStackGuarantee",
            "SetUnhandledExceptionFilter",
            "SetWaitableTimer",
            "Sleep",
            "SleepConditionVariableCS",
            "SleepConditionVariableSRW",
            "SuspendThread",
            "SwitchToThread",
            "SystemTimeToFileTime",
            "SystemTimeToTzSpecificLocalTime",
            "TerminateProcess",
            "TlsAlloc",
            "TlsFree",
            "TlsGetValue",
            "TlsSetValue",
            "TryAcquireSRWLockExclusive",
            "TryAcquireSRWLockShared",
            "TryEnterCriticalSection",
            "UnlockFile",
            "UnlockFileEx",
            "UnregisterWait",
            "UnregisterWaitEx",
            "UpdateProcThreadAttribute",
            "VerifyVersionInfoW",
            "VirtualAlloc",
            "VirtualFree",
            "VirtualProtect",
            "VirtualQuery",
            "WaitForMultipleObjects",
            "WaitForSingleObject",
            "WaitForSingleObjectEx",
            "WaitNamedPipeW",
            "WakeAllConditionVariable",
            "WakeConditionVariable",
            "WerGetFlags",
            "WerSetFlags",
            "WideCharToMultiByte",
            "WriteConsoleW",
            "WriteFile",
            "lstrlenW",
        ]
    );

    // The third one has one function.
    let random_bytes = kept("bcryptprimitives.dll");
    let random_headers = PeHeaders::parse(&random_bytes).expect("a library");
    let random = parse_export_directory(&random_headers, &random_bytes);
    let random = random.expect("a list").expect("it offers something");
    assert_eq!(names(&random), ["ProcessPrng"]);
    // The one for sockets, and the one for windows, which has one.
    let sockets = kept("ws2_32.dll");
    let headers = PeHeaders::parse(&sockets).expect("a library");
    let sockets = parse_export_directory(&headers, &sockets);
    let sockets = sockets.expect("a list").expect("it offers something");
    let all = [
        "FreeAddrInfoW",
        "GetAddrInfoW",
        "GetHostNameW",
        "GetNameInfoW",
        "WSACleanup",
        "WSAEnumProtocolsW",
        "WSAGetLastError",
        "WSASocketW",
        "WSAStartup",
        "bind",
        "closesocket",
        "gethostname",
        "getsockname",
        "getsockopt",
        "htonl",
        "htons",
        "ioctlsocket",
        "listen",
        "ntohl",
        "ntohs",
        "setsockopt",
        "socket",
    ];
    assert_eq!(names(&sockets), all);
    let windows = kept("user32.dll");
    let headers = PeHeaders::parse(&windows).expect("a library");
    let windows = parse_export_directory(&headers, &windows);
    let windows = windows.expect("a list").expect("it offers something");
    assert_eq!(names(&windows), ["GetSystemMetrics"]);
    // Random bytes and events are in one, a clock is in the second, the network's adapters are in the third, and what nobody has here is in the last two.
    for (library, expected) in [
        (
            "advapi32.dll",
            &[
                "CryptAcquireContextW",
                "CryptGenRandom",
                "CryptReleaseContext",
                "EventRegister",
                "EventSetInformation",
                "EventUnregister",
                "EventWriteTransfer",
                "RegCloseKey",
                "RegOpenKeyExA",
                "RegOpenKeyExW",
                "RegQueryValueExW",
                "SystemFunction036",
            ][..],
        ),
        ("winmm.dll", &["timeGetTime"]),
        ("iphlpapi.dll", &["GetAdaptersAddresses"]),
        (
            "crypt32.dll",
            &[
                "CertCloseStore",
                "CertEnumCertificatesInStore",
                "CertOpenStore",
            ],
        ),
        (
            "dbghelp.dll",
            &[
                "SymCleanup",
                "SymFromAddr",
                "SymGetLineFromAddr64",
                "SymGetOptions",
                "SymInitialize",
                "SymSetOptions",
            ],
        ),
    ] {
        let its = kept(library);
        let headers = PeHeaders::parse(&its).expect("a library");
        let its = parse_export_directory(&headers, &its);
        let its = its.expect("a list").expect("it offers something");
        assert_eq!(names(&its), expected, "{library}")
    }

    // 3. Verify kernel32 import graph: must contain ONLY ntdll.dll
    let mut provider = PeExportProvider::new();
    let ntdll_base = VirtualAddress::new(0x0000_7FFF_1000_0000);
    provider.register_module("ntdll.dll", ntdll_base, ntdll_exports.clone());

    let kernel32_base = VirtualAddress::new(0x0000_7FFF_2000_0000);
    let kernel32_bindings =
        parse_and_resolve_imports(&kernel32_headers, &kernel32_bytes, kernel32_base, &provider)
            .expect("failed to resolve kernel32.dll imports against ntdll.dll");

    assert!(
        !kernel32_bindings.is_empty(),
        "kernel32.dll must import from ntdll.dll"
    );
    let expected_vas: Vec<VirtualAddress> = ntdll_exports
        .exports
        .iter()
        .filter_map(|e| match e.target {
            ExportTarget::Rva(rva) => ntdll_base.place(rva),
            ExportTarget::Forwarder(_) => None,
        })
        .collect();
    for binding in &kernel32_bindings {
        assert!(
            expected_vas.contains(&binding.resolved_va),
            "unexpected resolved VA in kernel32.dll: {:?}",
            binding.resolved_va
        );
        assert!(binding.resolved_va > ntdll_base);
    }

    // The library behind the sets is on top of these two, and all that it asks for is there.
    let base_bytes = kept("kernelbase.dll");
    let base_headers = PeHeaders::parse(&base_bytes).expect("a library");
    let base = parse_export_directory(&base_headers, &base_bytes);
    let base = base.expect("a list").expect("it offers something");
    assert_eq!(base.dll_name.to_ascii_lowercase(), "kernelbase.dll");
    assert_eq!(
        names(&base),
        ["WaitOnAddress", "WakeByAddressAll", "WakeByAddressSingle"]
    );
    provider.register_module("kernel32.dll", kernel32_base, kernel32_exports);
    let its_place = VirtualAddress::new(0x0000_7FFF_3000_0000);
    let asked = parse_and_resolve_imports(&base_headers, &base_bytes, its_place, &provider)
        .expect("ntdll.dll and kernel32.dll have what it asks for");
    // To watch, to wake, and to say why not.
    assert_eq!(asked.len(), 3);
}

#[test]
fn test_resolve_hello_console_against_guest_dlls() {
    let ntdll_bytes = kept("ntdll.dll");
    let ntdll_headers = PeHeaders::parse(&ntdll_bytes).unwrap();
    let ntdll_exports = parse_export_directory(&ntdll_headers, &ntdll_bytes)
        .unwrap()
        .unwrap();

    let kernel32_bytes = kept("kernel32.dll");
    let kernel32_headers = PeHeaders::parse(&kernel32_bytes).unwrap();
    let kernel32_exports = parse_export_directory(&kernel32_headers, &kernel32_bytes)
        .unwrap()
        .unwrap();

    // Set up PeExportProvider with in-guest DLLs
    let mut provider = PeExportProvider::new();
    let ntdll_base = VirtualAddress::new(0x0000_7FFF_1000_0000);
    let kernel32_base = VirtualAddress::new(0x0000_7FFF_2000_0000);

    provider.register_module("ntdll.dll", ntdll_base, ntdll_exports.clone());
    provider.register_module("kernel32.dll", kernel32_base, kernel32_exports.clone());

    // Load hello_console.exe and resolve its imports through the ExportProvider
    let hello_bytes = kept("hello_console.exe");
    let loader = PeLoader::new(provider);
    let plan = loader
        .load(&hello_bytes)
        .expect("failed to load and resolve hello_console.exe");

    // Assert that every import in hello_console.exe resolved to a kernel32 export
    assert_eq!(plan.import_bindings.len(), 3);
    let kernel32_export_vas: Vec<VirtualAddress> = kernel32_exports
        .exports
        .iter()
        .filter_map(|e| match e.target {
            ExportTarget::Rva(rva) => kernel32_base.place(rva),
            ExportTarget::Forwarder(_) => None,
        })
        .collect();
    for binding in &plan.import_bindings {
        assert!(
            kernel32_export_vas.contains(&binding.resolved_va),
            "resolved VA {:?} is not a kernel32 export",
            binding.resolved_va
        );
    }

    // Apply the mapping plan to simulated guest memory and verify IAT content
    let mut guest_mem = vec![0u8; plan.total_virtual_size as usize];
    plan.apply_to_buffer(&hello_bytes, &mut guest_mem)
        .expect("apply_to_buffer failed for hello_console");

    for binding in &plan.import_bindings {
        let off = binding.iat_rva.0 as usize;
        let written_va = u64::from_le_bytes(guest_mem[off..off + 8].try_into().unwrap());
        assert_eq!(written_va, binding.resolved_va.as_u64());
    }
}

#[test]
fn test_resolve_echo_cmdline_env_against_guest_dlls() {
    let ntdll_bytes = kept("ntdll.dll");
    let ntdll_headers = PeHeaders::parse(&ntdll_bytes).unwrap();
    let ntdll_exports = parse_export_directory(&ntdll_headers, &ntdll_bytes)
        .unwrap()
        .unwrap();

    let kernel32_bytes = kept("kernel32.dll");
    let kernel32_headers = PeHeaders::parse(&kernel32_bytes).unwrap();
    let kernel32_exports = parse_export_directory(&kernel32_headers, &kernel32_bytes)
        .unwrap()
        .unwrap();

    let mut provider = PeExportProvider::new();
    let ntdll_base = VirtualAddress::new(0x0000_7FFF_1000_0000);
    let kernel32_base = VirtualAddress::new(0x0000_7FFF_2000_0000);

    provider.register_module("ntdll.dll", ntdll_base, ntdll_exports.clone());
    provider.register_module("kernel32.dll", kernel32_base, kernel32_exports.clone());

    // Load echo_cmdline_env.exe and resolve its imports
    let echo_bytes = kept("echo_cmdline_env.exe");
    let loader = PeLoader::new(provider);
    let plan = loader
        .load(&echo_bytes)
        .expect("failed to load and resolve echo_cmdline_env.exe");

    // All imports must resolve against kernel32.dll
    assert!(
        !plan.import_bindings.is_empty(),
        "echo_cmdline_env must have resolved imports"
    );
    let kernel32_export_vas: Vec<VirtualAddress> = kernel32_exports
        .exports
        .iter()
        .filter_map(|e| match e.target {
            ExportTarget::Rva(rva) => kernel32_base.place(rva),
            ExportTarget::Forwarder(_) => None,
        })
        .collect();
    for binding in &plan.import_bindings {
        assert!(
            kernel32_export_vas.contains(&binding.resolved_va),
            "resolved VA {:?} is not a kernel32 export",
            binding.resolved_va
        );
    }

    // Apply mapping plan to buffer and verify IAT
    let mut guest_mem = vec![0u8; plan.total_virtual_size as usize];
    plan.apply_to_buffer(&echo_bytes, &mut guest_mem)
        .expect("apply_to_buffer failed for echo_cmdline_env");

    for binding in &plan.import_bindings {
        let off = binding.iat_rva.0 as usize;
        let written_va = u64::from_le_bytes(guest_mem[off..off + 8].try_into().unwrap());
        assert_eq!(written_va, binding.resolved_va.as_u64());
    }
}

/// The kernel keeps a record for each piece of memory of an operation. A read or a write at a pipe has exactly one, and only these four functions could give
/// it more.
#[test]
fn nobody_can_ask_for_more_pieces_of_memory() {
    const MANY_PIECES: [&str; 4] = [
        "NtReadFileScatter",
        "NtWriteFileGather",
        "ReadFileScatter",
        "WriteFileGather",
    ];
    for library in ["ntdll.dll", "kernel32.dll", "kernelbase.dll"] {
        let bytes = kept(library);
        let headers = PeHeaders::parse(&bytes).expect("its heads");
        let all = parse_export_directory(&headers, &bytes).expect("its exports");
        let all = all.expect("it has some");
        let its = names(&all);
        assert!(!its.is_empty(), "{library} has nothing at all");
        for name in MANY_PIECES {
            assert!(!its.contains(&name), "{library} has {name}");
        }
    }
}
