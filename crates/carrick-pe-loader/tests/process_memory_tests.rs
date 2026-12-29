//! The three blocks of a process, and the texts in them. The offsets of what a page of Microsoft's has are checked in
//! `carrick_nt_abi::wire`, as it is compiled.

use carrick_nt_abi::{GuestVa, LoadedImage, NtHandle, OurParameters, Rva, ThreadData};
use carrick_pe_loader::plan::VirtualAddress;
use carrick_pe_loader::process_memory::{ProcessMemoryConfig, ProcessMemoryImage};

#[test]
fn test_process_memory_layout_conformance() {
    let teb_va = VirtualAddress::new(0x0000_7FFE_1000_0000);
    let peb_va = VirtualAddress::new(0x0000_7FFE_2000_0000);
    let params_va = VirtualAddress::new(0x0000_7FFE_3000_0000);
    let handles = [20, 24, 28].map(NtHandle::from_raw);
    let loaded = LoadedImage {
        base: GuestVa::new(0x1_4000_0000),
        len: 0x3000,
        functions: Rva(0x2000),
        functions_len: 24,
        exports: Rva(0x3000),
        exports_len: 0x40,
        _gap: 0,
    };
    let its_data = ThreadData {
        first: GuestVa::new(0x1_4000_1000),
        copied: 8,
        len: 24,
        takes: 0x1_0000,
        functions: GuestVa::new(0x1_4000_1010),
    };
    let config = ProcessMemoryConfig {
        teb_va,
        peb_va,
        process_parameters_va: params_va,
        image_path: "C:\\hello_console.exe",
        command_line: "hello_console.exe",
        environment: &[("FOO", "BAR"), ("PATH", "C:\\bin")],
        standard_input: handles[0],
        standard_output: handles[1],
        standard_error: handles[2],
        images: [loaded; OurParameters::IMAGES],
        stack: (VirtualAddress::new(0x1000), VirtualAddress::new(0x9000)),
        thread_data: its_data,
        heap: VirtualAddress::new(0x7000_0000),
    };
    let image = ProcessMemoryImage::build(&config);

    assert_eq!(image.read_teb_self(), teb_va.as_u64());
    assert_eq!(image.read_teb_peb(), peb_va.as_u64());
    assert_eq!(image.peb_header().being_debugged, 0);
    assert_eq!(image.read_peb_process_parameters(), params_va.as_u64());

    let params = image.parameters_header();
    let OurParameters {
        standard_input,
        standard_output,
        standard_error,
        environment,
        images,
        stack_len,
        thread_data,
        heap,
    } = params.ours;
    assert_eq!(images, [loaded; OurParameters::IMAGES]);
    assert_eq!(stack_len, 0x8000);
    assert_eq!(thread_data, its_data);
    assert_eq!(heap.as_u64(), 0x7000_0000);
    let block = image.teb_header();
    let stack = [block.stack_limit, block.stack_base].map(GuestVa::as_u64);
    assert_eq!(stack, [0x1000, 0x9000]);
    assert_eq!([standard_input, standard_output, standard_error], handles);
    for (text, says) in [
        (params.image_path_name, config.image_path),
        (params.command_line, config.command_line),
    ] {
        assert_eq!(usize::from(text.length), says.len() * 2);
        assert_eq!(text.maximum_length, text.length + 2);
        assert!(text.buffer.as_u64() > params_va.as_u64());
        assert_eq!(text.buffer.as_u64() % 8, 0);
    }
    assert!(environment.as_u64() > params_va.as_u64());
    assert_eq!(environment.as_u64() % 8, 0);
}

#[test]
fn test_encoder_utf16_and_lengths_bytes_vs_chars() {
    // Tests that length is in BYTES (not UTF-16 code units / chars)
    let cmd = "myapp.exe --flag argument";
    let (length_bytes, max_length_bytes, raw_bytes) = carrick_pe_loader::encode_command_line(cmd);

    let char_count = cmd.chars().count();
    assert_eq!(length_bytes as usize, char_count * 2);
    assert_eq!(max_length_bytes as usize, (char_count + 1) * 2);
    assert_ne!(
        length_bytes as usize, char_count,
        "Length must be in bytes, not chars!"
    );
    assert_eq!(raw_bytes.len(), (char_count + 1) * 2);

    // Verify null terminator at end
    let trailing_u16 = u16::from_le_bytes(raw_bytes[raw_bytes.len() - 2..].try_into().unwrap());
    assert_eq!(trailing_u16, 0);

    // Verify first code unit
    let first_u16 = u16::from_le_bytes(raw_bytes[0..2].try_into().unwrap());
    assert_eq!(first_u16, b'm' as u16);
}

#[test]
fn test_encoder_empty_environment_block() {
    // An empty environment block in Windows NT must be double-null terminated ("\0\0" = 4 zero bytes)
    let env_bytes = carrick_pe_loader::encode_environment_block::<&str, &str>(&[]);
    assert_eq!(
        env_bytes.len(),
        4,
        "Empty environment block must be 4 bytes (2 UTF-16 nulls)"
    );
    assert_eq!(env_bytes, vec![0, 0, 0, 0]);

    // Build ProcessMemoryImage with empty environment
    let config = ProcessMemoryConfig {
        environment: &[],
        ..ProcessMemoryConfig::default()
    };
    let image = ProcessMemoryImage::build(&config);

    let env_va = image.read_environment_ptr();
    assert_eq!(env_va % 8, 0, "Environment pointer must be 8-byte aligned");

    let offset = (env_va - config.process_parameters_va.as_u64()) as usize;
    let env_slice = &image.process_parameters_bytes[offset..offset + 4];
    assert_eq!(env_slice, &[0, 0, 0, 0]);
}

#[test]
fn test_encoder_environment_pairs_and_double_nul_termination() {
    let vars = [("VAR1", "VALUE1"), ("KEY_TWO", "VALUE_TWO"), ("EMPTY", "")];
    let env_bytes = carrick_pe_loader::encode_environment_block(&vars);

    // Decode u16s
    let u16_units: Vec<u16> = env_bytes
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes(c.try_into().unwrap()))
        .collect();

    // Verify double-null termination: last two u16s must be 0
    assert!(u16_units.len() >= 2);
    assert_eq!(u16_units[u16_units.len() - 1], 0);
    assert_eq!(u16_units[u16_units.len() - 2], 0);

    // Use carrick-nt-abi's find_environment_variable to query
    let var1_name: Vec<u16> = "var1".encode_utf16().collect();
    let val1 = carrick_nt_abi::find_environment_variable(&u16_units, &var1_name);
    assert!(val1.is_some());
    let expected_val1: Vec<u16> = "VALUE1".encode_utf16().collect();
    assert_eq!(val1.unwrap(), &expected_val1[..]);

    let key_two_name: Vec<u16> = "Key_Two".encode_utf16().collect();
    let val2 = carrick_nt_abi::find_environment_variable(&u16_units, &key_two_name);
    assert!(val2.is_some());
    let expected_val2: Vec<u16> = "VALUE_TWO".encode_utf16().collect();
    assert_eq!(val2.unwrap(), &expected_val2[..]);

    let empty_name: Vec<u16> = "EMPTY".encode_utf16().collect();
    let val_empty = carrick_nt_abi::find_environment_variable(&u16_units, &empty_name);
    assert!(val_empty.is_some());
    assert_eq!(val_empty.unwrap(), &[]);

    let missing_name: Vec<u16> = "NONEXISTENT".encode_utf16().collect();
    assert!(carrick_nt_abi::find_environment_variable(&u16_units, &missing_name).is_none());
}

#[test]
fn test_encoder_alignment_across_arbitrary_string_lengths() {
    // Test with varying lengths to ensure 8-byte alignment regardless of string lengths
    for cmd in &[
        "a", "ab", "abc", "abcd", "abcde", "abcdef", "abcdefg", "12345678",
    ] {
        for path in &["x", "xy", "xyz", "C:\\foo.exe", "C:\\a\\b\\c\\d.exe"] {
            let config = ProcessMemoryConfig {
                image_path: path,
                command_line: cmd,
                environment: &[("K", "V")],
                ..ProcessMemoryConfig::default()
            };
            let image = ProcessMemoryImage::build(&config);
            let header = image.parameters_header();

            assert_eq!(
                header.image_path_name.buffer.as_u64() % 8,
                0,
                "ImagePath buffer unaligned"
            );
            assert_eq!(
                header.command_line.buffer.as_u64() % 8,
                0,
                "CommandLine buffer unaligned"
            );
            assert_eq!(
                header.ours.environment.as_u64() % 8,
                0,
                "Environment buffer unaligned"
            );

            assert_eq!(image.read_command_line_str(), *cmd);
        }
    }
}
