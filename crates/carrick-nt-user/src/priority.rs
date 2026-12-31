//! How urgent a program or a thread is. **Here that is only remembered:** the kernel under us has no priorities, so it changes nothing about who gets a CPU.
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
    /// Where the threads of such a program stand if they want nothing else. Microsoft Learn, "Scheduling Priorities": `THREAD_PRIORITY_NORMAL`.
    ///
    /// Bare: from 0 to 31, as a program reads it.
    pub const fn base(self) -> i32 {
        match self {
            PriorityClass::Idle => 4,
            PriorityClass::BelowNormal => 6,
            PriorityClass::Normal => 8,
            PriorityClass::AboveNormal => 10,
            PriorityClass::High => 13,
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
/// How urgent a thread is beside the others of its program, from "idle" to "time critical". All of it is as in `node_more.json`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThreadPriority(i32);
impl ThreadPriority {
    /// `THREAD_PRIORITY_NORMAL`: each thread begins with it, however urgent its maker is.
    pub const NORMAL: ThreadPriority = ThreadPriority(0);
    /// `None` if a thread can't have it. One step beyond either end counts as that end.
    ///
    /// Bare: a number, as a program says it.
    pub fn of(says: i32) -> Option<ThreadPriority> {
        /// `THREAD_PRIORITY_IDLE` and `THREAD_PRIORITY_TIME_CRITICAL`.
        const ENDS: [i32; 2] = [-15, 15];
        let [least, most] = ENDS;
        match says {
            -2..=2 | -15 | 15 => Some(ThreadPriority(says)),
            _ if wrong!(NothingIsBeyondTheEnds) => None,
            -16 => Some(ThreadPriority(least)),
            16 => Some(ThreadPriority(most)),
            _ => None,
        }
    }
    /// Bare: as a program reads it.
    pub const fn number(self) -> i32 {
        self.0
    }
}
