//! What a program says to limit its jobs.
//!
//! Citations:
//! - Microsoft Learn: JOBOBJECT_EXTENDED_LIMIT_INFORMATION structure
//! - Microsoft Learn: JOBOBJECT_BASIC_LIMIT_INFORMATION structure
//! - Microsoft Learn: SetInformationJobObject function
use carrick_wire::record;

record! {
    /// `LimitFlags`: which limits a job has.
    ///
    /// Bare: bits, as Windows' pages have them.
    pub struct JobLimits(u32);
}
record! {
    /// `JOBOBJECT_EXTENDED_LIMIT_INFORMATION`. Only `flags` counts for us, because we have no limit that needs a number.
    ///
    /// Bare: numbers for programs, as the page has them.
    pub struct ExtendedLimits {
        pub times: [u64; 2],
        pub flags: u32,
        pub unused: u32,
        pub others: [u64; 15],
    }
}
const _: () = assert!(size_of::<ExtendedLimits>() == 144);
impl ExtendedLimits {
    /// These, and no number.
    pub const fn with(limits: JobLimits) -> ExtendedLimits {
        ExtendedLimits {
            times: [0; 2],
            flags: limits.0,
            unused: 0,
            others: [0; 15],
        }
    }
}
impl JobLimits {
    pub const NONE: JobLimits = JobLimits(0);
    /// `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`: with the job's last handle all of its programs end.
    pub const ENDS_ALL: JobLimits = JobLimits(0x2000);
    /// `JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK`: what a program of the job starts isn't in it.
    pub const CHILDREN_LEAVE: JobLimits = JobLimits(0x1000);
    /// `JOB_OBJECT_LIMIT_BREAKAWAY_OK`: a program may ask for that as it starts another one.
    pub const MAY_LEAVE: JobLimits = JobLimits(0x800);
    /// `JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION`: no window tells anybody that a program has failed.
    pub const DIES_QUIETLY: JobLimits = JobLimits(0x400);
    /// All bits that the page names.
    const KNOWN: u32 = 0x7fff;
    /// `None` if a bit has no meaning.
    ///
    /// Bare: as a program says it.
    pub const fn of(flags: u32) -> Option<JobLimits> {
        if flags & !Self::KNOWN == 0 {
            Some(JobLimits(flags))
        } else {
            None
        }
    }
    /// Whether each of them does what the page says.
    pub const fn are_built(self) -> bool {
        let built =
            Self::ENDS_ALL.0 | Self::CHILDREN_LEAVE.0 | Self::MAY_LEAVE.0 | Self::DIES_QUIETLY.0;
        self.0 & !built == 0
    }
    pub const fn has(self, one: JobLimits) -> bool {
        self.0 & one.0 != 0
    }
    /// Bare: for a register.
    pub const fn as_u32(self) -> u32 {
        self.0
    }
}
#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    #[test]
    fn a_limit_is_built_or_known_or_neither() {
        let libuv = JobLimits::of(0x3c00).expect("the four that libuv has");
        assert!(libuv.are_built() && libuv.has(JobLimits::ENDS_ALL));
        assert!(JobLimits::NONE.are_built() && !JobLimits::NONE.has(JobLimits::ENDS_ALL));
        // `JOB_OBJECT_LIMIT_ACTIVE_PROCESS`.
        assert!(!JobLimits::of(0x2008).expect("known").are_built());
        assert_eq!(JobLimits::of(0x8000), None);
    }
}
