//! The three blocks of a process, and the texts in them. The offsets of what a page of Microsoft's has are checked in
//! `carrick_nt_abi::wire`, as it is compiled.

use carrick_nt_abi::{AboveStacks, GuestVa, MissingFunctions, NtHandle, OurParameters};
use carrick_pe_loader::process_memory::{ProcessMemoryConfig, ProcessMemoryImage};
use carrick_pe_loader::{plan::VirtualAddress, Left};

#[test]
fn test_process_memory_layout_conformance() {
    let teb_va = VirtualAddress::new(0x0000_7FFE_1000_0000);
    let peb_va = VirtualAddress::new(0x0000_7FFE_2000_0000);
    let params_va = VirtualAddress::new(0x0000_7FFE_3000_0000);
    let handles = [20, 24, 28].map(NtHandle::from_raw);
    let its_data = AboveStacks {
        takes: 0x1_0000,
        list: 0x20,
        files: 2,
    };
    let missing = MissingFunctions {
        pages: GuestVa::new(0x7300_0000),
        words: GuestVa::new(0x7400_0000),
        count: 6,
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
        images: GuestVa::new(0x7100_0000),
        images_count: 3,
        stack: (VirtualAddress::new(0x1000), VirtualAddress::new(0x9000)),
        above_stacks: its_data,
        hears: GuestVa::new(0x7200_0000),
        hears_count: 5,
        heap: VirtualAddress::new(0x7000_0000),
        missing,
        left: Left::ALL.words(),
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
        images_count,
        stack_len,
        above_stacks,
        hears,
        hears_count,
        heap,
        missing: said,
        left,
    } = params.ours;
    assert_eq!(left, Left::ALL.words());
    assert_eq!(said, missing);
    assert_eq!((images.as_u64(), images_count), (0x7100_0000, 3));
    assert_eq!(stack_len, 0x8000);
    assert_eq!(above_stacks, its_data);
    assert_eq!((hears.as_u64(), hears_count), (0x7200_0000, 5));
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

    // Our `kernel32` finds them there.
    let all = carrick_nt_user::Words::of(&u16_units);
    let var1_name: Vec<u16> = "var1".encode_utf16().collect();
    let val1 = all.value(&var1_name);
    assert!(val1.is_some());
    let expected_val1: Vec<u16> = "VALUE1".encode_utf16().collect();
    assert_eq!(val1.unwrap(), &expected_val1[..]);

    let key_two_name: Vec<u16> = "Key_Two".encode_utf16().collect();
    let val2 = all.value(&key_two_name);
    assert!(val2.is_some());
    let expected_val2: Vec<u16> = "VALUE_TWO".encode_utf16().collect();
    assert_eq!(val2.unwrap(), &expected_val2[..]);

    let empty_name: Vec<u16> = "EMPTY".encode_utf16().collect();
    let val_empty = all.value(&empty_name);
    assert!(val_empty.is_some());
    assert_eq!(val_empty.unwrap(), &[]);

    let missing_name: Vec<u16> = "NONEXISTENT".encode_utf16().collect();
    assert!(all.value(&missing_name).is_none());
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
