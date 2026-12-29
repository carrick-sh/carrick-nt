//! The kernel knows what the CPU says, and Windows says more: whether a division was by 0 or its result too large, which floating-point error
//! it was, that an instruction isn't for programs, and that a program has said that it's broken. All of that is in the instruction and in the
//! registers.
//!
//! The instructions are from the CPU's manuals: "Instruction Format", and "DIV", "IDIV", "HLT" and "INT n". Which `int` it is that ends a program is
//! on Microsoft's page about "__fastfail".
use crate::{Register, Registers};
use carrick_nt_abi::{
    NtStatus,
    exception::{Context, ExceptionRecord},
};
use carrick_wire::wrong;

/// Makes the record as exact as Windows has it. If this doesn't know the instruction, the record stays as it was.
///
/// `read` reads a byte of the program's memory, and says `None` where nobody can. It's only asked about bytes that the CPU has read itself
/// for this instruction, so they were there. Another thread may have taken them away since.
///
/// It's a function of its own, because the handlers are asked after it, and need the stack that its registers would take.
#[inline(never)]
pub fn be_exact(
    record: &mut ExceptionRecord,
    context: &Context,
    read: &mut impl FnMut(u64) -> Option<u8>,
) {
    let mut bytes = Reader {
        at: context.registers.rip,
        left: LONGEST,
        read,
    };
    match NtStatus::from_raw(record.code) {
        // The CPU says the same for an address that can't be. A jump to a page without code says something else, and nobody can read there.
        NtStatus::STATUS_ACCESS_VIOLATION if matches!(record.arguments, [0, u64::MAX, ..]) => {
            match Instruction::read(&mut bytes).map(|its| its.code) {
                Some(HLT) if !wrong!(HltIsABadAddress) => {
                    becomes(record, NtStatus::STATUS_PRIVILEGED_INSTRUCTION, &[])
                }
                Some(INT) if is_fast_fail(bytes.next()) && !wrong!(ABrokenProgramGoesOn) => {
                    becomes(record, NtStatus::STATUS_STACK_BUFFER_OVERRUN, &[])
                }
                _ => {}
            }
        }
        NtStatus::STATUS_INTEGER_DIVIDE_BY_ZERO => {
            let by = Instruction::read(&mut bytes)
                .and_then(|its| its.divides_by(&mut bytes, &Registers::of(context)));
            if by.is_some_and(|by| by != 0) && !wrong!(EveryDivisionIsByZero) {
                becomes(record, NtStatus::STATUS_INTEGER_OVERFLOW, &[])
            }
        }
        NtStatus::STATUS_FLOAT_INVALID_OPERATION => {
            let its = Instruction::read(&mut bytes);
            let is_for_x87 = its.is_some_and(|its| matches!(its.code, 0x9b | 0xd8..=0xdf));
            // Six bits say what has happened, and six others which of them the program doesn't want to hear of.
            let mxcsr = context.registers.mxcsr;
            let of_sse = mxcsr & !(mxcsr >> 7) & 0x3f;
            if of_sse != 0 && !is_for_x87 {
                becomes(record, which_error(of_sse), &[0, mxcsr.into()])
            } else {
                let status = u32::from(context.float.fsw);
                let of_x87 = status & !u32::from(context.float.fcw) & 0x3f;
                let code = match which_error(of_x87) {
                    NtStatus::STATUS_FLOAT_INVALID_OPERATION if status & 0x40 != 0 => {
                        NtStatus::STATUS_FLOAT_STACK_CHECK
                    }
                    code => code,
                };
                becomes(record, code, &[0])
            }
        }
        _ => {}
    }
}
fn becomes(record: &mut ExceptionRecord, code: NtStatus, arguments: &[u64]) {
    record.code = code.as_u32();
    record.count = u32::try_from(arguments.len()).unwrap_or(0);
    record.arguments = [0; 15];
    for (to, from) in record.arguments.iter_mut().zip(arguments) {
        *to = *from
    }
}
/// Bare: the six bits.
fn which_error(bits: u32) -> NtStatus {
    let all = [
        (4, NtStatus::STATUS_FLOAT_DIVIDE_BY_ZERO),
        (2, NtStatus::STATUS_FLOAT_DENORMAL_OPERAND),
        (8, NtStatus::STATUS_FLOAT_OVERFLOW),
        (16, NtStatus::STATUS_FLOAT_UNDERFLOW),
        (32, NtStatus::STATUS_FLOAT_INEXACT_RESULT),
    ];
    let found = all
        .into_iter()
        .find(|(bit, _)| bits & 1 == 0 && bits & bit != 0);
    found.map_or(NtStatus::STATUS_FLOAT_INVALID_OPERATION, |(_, code)| code)
}

/// The longest instruction has so many bytes.
const LONGEST: u8 = 15;
/// The bytes of an instruction, one after the other.
struct Reader<'r, R> {
    /// Where the next one is.
    at: u64,
    left: u8,
    read: &'r mut R,
}
impl<R: FnMut(u64) -> Option<u8>> Reader<'_, R> {
    fn next(&mut self) -> Option<u8> {
        self.left = self.left.checked_sub(1)?;
        let its = (self.read)(self.at);
        self.at = self.at.wrapping_add(1);
        its
    }
    /// A distance of one byte, or of four.
    fn near(&mut self) -> Option<i64> {
        Some(i64::from(self.next()?.cast_signed()))
    }
    fn far(&mut self) -> Option<i64> {
        let mut far = 0u32;
        for place in [0, 8, 16, 24] {
            far |= u32::from(self.next()?) << place
        }
        Some(i64::from(far.cast_signed()))
    }
}

const HLT: u8 = 0xf4;
/// "INT n", and its number for "__fastfail": a program says that it's broken.
const INT: u8 = 0xcd;
const FAST_FAIL: u8 = 0x29;
/// Bare: a byte. `None` if nobody can read it.
fn is_fast_fail(number: Option<u8>) -> bool {
    number.map_or(wrong!(ACutIntIsIt), |its| its == FAST_FAIL)
}
/// As far as anybody here has to know it.
#[derive(Clone, Copy)]
struct Instruction {
    /// The prefix for wide operands and for the upper eight registers, or 0.
    rex: u8,
    /// "Operand-size override".
    is_short: bool,
    /// Its address is something else than the rest of it says: it has another segment, or another width.
    is_elsewhere: bool,
    code: u8,
}
impl Instruction {
    /// Its prefixes and its first byte.
    fn read<R: FnMut(u64) -> Option<u8>>(from: &mut Reader<'_, R>) -> Option<Instruction> {
        let mut its = Instruction {
            rex: 0,
            is_short: false,
            is_elsewhere: false,
            code: 0,
        };
        loop {
            its.code = from.next()?;
            match its.code {
                0x66 => its.is_short = true,
                0x64 | 0x65 | 0x67 => its.is_elsewhere = true,
                0xf0 | 0xf2 | 0xf3 | 0x2e | 0x36 | 0x3e | 0x26 => {}
                0x40..=0x4f => {
                    its.rex = its.code;
                    its.code = from.next()?;
                    return Some(its);
                }
                _ => return Some(its),
            }
        }
    }
    /// What `div` or `idiv` divides by. `None` if it's neither, or if this can't find out.
    fn divides_by<R: FnMut(u64) -> Option<u8>>(
        self,
        from: &mut Reader<'_, R>,
        registers: &Registers,
    ) -> Option<u64> {
        let bytes: u32 = match self.code {
            0xf6 => 1,
            0xf7 if self.rex & 8 != 0 => 8,
            0xf7 if self.is_short => 2,
            0xf7 => 4,
            _ => return None,
        };
        let how = from.next()?;
        // "/6" and "/7".
        if how & 0x30 != 0x30 {
            return None;
        }
        if how >> 6 == 3 {
            let number = upper(how, self.rex);
            // Without that prefix, these four are the second bytes of the first four registers.
            let (number, down) = if bytes == 1 && self.rex == 0 && number >= 4 {
                (number & 3, 8)
            } else {
                (number, 0)
            };
            let whole = registers.get(Register::numbered(number)) >> down;
            return Some(match bytes {
                1 => whole & 0xff,
                2 => whole & 0xffff,
                4 => whole & 0xffff_ffff,
                _ => whole,
            });
        }
        if self.is_elsewhere {
            return None;
        }
        let at = self.address(how, from, registers)?;
        let mut divisor = 0u64;
        for index in (0..bytes).rev() {
            divisor = divisor << 8 | u64::from((from.read)(at.wrapping_add(index.into()))?)
        }
        Some(divisor)
    }
    /// "ModR/M" and "SIB".
    fn address<R: FnMut(u64) -> Option<u8>>(
        self,
        how: u8,
        from: &mut Reader<'_, R>,
        registers: &Registers,
    ) -> Option<u64> {
        let kind = how >> 6;
        let of = |number| registers.get(Register::numbered(number));
        let (base, index) = if how & 7 == 4 {
            let more = from.next()?;
            let which = upper(more >> 3, self.rex >> 1);
            // The stack pointer is no index.
            let index = if which == 4 {
                0
            } else {
                of(which) << (more >> 6)
            };
            if more & 7 == 5 && kind == 0 {
                return Some(index.wrapping_add_signed(from.far()?));
            }
            (of(upper(more, self.rex)), index)
        } else if how & 7 == 5 && kind == 0 {
            // From behind the instruction. `div` has nothing else behind this.
            let far = from.far()?;
            return Some(from.at.wrapping_add_signed(far));
        } else {
            (of(upper(how, self.rex)), 0)
        };
        let far = match kind {
            1 => from.near()?,
            2 => from.far()?,
            _ => 0,
        };
        Some(base.wrapping_add(index).wrapping_add_signed(far))
    }
}
/// A register's number: three bits, and one more out of the prefix.
///
/// Bare: bits of an instruction.
fn upper(three: u8, one: u8) -> u8 {
    three & 7 | (one & 1) << 3
}
