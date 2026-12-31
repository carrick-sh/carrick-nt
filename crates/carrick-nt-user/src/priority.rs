//! How urgent a program is. **Here that is only remembered:** the kernel under us has no priorities, so it changes nothing about who gets a CPU.
use carrick_wire::wrong;

/// A "priority class". There is none for real time: a program needs a right for that, and without it Windows gives it [`High`](Self::High).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PriorityClass {
    /// `IDLE_PRIORITY_CLASS`.
    Idle,
    /// `BELOW_NORMAL_PRIORITY_CLASS`.
    BelowNormal,
    /// `NORMAL_PRIORITY_CLASS`.
    Normal,
    /// `ABOVE_NORMAL_PRIORITY_CLASS`.
    AboveNormal,
    /// `HIGH_PRIORITY_CLASS`.
    High,
}
impl PriorityClass {
    /// The least urgent one comes first.
    const ALL: [PriorityClass; 5] = [
        PriorityClass::Idle,
        PriorityClass::BelowNormal,
        PriorityClass::Normal,
        PriorityClass::AboveNormal,
        PriorityClass::High,
    ];
    /// Bare: as a program reads it.
    pub const fn number(self) -> u32 {
        match self {
            PriorityClass::Idle => 0x40,
            PriorityClass::BelowNormal => 0x4000,
            PriorityClass::Normal => 0x20,
            PriorityClass::AboveNormal => 0x8000,
            PriorityClass::High => 0x80,
        }
    }
    /// `None` if no class is in it. Of several, the least urgent one counts, and nobody looks at the other bits. Windows was asked about 0x4020 and 0x21
    /// (`node_registry.json`).
    ///
    /// Bare: bits, as a program says them.
    pub fn of(says: u32) -> Option<PriorityClass> {
        /// `REALTIME_PRIORITY_CLASS`.
        const REAL_TIME: u32 = 0x100;
        if wrong!(OnlyOneClassAtOnce) && !says.is_power_of_two() {
            return None;
        }
        let its = Self::ALL.into_iter().find(|its| says & its.number() != 0);
        its.or_else(|| {
            (says & REAL_TIME != 0 && !wrong!(RealTimeIsRefused)).then_some(PriorityClass::High)
        })
    }
    /// For a program that starts with nobody saying what it gets. Microsoft's page of `CreateProcessW`: `NORMAL_PRIORITY_CLASS`, "unless the priority class of
    /// the creating process is `IDLE_PRIORITY_CLASS` or `BELOW_NORMAL_PRIORITY_CLASS`". Then it's its maker's.
    pub fn of_a_new_program(makers: Option<PriorityClass>) -> PriorityClass {
        match makers {
            Some(its @ (PriorityClass::Idle | PriorityClass::BelowNormal)) => its,
            Some(its) if wrong!(AnUrgentProgramStartsUrgentOnes) => its,
            Some(PriorityClass::Normal | PriorityClass::AboveNormal | PriorityClass::High)
            | None => PriorityClass::Normal,
        }
    }
}
