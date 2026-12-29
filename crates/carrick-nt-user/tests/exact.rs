//! What the CPU says of an instruction that fails, and what Windows says of it.
//!
//! `exceptions.exe` has the cases that real Windows was asked about. Here are the ways in which a division can say by what it divides.
#![expect(clippy::panic, clippy::expect_used, reason = "this is a test")]
use carrick_nt_abi::{
    NtStatus,
    exception::{Context, ExceptionRecord},
};
use carrick_nt_user::{CodeVa, Register, Registers, be_exact};
use carrick_wire::Cursor;

const AT: u64 = 0x1_4000_1000;
/// Each register has another number in its middle, so that no two addresses are the same.
fn context() -> Context {
    let zeros = [0u8; size_of::<Context>()];
    let mut context: Context = Cursor::new(&zeros).take().expect("so many bytes");
    let mut registers = Registers::new(CodeVa(AT));
    for (which, number) in Register::ALL.into_iter().zip(1..) {
        registers.set(which, number << 20)
    }
    registers.put_into(&mut context);
    context
}
fn record(code: NtStatus, arguments: &[u64]) -> ExceptionRecord {
    let mut all = [0; 15];
    all[..arguments.len()].copy_from_slice(arguments);
    ExceptionRecord {
        code: code.as_u32(),
        flags: 0,
        before: 0,
        address: AT,
        count: arguments.len() as u32,
        unused: 0,
        arguments: all,
    }
}
fn of(number: u64) -> u64 {
    (number + 1) << 20
}

/// Nobody may read behind the instruction, or anywhere but at the divisor: there may be nothing.
fn divides(bytes: &[u8], divisor: Option<(u64, &[u8])>, context: &Context) -> ExceptionRecord {
    let mut its = record(NtStatus::STATUS_INTEGER_DIVIDE_BY_ZERO, &[]);
    be_exact(&mut its, context, &mut |at| {
        let into = |from: u64, bytes: &[u8]| {
            let far = usize::try_from(at.checked_sub(from)?).ok()?;
            bytes.get(far).copied()
        };
        let found = into(AT, bytes).or_else(|| into(divisor?.0, divisor?.1));
        Some(found.unwrap_or_else(|| panic!("{bytes:02x?} reads {at:#x}")))
    });
    its
}
const TOO_LARGE: u32 = NtStatus::STATUS_INTEGER_OVERFLOW.as_u32();
const BY_ZERO: u32 = NtStatus::STATUS_INTEGER_DIVIDE_BY_ZERO.as_u32();

#[test]
fn a_division_says_by_what_it_divides() {
    let context = context();
    let cases: &[(&str, &[u8], u64, usize)] = &[
        ("div byte ptr [rax]", &[0xf6, 0x30], of(0), 1),
        ("idiv word ptr [rcx]", &[0x66, 0xf7, 0x39], of(1), 2),
        ("div dword ptr [rdx]", &[0xf7, 0x32], of(2), 4),
        ("idiv qword ptr [rbx]", &[0x48, 0xf7, 0x3b], of(3), 8),
        ("div dword ptr [r8]", &[0x41, 0xf7, 0x30], of(8), 4),
        ("div dword ptr [rsp]", &[0xf7, 0x34, 0x24], of(4), 4),
        ("div dword ptr [r12]", &[0x41, 0xf7, 0x34, 0x24], of(12), 4),
        ("div dword ptr [rbp - 8]", &[0xf7, 0x75, 0xf8], of(5) - 8, 4),
        ("div dword ptr [r13]", &[0x41, 0xf7, 0x75, 0], of(13), 4),
        (
            "div dword ptr [rsi + 0x12345]",
            &[0xf7, 0xb6, 0x45, 0x23, 1, 0],
            of(6) + 0x12345,
            4,
        ),
        (
            "div qword ptr [rax + 8*r9 + 0x10]",
            &[0x4a, 0xf7, 0x74, 0xc8, 0x10],
            of(0) + 8 * of(9) + 0x10,
            8,
        ),
        (
            "div dword ptr [4*rcx + 0x100]",
            &[0xf7, 0x34, 0x8d, 0, 1, 0, 0],
            4 * of(1) + 0x100,
            4,
        ),
        (
            "div dword ptr [rip + 0x20]",
            &[0xf7, 0x35, 0x20, 0, 0, 0],
            AT + 6 + 0x20,
            4,
        ),
        (
            "div dword ptr [rip - 0x20]",
            &[0xf7, 0x35, 0xe0, 0xff, 0xff, 0xff],
            AT + 6 - 0x20,
            4,
        ),
    ];
    for (name, bytes, at, wide) in cases {
        // Only the last byte says that it isn't 0.
        let mut divisor = [0u8; 8];
        divisor[wide - 1] = 1;
        for (divisor, want) in [(&divisor, TOO_LARGE), (&[0; 8], BY_ZERO)] {
            let its = divides(bytes, Some((*at, &divisor[..*wide])), &context);
            assert_eq!(its.code, want, "another divisor of {name}");
            assert_eq!(its.count, 0, "{name}");
        }
    }
}
#[test]
fn a_divisor_can_be_a_part_of_a_register() {
    let cases: &[(&str, &[u8], Register, u64)] = &[
        ("div cl", &[0xf6, 0xf1], Register::Rcx, 0xff),
        ("div ch", &[0xf6, 0xf5], Register::Rcx, 0xff00),
        ("div bpl", &[0x40, 0xf6, 0xf5], Register::Rbp, 0xff),
        ("div r13b", &[0x41, 0xf6, 0xf5], Register::R13, 0xff),
        ("div cx", &[0x66, 0xf7, 0xf1], Register::Rcx, 0xffff),
        ("idiv ecx", &[0xf7, 0xf9], Register::Rcx, 0xffff_ffff),
        ("div r9d", &[0x41, 0xf7, 0xf1], Register::R9, 0xffff_ffff),
        ("div rcx", &[0x48, 0xf7, 0xf1], Register::Rcx, u64::MAX),
    ];
    for (name, bytes, which, part) in cases {
        for (has, want) in [(*part, TOO_LARGE), (!part, BY_ZERO)] {
            let mut context = context();
            let mut registers = Registers::of(&context);
            registers.set(*which, has);
            registers.put_into(&mut context);
            let its = divides(bytes, None, &context);
            assert_eq!(its.code, want, "another divisor of {name}");
        }
    }
}
/// It has another segment or another width, or it's no division at all. Then the record says what the CPU does.
#[test]
fn what_nobody_knows_stays_as_it_was() {
    for bytes in [
        &[0x64, 0xf7, 0x30][..],
        &[0x67, 0xf7, 0x30],
        &[0xf7, 0xe1],
        &[0xcd, 0],
        &[0x66; 15],
    ] {
        let its = divides(bytes, None, &context());
        assert_eq!(its.code, BY_ZERO, "{bytes:02x?}");
    }
}
#[test]
fn only_hlt_is_privileged() {
    let bad = |bytes: &'static [u8], arguments: [u64; 2]| {
        let mut its = record(NtStatus::STATUS_ACCESS_VIOLATION, &arguments);
        be_exact(&mut its, &context(), &mut |at| {
            let far = at.checked_sub(AT).and_then(|far| usize::try_from(far).ok());
            let byte = far.and_then(|far| bytes.get(far));
            Some(*byte.unwrap_or_else(|| panic!("{bytes:02x?} reads {at:#x}")))
        });
        (its.code, its.count)
    };
    const NOWHERE: [u64; 2] = [0, u64::MAX];
    let privileged = (NtStatus::STATUS_PRIVILEGED_INSTRUCTION.as_u32(), 0);
    let stays = (NtStatus::STATUS_ACCESS_VIOLATION.as_u32(), 2);
    assert_eq!(bad(&[0xf4], NOWHERE), privileged);
    assert_eq!(bad(&[0x66, 0x48, 0xf4], NOWHERE), privileged);
    assert_eq!(bad(&[0x8a], NOWHERE), stays);
    // "__fastfail", and the numbers beside it.
    let broken = (NtStatus::STATUS_STACK_BUFFER_OVERRUN.as_u32(), 0);
    assert_eq!(bad(&[0xcd, 0x29], NOWHERE), broken, "int 0x29");
    assert_eq!(bad(&[0xcd, 0x28], NOWHERE), stays);
    assert_eq!(bad(&[0xcd, 0x2a], NOWHERE), stays);
    // The page ends behind its first byte.
    let mut cut = record(NtStatus::STATUS_ACCESS_VIOLATION, &NOWHERE);
    be_exact(&mut cut, &context(), &mut |at| (at == AT).then_some(0xcd));
    assert_eq!((cut.code, cut.count), stays, "an int without its number");
    // A jump went there, and nobody can read it.
    assert_eq!(bad(&[], [8, AT]), stays);
}
/// What each bit means is from the CPU's manuals. The codes and their arguments are as Windows has them for a division by 0.
#[test]
fn a_floating_point_error_has_a_code_of_its_own() {
    let codes = [
        NtStatus::STATUS_FLOAT_INVALID_OPERATION,
        NtStatus::STATUS_FLOAT_DENORMAL_OPERAND,
        NtStatus::STATUS_FLOAT_DIVIDE_BY_ZERO,
        NtStatus::STATUS_FLOAT_OVERFLOW,
        NtStatus::STATUS_FLOAT_UNDERFLOW,
        NtStatus::STATUS_FLOAT_INEXACT_RESULT,
    ];
    let hears = |context: &Context, byte: u8| {
        let mut its = record(NtStatus::STATUS_FLOAT_INVALID_OPERATION, &[]);
        be_exact(&mut its, context, &mut |at| (at == AT).then_some(byte));
        let arguments = its.arguments[..its.count as usize].to_vec();
        (NtStatus::from_raw(its.code), arguments)
    };
    for (bit, code) in codes.into_iter().enumerate() {
        // The other five have happened too, but the program doesn't want to hear of them.
        let masks = 0x3f & !(1 << bit);
        let mut its = context();
        its.registers.mxcsr = masks << 7 | 0x3f;
        its.float.fcw = 0x3f;
        let arguments = vec![0, u64::from(its.registers.mxcsr)];
        assert_eq!(hears(&its, 0x0f), (code, arguments), "SSE, bit {bit}");

        its.float.fcw = masks as u16;
        its.float.fsw = 0x3f;
        assert_eq!(hears(&its, 0x9b), (code, vec![0]), "x87, bit {bit}");
    }
    let mut its = context();
    (its.registers.mxcsr, its.float.fcw, its.float.fsw) = (0x1f80, 0x3e, 0x41);
    let stack = (NtStatus::STATUS_FLOAT_STACK_CHECK, vec![0]);
    assert_eq!(hears(&its, 0xd9), stack);
}
