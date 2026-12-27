//! Which of the registers that a handler gives back count.
use carrick_nt_abi::exception::{Context, Registers as Its};
use carrick_nt_user::only_what_counts;
use carrick_wire::Cursor;

/// Each byte is this one.
fn all(byte: u8) -> Context {
    let bytes = [byte; size_of::<Context>()];
    Cursor::new(&bytes).take().expect("registers")
}
/// `handler_rules.json`, "only the control registers are said to count". The other parts aren't recorded.
#[test]
fn only_what_a_handler_names_counts() {
    let word = |byte: u8| u64::from_ne_bytes([byte; 8]);
    let half = |byte: u8| u32::from_ne_bytes([byte; 4]);
    for (parts, control, integer, floating_point) in [
        (Its::CONTROL, 5, 1, 1),
        (Its::INTEGER, 1, 5, 1),
        (Its::FLOATING_POINT, 1, 1, 5),
        (Its::ALL_PARTS, 5, 5, 5),
        (0, 1, 1, 1),
    ] {
        let (was, mut context) = (all(1), all(5));
        context.registers.parts = parts;
        only_what_counts(&mut context, &was);
        let its = &context.registers;
        assert_eq!(its.rbx, word(integer), "{parts:#x}: rbx doesn't count");
        for general in [its.rax, its.rcx, its.rbp, its.r8, its.r15] {
            assert_eq!(general, word(integer), "{parts:#x}")
        }
        assert_eq!([its.rip, its.rsp], [word(control); 2], "{parts:#x}");
        assert_eq!(its.eflags, half(control), "{parts:#x}");
        assert_eq!(its.mxcsr, half(floating_point), "{parts:#x}");
        assert_eq!(context.float.fcw, u16::from_ne_bytes([floating_point; 2]));
        assert_eq!(context.float.xmm, [[word(floating_point); 2]; 16]);
    }
}
