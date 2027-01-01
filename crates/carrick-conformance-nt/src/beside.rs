//! Whether two kernels did the same for the same program on one CPU, although the clock may have cut one of them.
//!
//! A thread keeps its CPU for 3 ms if others wait for it. On a busy host those go on while the host runs somebody else. So of two runs of one
//! kernel, one may have a cut and the other none, and a cut changes some numbers. Which ones, and how far, the ladder has found out for each of
//! these programs, and [`carrick_ladder::rounds`] says why. Its rule is used here, and none of its numbers is written down again.
//!
//! **If neither was cut, each count is the same,** but for the alarms. If one was, only what the ladder names may differ.
//!
//! A CPU may also refuse one write twice after a page has got its right back, and the kernel counts that by its own name. Which and how many, the
//! ladder says too (`old_entries`). Such a fault is the CPU's, whoever wrote the kernel.
use carrick_ladder::rounds::{
    as_if_the_parent_was_first, without_old_entries, Cut, Cuts, Did, TELLS_OF_A_RIGHT,
};
use carrick_wire::{wrong, Count};
use std::time::Duration;

/// All counts, in the order of [`Count`].
pub type Counts = [u64; Count::ALL];

/// What two processes do that take turns.
#[derive(Clone, Copy, Debug)]
pub struct TakesTurns {
    /// What a cut may change, by the ladder.
    pub cuts: Cuts,
    /// So often a right to write comes back, whoever is first.
    pub rights_back: u64,
    /// At so many pages both may meet, so there a cut decides who is first.
    pub both_write: u64,
}
/// What a program did, and how long it took. The start and the end of its machine don't count.
#[derive(Clone, Copy, Debug)]
pub struct Life {
    pub counts: Counts,
    pub took: Duration,
}

/// How long a turn is, if somebody waits for the CPU.
const SLICE: Duration = Duration::from_millis(3);
/// "It costs another one if somebody sleeps for that thread who wouldn't have, and it saves one if the thread finds something done that it
/// would have slept for", says the ladder of switches. So a cut changes sleeps by one, up or down.
const SLEEPS: Cut = Cut { less: 1, more: 1 };

impl Life {
    fn did(&self, what: Count) -> u64 {
        self.counts[what as usize]
    }
    /// So often has a thread lost its CPU without wanting to.
    pub fn cuts(&self) -> u64 {
        u64::try_from(Did::of(&self.counts, Count::Switch).cuts).unwrap_or(u64::MAX)
    }
    /// What holds for one run alone. The clock decides how many alarms and cuts there are, so nothing says an exact number.
    ///
    /// - Each alarm is for a turn, no turn has two, and the first turn needs none. The ladder asks for the same.
    /// - An alarm rings at the end of a turn. The turn that the second one after it is for has begun after that. So there are at most two in
    ///   3 ms. That notices an alarm at each turn, which is only one less than there are turns.
    /// - Whoever is cut has had 3 ms.
    /// - Each switch has one reason.
    fn is_right(&self) -> Result<(), String> {
        let (alarms, switches) = (self.did(Count::Alarm), self.did(Count::Switch));
        let slices = self.took.as_nanos() / SLICE.as_nanos() + 1;
        let (cuts, took) = (self.did(Count::SliceEnd), self.took);
        if alarms >= switches {
            return Err(format!("{alarms} alarms for {switches} turns"));
        }
        if u128::from(alarms) > 2 * slices {
            return Err(format!(
                "more alarms than the clock has time for: {alarms} in {took:?}"
            ));
        }
        if u128::from(cuts) > slices && !wrong!(CutsNeedNoTime) {
            return Err(format!(
                "more cuts than the clock has time for: {cuts} in {took:?}"
            ));
        }
        let why = [
            Count::GaveWay,
            Count::Slept,
            Count::SliceEnd,
            Count::LeftCpu,
            Count::Preempted,
        ];
        let reasons: u64 = why.map(|why| self.did(why)).iter().sum();
        if reasons != switches && !wrong!(ACutExcusesSwitches) {
            return Err(format!("{switches} switches, and {reasons} reasons"));
        }
        Ok(())
    }
    /// As if the parent had been first at each page, if a cut may have decided that.
    fn fair(&self, work: &TakesTurns) -> Result<Counts, String> {
        let (mut counts, child) =
            as_if_the_parent_was_first(&self.counts, work.rights_back, TELLS_OF_A_RIGHT);
        // The ladder gives back the flush. Every CPU would have been asked for that one too, and the ladder compares no numbers of those.
        let flushes = counts[Count::Flush as usize] - self.did(Count::Flush);
        counts[Count::FlushAsked as usize] += flushes;
        let most = self.cuts().min(work.both_write);
        if child > most && !wrong!(ACutExcusesRights) {
            return Err(format!(
                "a child was first {child} times, where that can be {most} times"
            ));
        }
        Ok(counts)
    }
}

/// Whether both did the same. If not, this says what differs, and all of both.
pub fn did_the_same(work: &TakesTurns, [one, other]: [&Life; 2]) -> Result<(), String> {
    let all = |why: String| format!("{why}\n one: {one:?}\n other: {other:?}");
    one.is_right().and(other.is_right()).map_err(all)?;
    let [one, other] = &[one, other].map(|life| {
        let mut life = *life;
        if !wrong!(ACpusOldEntryIsWork) {
            life.counts = without_old_entries(&life.counts)
        }
        life
    });
    let cut = one.cuts() + other.cuts() > 0;
    let [left, right] = if cut {
        [one.fair(work).map_err(all)?, other.fair(work).map_err(all)?]
    } else {
        [one.counts, other.counts]
    };
    for (n, (&left, &right)) in left.iter().zip(&right).enumerate() {
        let is = |what: Count| n == what as usize;
        // The rules of one run are all that these have.
        if is(Count::Alarm) || (cut && is(Count::SliceEnd)) {
            continue;
        }
        let named = work.cuts.iter().find(|(what, _)| is(*what));
        let may = if is(Count::Slept) {
            SLEEPS
        } else if let Some((_, cut)) = named {
            *cut
        } else if is(Count::Switch) && cut {
            // Where the ladder doesn't name them, their reasons are all that they have, and those are looked at one by one.
            continue;
        } else {
            Cut::CHANGES_NOTHING
        };
        let excused = [
            (Count::Slept, wrong!(ACutExcusesSleeps)),
            (Count::Flush, wrong!(ACutExcusesFlushes)),
            (Count::GaveWay, wrong!(ACutExcusesYields)),
            (Count::Fault, wrong!(ACutExcusesTheRest)),
        ];
        let excused = cut && excused.iter().any(|&(what, wrong)| wrong && is(what));
        let did = [(left, one), (right, other)].map(|(times, life)| Did {
            times: i64::try_from(times).unwrap_or(i64::MAX),
            cuts: i64::try_from(life.cuts()).unwrap_or(i64::MAX),
        });
        // One round, in which the second did nothing more than the first.
        if may.each_did(1, did, 0).is_err() && !excused {
            let [cuts, others] = did.map(|did| did.cuts);
            return Err(all(format!(
                "count {n} is {left} with {cuts} cuts, and {right} with {others}"
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use carrick_ladder::rounds::{OF_A_FORK, OF_A_YIELD};

    /// `costs fork 100 2 3 2 1`: each parent writes once more after its child has gone, and its right comes back.
    const FORK: TakesTurns = TakesTurns {
        cuts: OF_A_FORK,
        rights_back: 100,
        both_write: 100,
    };
    const YIELD: TakesTurns = TakesTurns {
        cuts: OF_A_YIELD,
        rights_back: 0,
        both_write: 1,
    };
    /// What a kernel did for that, on x86-64.
    const NOT_CUT: Life = Life {
        counts: [
            503, 0, 1007, 202, 0, 8, 4, 8, 400, 600, 1674, 1674, 3348, 3348, 101, 101, 312, 0, 200,
            0, 202, 0, 0, 0, 2, 1, 100, 0, 0, 0, 0, 400,
        ],
        took: Duration::from_millis(60),
    };
    fn with(life: Life, changes: &[(Count, i64)]) -> Life {
        let mut life = life;
        for &(what, by) in changes {
            let its = &mut life.counts[what as usize];
            *its = its.checked_add_signed(by).expect("a count")
        }
        life
    }
    /// The same kernel beside 16 busy processes: these are the ways in which it was cut.
    const CUT: [&[(Count, i64)]; 3] = [
        &[(Count::Switch, 2), (Count::Slept, 1), (Count::SliceEnd, 1)],
        &[(Count::Slept, -1), (Count::SliceEnd, 1)],
        &[
            (Count::Switch, 2),
            (Count::Slept, 1),
            (Count::SliceEnd, 1),
            (Count::Flush, -1),
            (Count::FlushAsked, -1),
            (Count::RightBack, 1),
        ],
    ];

    #[test]
    fn a_cut_changes_what_the_ladder_says() {
        for changes in CUT {
            let cut = with(NOT_CUT, changes);
            for both in [[&cut, &NOT_CUT], [&NOT_CUT, &cut], [&cut, &cut]] {
                assert_eq!(did_the_same(&FORK, both), Ok(()));
            }
        }
    }

    /// Each number that may differ, by one more than it may, and one that never may. `extra` comes to a run that was cut once.
    #[test]
    fn a_cut_excuses_nothing_else() {
        let cases: [(&str, &[(Count, i64)]); 8] = [
            ("a switch without a reason", &[(Count::Switch, 1)]),
            ("a flush", &[(Count::Flush, 1)]),
            ("a flush less, and no right for it", &[(Count::Flush, -1)]),
            (
                "a flush that nobody was asked for",
                &[(Count::FlushAsked, -1)],
            ),
            (
                "two rights for one cut",
                &[
                    (Count::Flush, -2),
                    (Count::FlushAsked, -2),
                    (Count::RightBack, 2),
                ],
            ),
            (
                "more cuts than fit in the time",
                &[(Count::SliceEnd, 30), (Count::Slept, -30)],
            ),
            ("a yield", &[(Count::GaveWay, 1), (Count::Switch, 1)]),
            ("a fault", &[(Count::Fault, 1)]),
        ];
        let cut = with(NOT_CUT, CUT[0]);
        for (what, extra) in cases {
            let wrong = with(cut, extra);
            for both in [[&wrong, &NOT_CUT], [&NOT_CUT, &wrong], [&wrong, &cut]] {
                assert!(did_the_same(&FORK, both).is_err(), "a cut excuses {what}");
            }
        }
    }

    /// The ladder doesn't name switches for a yield, so only their reasons say what a cut may change: one yield less, and one sleep.
    #[test]
    fn a_cut_changes_one_yield_and_one_sleep() {
        let yields = with(NOT_CUT, &[(Count::GaveWay, 200), (Count::Switch, 200)]);
        let yields = with(
            yields,
            &[
                (Count::Flush, 100),
                (Count::FlushAsked, 100),
                (Count::RightBack, -100),
            ],
        );
        let cut = |gave_way: i64, slept: i64| {
            let changes = [
                (Count::GaveWay, gave_way),
                (Count::Slept, slept),
                (Count::SliceEnd, 1),
                (Count::Switch, 1 + gave_way + slept),
            ];
            did_the_same(&YIELD, [&with(yields, &changes), &yields])
        };
        for (gave_way, slept) in [(0, 0), (-1, 0), (0, 1), (-1, -1)] {
            assert_eq!(cut(gave_way, slept), Ok(()));
        }
        assert!(cut(-2, 0).is_err(), "a cut takes two yields");
        for slept in [-2, 2] {
            assert!(cut(0, slept).is_err(), "a cut changes two sleeps");
        }
    }

    #[test]
    fn without_a_cut_each_number_counts() {
        for n in (0..Count::ALL).filter(|n| *n != Count::Alarm as usize) {
            let mut other = NOT_CUT;
            other.counts[n] += 1;
            let both = did_the_same(&FORK, [&NOT_CUT, &other]);
            assert!(both.is_err(), "count {n} differs without a cut");
        }
    }

    /// After a right that has come back, a CPU may refuse the write once more. Any other fault more is one.
    #[test]
    fn a_cpu_may_refuse_a_write_twice() {
        let twice = with(NOT_CUT, &[(Count::Fault, 1), (Count::StaleRefusal, 1)]);
        let same = did_the_same(&FORK, [&NOT_CUT, &twice]);
        assert_eq!(same, Ok(()), "the CPU's own old entry");
        let more = with(twice, &[(Count::Fault, 1)]);
        assert!(did_the_same(&FORK, [&NOT_CUT, &more]).is_err());
    }

    #[test]
    fn alarms_follow_the_clock() {
        assert_eq!(with(NOT_CUT, &[(Count::Alarm, 40)]).is_right(), Ok(()));
        let many = with(NOT_CUT, &[(Count::Alarm, 41)]);
        assert!(many.is_right().is_err(), "43 alarms in 60 ms");
    }
}
