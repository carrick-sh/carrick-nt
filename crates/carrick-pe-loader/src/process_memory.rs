//! The three blocks that a process and its thread find in memory: `TEB`, `PEB` and `RTL_USER_PROCESS_PARAMETERS`.
//!
//! `carrick_nt_abi::wire` says of each field whether it is from a page of Microsoft's, or ours.

use crate::plan::VirtualAddress;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use carrick_nt_abi::{
    AboveStacks, GuestVa, LeftForLibraries, MissingFunctions, NtHandle, OurParameters, Peb,
    RtlUserProcessParameters, Teb, UnicodeString,
};
use carrick_wire::bytes_of;

/// How much room a thread's block has. Microsoft's page for `TEB` names fields up to 0x1788.
pub const TEB_SIZE: usize = 0x1800;
/// How much room a process's block has: a page.
pub const PEB_SIZE: usize = 0x1000;

/// Encodes a command-line string into UTF-16 code units with a terminating null character.
///
/// In Microsoft NT:
/// - `length` in `UNICODE_STRING` is in BYTES, excluding the terminating null code unit.
/// - `maximum_length` in `UNICODE_STRING` is in BYTES, including the terminating null code unit.
///
/// Returns `(length_bytes, max_length_bytes, utf16_bytes)`.
pub fn encode_command_line(cmd_line: &str) -> (u16, u16, Vec<u8>) {
    let utf16: Vec<u16> = cmd_line.encode_utf16().chain(Some(0)).collect();
    let length_bytes = ((utf16.len() - 1) * 2) as u16;
    let max_length_bytes = (utf16.len() * 2) as u16;

    let mut bytes = Vec::with_capacity(utf16.len() * 2);
    for u in &utf16 {
        bytes.extend_from_slice(bytes_of(u));
    }
    (length_bytes, max_length_bytes, bytes)
}

/// Encodes key-value environment pairs into a double-null-terminated UTF-16 block.
///
/// In Windows NT, the environment block format is:
/// - Each variable is encoded as `Key=Value\0` in UTF-16 code units (2 bytes per char).
/// - The entire block is terminated with an additional null code unit (`\0`), making it double-null terminated.
/// - An empty environment block consists solely of two null UTF-16 characters (`\0\0`, 4 zero bytes).
pub fn encode_environment_block<K: AsRef<str>, V: AsRef<str>>(vars: &[(K, V)]) -> Vec<u8> {
    let mut utf16_units: Vec<u16> = Vec::new();
    let mut has_entries = false;

    for (k, v) in vars {
        has_entries = true;
        utf16_units.extend(k.as_ref().encode_utf16());
        utf16_units.push(b'=' as u16);
        utf16_units.extend(v.as_ref().encode_utf16());
        utf16_units.push(0); // Null terminator for this entry
    }

    if has_entries {
        utf16_units.push(0); // Additional null terminator for double-null termination of block
    } else {
        // An empty environment block is "\0\0" (2 null wchar_t code units)
        utf16_units.push(0);
        utf16_units.push(0);
    }

    let mut bytes = Vec::with_capacity(utf16_units.len() * 2);
    for u in &utf16_units {
        bytes.extend_from_slice(bytes_of(u));
    }
    bytes
}

/// Builder configuration for process and thread memory structures.
#[derive(Clone)]
pub struct ProcessMemoryConfig<'a> {
    pub teb_va: VirtualAddress,
    pub peb_va: VirtualAddress,
    pub process_parameters_va: VirtualAddress,
    pub image_path: &'a str,
    pub command_line: &'a str,
    pub environment: &'a [(&'a str, &'a str)],
    pub standard_input: NtHandle,
    pub standard_output: NtHandle,
    pub standard_error: NtHandle,
    /// Where the list of all images is.
    pub images: GuestVa,
    /// Bare: a count.
    pub images_count: u64,
    /// The lowest address of the first thread's stack, and the first one above it.
    pub stack: (VirtualAddress, VirtualAddress),
    /// What lies above each stack.
    pub above_stacks: AboveStacks,
    /// The list of files that hear of something.
    pub hears: GuestVa,
    /// Bare: a count.
    pub hears_count: u64,
    /// Where the region for the process's heap is.
    pub heap: VirtualAddress,
    /// The functions that nobody has.
    pub missing: MissingFunctions,
    /// What libraries that come later may take.
    pub left: LeftForLibraries,
}

impl<'a> Default for ProcessMemoryConfig<'a> {
    fn default() -> Self {
        Self {
            teb_va: VirtualAddress::new(0x0000_7FFE_0000_0000),
            peb_va: VirtualAddress::new(0x0000_7FFE_0001_0000),
            process_parameters_va: VirtualAddress::new(0x0000_7FFE_0002_0000),
            image_path: "C:\\hello_console.exe",
            command_line: "hello_console.exe",
            environment: &[],
            standard_input: NtHandle::FIRST_INPUT,
            standard_output: NtHandle::FIRST_OUTPUT,
            standard_error: NtHandle::FIRST_ERROR,
            images: GuestVa::NULL,
            images_count: 0,
            stack: (VirtualAddress::new(0), VirtualAddress::new(0)),
            above_stacks: AboveStacks::default(),
            hears: GuestVa::NULL,
            hears_count: 0,
            heap: VirtualAddress::new(0),
            missing: MissingFunctions::default(),
            left: LeftForLibraries::default(),
        }
    }
}

/// The constructed memory images for TEB, PEB, and Process Parameters.
#[derive(Clone)]
pub struct ProcessMemoryImage {
    /// Raw byte buffer for the TEB.
    pub teb_bytes: Vec<u8>,
    /// Raw byte buffer for the PEB.
    pub peb_bytes: Vec<u8>,
    /// Raw byte buffer for RTL_USER_PROCESS_PARAMETERS.
    pub process_parameters_bytes: Vec<u8>,
    /// Virtual address assigned to the TEB.
    pub teb_va: VirtualAddress,
    /// Virtual address assigned to the PEB.
    pub peb_va: VirtualAddress,
    /// Virtual address assigned to RTL_USER_PROCESS_PARAMETERS.
    pub process_parameters_va: VirtualAddress,
}

impl ProcessMemoryImage {
    /// Writes the three blocks. What a page of Microsoft's calls reserved is zero.
    pub fn build(config: &ProcessMemoryConfig<'_>) -> Self {
        // 1. Build Process Parameters
        let mut params_bytes = vec![0u8; core::mem::size_of::<RtlUserProcessParameters>()];

        // Encode UTF-16 strings and environment block
        let (image_path_bytes_len, image_path_max_len, image_path_bytes) =
            encode_command_line(config.image_path);
        let (cmd_line_bytes_len, cmd_line_max_len, cmd_line_bytes) =
            encode_command_line(config.command_line);
        let env_bytes = encode_environment_block(config.environment);

        // Align ImagePathName buffer to 8 bytes and append
        while !params_bytes.len().is_multiple_of(8) {
            params_bytes.push(0);
        }
        let image_path_offset = params_bytes.len();
        params_bytes.extend_from_slice(&image_path_bytes);

        // Align CommandLine buffer to 8 bytes and append
        while !params_bytes.len().is_multiple_of(8) {
            params_bytes.push(0);
        }
        let cmd_line_offset = params_bytes.len();
        params_bytes.extend_from_slice(&cmd_line_bytes);

        // Align Environment buffer to 8 bytes and append
        while !params_bytes.len().is_multiple_of(8) {
            params_bytes.push(0);
        }
        let env_offset = params_bytes.len();
        params_bytes.extend_from_slice(&env_bytes);

        let image_path_va = config
            .process_parameters_va
            .checked_add(image_path_offset as u64)
            .unwrap();
        let cmd_line_va = config
            .process_parameters_va
            .checked_add(cmd_line_offset as u64)
            .unwrap();
        let env_va = config
            .process_parameters_va
            .checked_add(env_offset as u64)
            .unwrap();

        // Write typed RTL_USER_PROCESS_PARAMETERS wire struct header
        let params_header = RtlUserProcessParameters {
            reserved1: [0; 16],
            reserved2: [GuestVa::NULL; 10],
            image_path_name: UnicodeString::new(
                image_path_bytes_len,
                image_path_max_len,
                GuestVa::new(image_path_va.as_u64()),
            ),
            command_line: UnicodeString::new(
                cmd_line_bytes_len,
                cmd_line_max_len,
                GuestVa::new(cmd_line_va.as_u64()),
            ),
            ours: OurParameters {
                standard_input: config.standard_input,
                standard_output: config.standard_output,
                standard_error: config.standard_error,
                environment: GuestVa::new(env_va.as_u64()),
                images: config.images,
                images_count: config.images_count,
                stack_len: config
                    .stack
                    .1
                    .as_u64()
                    .saturating_sub(config.stack.0.as_u64()),
                above_stacks: config.above_stacks,
                hears: config.hears,
                hears_count: config.hears_count,
                heap: GuestVa::new(config.heap.as_u64()),
                missing: config.missing,
                left: config.left,
            },
        };

        let header_slice = unsafe {
            core::slice::from_raw_parts(
                &params_header as *const _ as *const u8,
                core::mem::size_of::<RtlUserProcessParameters>(),
            )
        };
        params_bytes[..header_slice.len()].copy_from_slice(header_slice);

        // 2. Build PEB using typed wire struct
        let mut peb_bytes = vec![0u8; PEB_SIZE];
        let peb_header = Peb {
            reserved1: [0; 2],
            being_debugged: 0,
            reserved2: [0; 1],
            _gap: 0,
            reserved3: [GuestVa::NULL; 2],
            // Our libraries keep no list of modules.
            ldr: GuestVa::NULL,
            process_parameters: GuestVa::new(config.process_parameters_va.as_u64()),
        };
        let peb_slice = unsafe {
            core::slice::from_raw_parts(
                &peb_header as *const _ as *const u8,
                core::mem::size_of::<Peb>(),
            )
        };
        peb_bytes[..peb_slice.len()].copy_from_slice(peb_slice);

        // 3. Build TEB using typed wire struct
        let mut teb_bytes = vec![0u8; TEB_SIZE];
        let teb_header = Teb {
            stack_base: GuestVa::new(config.stack.1.as_u64()),
            stack_limit: GuestVa::new(config.stack.0.as_u64()),
            itself: GuestVa::new(config.teb_va.as_u64()),
            process_environment_block: GuestVa::new(config.peb_va.as_u64()),
            // The thread itself writes its number there.
            ..Teb::default()
        };
        let teb_slice = unsafe {
            core::slice::from_raw_parts(
                &teb_header as *const _ as *const u8,
                core::mem::size_of::<Teb>(),
            )
        };
        teb_bytes[..teb_slice.len()].copy_from_slice(teb_slice);

        Self {
            teb_bytes,
            peb_bytes,
            process_parameters_bytes: params_bytes,
            teb_va: config.teb_va,
            peb_va: config.peb_va,
            process_parameters_va: config.process_parameters_va,
        }
    }

    /// Access typed RTL_USER_PROCESS_PARAMETERS header.
    #[inline]
    pub fn parameters_header(&self) -> &RtlUserProcessParameters {
        assert!(
            self.process_parameters_bytes.len() >= core::mem::size_of::<RtlUserProcessParameters>()
        );
        unsafe { &*(self.process_parameters_bytes.as_ptr() as *const RtlUserProcessParameters) }
    }

    /// Access typed PEB header.
    #[inline]
    pub fn peb_header(&self) -> &Peb {
        assert!(self.peb_bytes.len() >= core::mem::size_of::<Peb>());
        unsafe { &*(self.peb_bytes.as_ptr() as *const Peb) }
    }

    /// Access typed TEB header prefix.
    #[inline]
    pub fn teb_header(&self) -> &Teb {
        assert!(self.teb_bytes.len() >= core::mem::size_of::<Teb>());
        unsafe { &*(self.teb_bytes.as_ptr() as *const Teb) }
    }

    /// What the thread's block says about where it is.
    pub fn read_teb_self(&self) -> u64 {
        self.teb_header().itself.as_u64()
    }

    /// Validates TEB pointer to PEB at `GS:[0x60]`.
    pub fn read_teb_peb(&self) -> u64 {
        self.teb_header().process_environment_block.as_u64()
    }

    /// Validates PEB ProcessParameters pointer at offset 0x20.
    pub fn read_peb_process_parameters(&self) -> u64 {
        self.peb_header().process_parameters.as_u64()
    }

    /// Where the environment lies.
    pub fn read_environment_ptr(&self) -> u64 {
        self.parameters_header().ours.environment.as_u64()
    }

    /// Reads CommandLine string from process parameter memory.
    pub fn read_command_line_str(&self) -> String {
        let cmd = self.parameters_header().command_line;
        if cmd.length == 0 || cmd.buffer.is_null() {
            return String::new();
        }
        let offset = (cmd.buffer.as_u64() - self.process_parameters_va.as_u64()) as usize;
        let char_count = (cmd.length / 2) as usize;
        let u16_slice: &[u16] = unsafe {
            core::slice::from_raw_parts(
                self.process_parameters_bytes[offset..].as_ptr() as *const u16,
                char_count,
            )
        };
        alloc::string::String::from_utf16_lossy(u16_slice)
    }
}
