//! [`Setting`] itself, taken through every order in which two CPUs can use it.
//!
//! A step is a program's call, a clock that looks at the time, an errand that is taken off its list, or the call that follows from it. While
//! one CPU has the timer, the other one's clock and errands go on, so they are tried at each place where [`Setting`] asks its clock for
//! something. The search has seen every state that can come of that, so it's complete for these few calls and times.
//!
//! The timer's place in a clock is a copy of the steps of `carrick_sync::Node`, whose README has them. That one has its own models, under
//! loom. They can't be used from outside carrick.
extern crate std;
use super::*;
use std::{collections::BTreeSet, thread, vec, vec::Vec};

type Cpu = usize;
const CPUS: [Cpu; 2] = [0, 1];
/// The last moment. A timer that is set late may be due after it, and then it never comes.
const LAST: u64 = 5;

/// As in `carrick_sync::Node`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Stage {
    Free,
    Waiting(Cpu, Ticks),
    Granted,
    Withdrawn,
    Again(Cpu, Ticks),
}
/// All but the setting.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Machine {
    now: u64,
    /// What each clock has seen last.
    clocks: [u64; 2],
    stage: Stage,
    /// On which CPU's list its errand is.
    listed: Option<Cpu>,
    /// Which CPU has taken a result off its list, and is about to call.
    calls: [bool; 2],
}
#[derive(Clone, Copy, Debug)]
enum Step {
    TimePasses,
    Looks(Cpu),
    TakesOff(Cpu),
}
impl Machine {
    /// What can happen beside a CPU that has the timer.
    fn steps(&self, but: Option<Cpu>) -> Vec<Step> {
        let mut all = vec![];
        if self.now < LAST {
            all.push(Step::TimePasses)
        }
        for cpu in CPUS {
            if but == Some(cpu) || self.calls[cpu] {
                continue;
            }
            if self.clocks[cpu] < self.now {
                all.push(Step::Looks(cpu))
            }
            if self.listed == Some(cpu) {
                all.push(Step::TakesOff(cpu))
            }
        }
        all
    }
    fn does(&mut self, step: Step) {
        match step {
            Step::TimePasses => self.now += 1,
            Step::Looks(cpu) => {
                self.clocks[cpu] = self.now;
                if let Stage::Waiting(clock, at) | Stage::Again(clock, at) = self.stage
                    && clock == cpu
                    && at.0 <= self.now
                {
                    self.grant(cpu)
                }
            }
            Step::TakesOff(cpu) => {
                self.listed = None;
                self.stage = match self.stage {
                    Stage::Granted => {
                        self.calls[cpu] = true;
                        Stage::Free
                    }
                    Stage::Withdrawn => Stage::Free,
                    Stage::Again(clock, at) => Stage::Waiting(clock, at),
                    Stage::Free | Stage::Waiting(..) => panic!("an errand that wasn't listed"),
                }
            }
        }
    }
    fn grant(&mut self, cpu: Cpu) {
        self.stage = Stage::Granted;
        self.listed.get_or_insert(cpu);
    }
}
/// One CPU has the timer. `script` says what happens beside it at each place where something can.
struct Beside<'a> {
    machine: &'a mut Machine,
    cpu: Cpu,
    script: &'a mut Script,
}
impl Beside<'_> {
    fn others(&mut self) {
        loop {
            let steps = self.machine.steps(Some(self.cpu));
            match self.script.chooses(steps.len() + 1) {
                0 => return,
                nth => self.machine.does(steps[nth - 1]),
            }
        }
    }
}
impl Place for Beside<'_> {
    type Clock = Cpu;
    fn here(&self) -> Cpu {
        self.cpu
    }
    fn joins(&mut self, here: Cpu, at: Ticks) {
        self.others();
        let machine = &mut *self.machine;
        machine.stage = match machine.stage {
            Stage::Free => Stage::Waiting(here, at),
            Stage::Withdrawn => Stage::Again(here, at),
            Stage::Waiting(..) | Stage::Granted | Stage::Again(..) => {
                panic!("a node was enrolled twice")
            }
        };
        if at.0 <= machine.clocks[here] {
            machine.grant(here)
        }
        self.others()
    }
    fn leaves(&mut self, clock: Cpu) {
        self.others();
        let machine = &mut *self.machine;
        machine.stage = match machine.stage {
            Stage::Waiting(its, _) | Stage::Again(its, _) if its != clock => {
                panic!("it waits in another clock")
            }
            Stage::Waiting(..) | Stage::Free => Stage::Free,
            Stage::Again(..) | Stage::Granted | Stage::Withdrawn => Stage::Withdrawn,
        };
        self.others()
    }
}
/// Which way to go at each choice. It goes through all of them, one after the other.
#[derive(Default)]
struct Script {
    /// What was chosen, and out of how many.
    ways: Vec<(usize, usize)>,
    at: usize,
}
impl Script {
    fn chooses(&mut self, of: usize) -> usize {
        if self.at == self.ways.len() {
            self.ways.push((0, of))
        }
        let (way, _) = self.ways[self.at];
        self.at += 1;
        way
    }
    /// The next one, or `None` after the last.
    fn next(mut self) -> Option<Script> {
        self.at = 0;
        while let Some((way, of)) = self.ways.pop() {
            if way + 1 < of {
                self.ways.push((way + 1, of));
                return Some(self);
            }
        }
        None
    }
}

/// What a program does with its timer.
#[derive(Clone, Copy, Debug)]
enum Calls {
    /// It comes so much later than now, and then every so often.
    Sets(u64, u64),
    Stops,
}
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct State {
    machine: Machine,
    set: Setting<Cpu>,
    /// How many of the calls are over.
    made: usize,
    /// How often its time has come since the last of them.
    came: u32,
    /// The first time that it is set for.
    first: u64,
}
impl State {
    /// One call of the program's, on this CPU.
    fn calls(&mut self, calls: Calls, cpu: Cpu, script: &mut Script) {
        let due = match calls {
            Calls::Stops => None,
            Calls::Sets(after, every) => {
                let at = Ticks(self.machine.now + after);
                let every = NonZeroU64::new(every);
                Some(Due { at, every })
            }
        };
        (self.made, self.came) = (self.made + 1, 0);
        self.first = due.map_or(0, |due| due.at.0);
        let machine = &mut self.machine;
        self.set.sets(
            &mut Beside {
                machine,
                cpu,
                script,
            },
            due,
        )
    }
    /// The clock's call, on this CPU.
    fn is_called(&mut self, cpu: Cpu, script: &mut Script) {
        self.machine.calls[cpu] = false;
        let was = self.set.next;
        let now = Ticks(self.machine.now);
        let machine = &mut self.machine;
        if self.set.has_come(
            &mut Beside {
                machine,
                cpu,
                script,
            },
            now,
        ) {
            let was = was.expect("it comes, and nobody has set it");
            assert!(was.at <= now, "it comes too early");
            self.came += 1;
            if let Some(due) = self.set.next {
                assert!(due.at > now, "a time that it has missed comes");
                assert_eq!(
                    Some((due.at.0 - self.first) % was.every.unwrap().get()),
                    Some(0)
                );
            }
        }
    }
    /// Nothing can happen any more.
    fn ends(&self, calls: &[Calls]) {
        let left = self.set.next;
        assert!(left.is_none_or(|due| due.at.0 > LAST), "it was overlooked");
        match calls.last() {
            Some(Calls::Sets(..)) if self.first > LAST => assert_eq!(self.came, 0, "it's early"),
            Some(Calls::Sets(_, 0)) => assert_eq!(self.came, 1, "how often it came"),
            Some(Calls::Sets(..)) => assert!(self.came > 0, "it never came"),
            Some(Calls::Stops) | None => assert_eq!(self.came, 0, "it came all the same"),
        }
        let is_in_a_clock = matches!(self.machine.stage, Stage::Waiting(..));
        assert_eq!(is_in_a_clock, left.is_some(), "is it in a clock");
    }
}
/// Every order of these calls, each on either CPU, and of all that happens beside them. Gives back every state that there was.
fn every_order(calls: &[Calls]) -> BTreeSet<State> {
    let machine = Machine {
        now: 0,
        clocks: [0; 2],
        stage: Stage::Free,
        listed: None,
        calls: [false; 2],
    };
    let begin = State {
        machine,
        set: Setting::NOT_SET,
        made: 0,
        came: 0,
        first: 0,
    };
    let (mut seen, mut left) = (BTreeSet::from([begin.clone()]), vec![begin]);
    while let Some(state) = left.pop() {
        let mut next = vec![];
        for step in state.machine.steps(None) {
            let mut then = state.clone();
            then.machine.does(step);
            next.push(then)
        }
        let mut each_way = |does: &dyn Fn(&mut State, &mut Script)| {
            let mut script = Some(Script::default());
            while let Some(mut this) = script {
                let mut then = state.clone();
                does(&mut then, &mut this);
                next.push(then);
                script = this.next()
            }
        };
        for cpu in CPUS {
            if state.machine.calls[cpu] {
                each_way(&|then, script| then.is_called(cpu, script))
            } else if let Some(&one) = calls.get(state.made) {
                each_way(&|then, script| then.calls(one, cpu, script))
            }
        }
        if next.is_empty() {
            state.ends(calls)
        }
        for then in next {
            if seen.insert(then.clone()) {
                left.push(then)
            }
        }
    }
    seen
}

#[test]
fn every_order_of_two_cpus() {
    use Calls::{Sets, Stops};
    let lists = [
        &[Sets(2, 0)][..],
        &[Sets(1, 1)],
        &[Sets(1, 2), Stops],
        &[Sets(1, 0), Sets(1, 0)],
        // Set again for this very moment, while a call for the time before is on its way.
        &[Sets(1, 1), Sets(0, 1)],
        &[Sets(1, 1), Sets(0, 0)],
        // The call for the time before counts for the new one, which is the only one. So the timer has to leave its clock here too, and
        // isn't in it any more as it's set once more.
        &[Sets(1, 1), Sets(0, 0), Sets(1, 0)],
        &[Sets(1, 0), Stops, Sets(1, 2)],
        // Stopped while the clock still has the errand of the first time, and the second time has come after it.
        &[Sets(0, 0), Sets(1, 0), Stops],
    ];
    let seen: Vec<_> = thread::scope(|s| {
        let searches = lists.map(|calls| s.spawn(move || every_order(calls)));
        let seen = searches.into_iter().map(|search| search.join());
        seen.map(|its| its.expect("a search has failed")).collect()
    });
    let has_seen = |what: fn(&Machine) -> bool| seen.iter().flatten().any(|its| what(&its.machine));
    assert!(
        has_seen(|its| matches!(its.stage, Stage::Again(..))),
        "never is it in a clock while the errand of the time before is still listed"
    );
    assert!(
        has_seen(|its| its.calls == [true; 2]),
        "never do both CPUs call at once"
    );
}
