//! Which of the registers that a handler gives back count.
#![expect(clippy::expect_used, reason = "this is a test")]
use carrick_nt_abi::exception::{Context, Registers as Its};
use carrick_nt_user::{Before, only_what_counts};
use carrick_wire::Cursor;

/// Each byte is this one.
fn all(byte: u8) -> Context {
    let bytes = [byte; size_of::<Context>()];
    Cursor::new(&bytes).take().expect("registers")
}
/// `handler_rules.json`, "only the control registers are said to count". The other parts aren't recorded.
#[test]
fn only_what_a_handler_names_counts() {
    let (was, new) = (all(1), all(5));
    let whose = |new_one| if new_one { &new } else { &was };
    for (parts, control, integer, floating_point) in [
        (Its::CONTROL, true, false, false),
        (Its::INTEGER, false, true, false),
        (Its::FLOATING_POINT, false, false, true),
        (Its::ALL_PARTS, true, true, true),
        (0, false, false, false),
    ] {
        let mut context = new;
        context.registers.parts = parts;
        only_what_counts(&mut context, &Before::of(&was));
        let (its, want) = (&context.registers, &whose(integer).registers);
        assert_eq!(its.rbx, want.rbx, "{parts:#x}: rbx doesn't count");
        let some = |of: &Its| [of.rax, of.rcx, of.rbp, of.r8, of.r15];
        assert_eq!(some(its), some(want), "{parts:#x}: the general registers");
        let want = &whose(control).registers;
        assert_eq!([its.rip, its.rsp], [want.rip, want.rsp], "{parts:#x}");
        assert_eq!(its.eflags, want.eflags, "{parts:#x}: the flags");
        let want = whose(floating_point);
        assert_eq!(its.mxcsr, want.registers.mxcsr, "{parts:#x}: mxcsr");
        assert_eq!(context.float.fcw, want.float.fcw, "{parts:#x}: x87");
        assert_eq!(context.float.xmm, want.float.xmm, "{parts:#x}: SSE");
    }
}
