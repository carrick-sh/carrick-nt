//! Whether several runs of a program on real Windows said the same. A line that differs once is no rule, and nobody may be held to it.
use crate::receipt::{OracleReceipt, ReceiptExecution};
use carrick_wire::wrong;
use std::{collections::BTreeMap, error::Error, fmt, num::NonZeroUsize};

/// Something that differs between runs, and in which of them it was said. The first run is 1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Differs {
    /// Such as `output, line 3`.
    pub what: String,
    pub said: BTreeMap<String, Vec<usize>>,
}

/// Why several runs make no recording.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoRule {
    /// Nothing has run.
    NoRuns,
    /// They aren't runs of one thing: another file, or another Windows.
    NotTheSame(Vec<Differs>),
    /// They are, and it did something else in some of them.
    Differs(Vec<Differs>),
}
impl fmt::Display for NoRule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let all = match self {
            NoRule::NoRuns => return f.write_str("nothing has run"),
            NoRule::NotTheSame(all) => {
                f.write_str("these aren't runs of the same program on the same Windows")?;
                all
            }
            NoRule::Differs(all) => {
                f.write_str("it doesn't do the same in each run")?;
                all
            }
        };
        for one in all {
            write!(f, "\n{}:", one.what)?;
            for (text, runs) in &one.said {
                write!(f, "\n  {text:?} in runs {runs:?}")?;
            }
        }
        Ok(())
    }
}
impl Error for NoRule {}

/// Adds what all runs say about one thing, unless that is the same.
fn compare<'a>(all: &mut Vec<Differs>, what: String, said: impl Iterator<Item = Option<&'a str>>) {
    let mut by_text = BTreeMap::<_, Vec<_>>::new();
    for (run, text) in said.enumerate() {
        let text = text.unwrap_or("(nothing)").to_string();
        by_text.entry(text).or_default().push(run + 1);
    }
    if by_text.len() > 1 {
        all.push(Differs {
            what,
            said: by_text,
        })
    }
}
fn compare_lines(
    all: &mut Vec<Differs>,
    stream: &str,
    runs: &[OracleReceipt],
    text: impl Fn(&ReceiptExecution) -> &str,
) {
    let runs: Vec<Vec<_>> = runs
        .iter()
        .map(|run| text(&run.execution).split('\n').collect())
        .collect();
    let longest = runs.iter().map(Vec::len).max().unwrap_or_default();
    for line in 0..longest {
        let said = runs.iter().map(|run| run.get(line).copied());
        compare(all, format!("{stream}, line {}", line + 1), said);
    }
}

/// Something that a run says once.
fn compare_one(
    all: &mut Vec<Differs>,
    what: &str,
    runs: &[OracleReceipt],
    of: impl Fn(&OracleReceipt) -> String,
) {
    let said: Vec<_> = runs.iter().map(of).collect();
    compare(all, what.into(), said.iter().map(|it| Some(&**it)));
}

/// What a person sees of one run: how it ended, and how long it took. If the runs don't agree, nothing else says that.
///
/// Bare: the first run is 1.
pub fn in_one_line(nth: usize, run: &OracleReceipt) -> String {
    let code = run.execution.exit_code;
    let took = run.metadata.took.first();
    let took = took.map_or("nobody knows how long".into(), ToString::to_string);
    format!("run {nth}: exit code {code} ({code:#x}), {took}")
}

/// The first of these runs, if all of them did the same, how many they were, and how long each took. Only the times may differ.
pub fn agreed(mut runs: Vec<OracleReceipt>) -> Result<OracleReceipt, NoRule> {
    let count = NonZeroUsize::new(runs.len()).ok_or(NoRule::NoRuns)?;
    if wrong!(OneRunIsEnough) {
        return Ok(runs.swap_remove(0));
    }
    let mut all = Vec::new();
    compare_one(&mut all, "the program's hash", &runs, |run| {
        run.metadata.binary_hash_sha256.clone()
    });
    compare_one(&mut all, "the machine", &runs, |run| {
        format!("{:?}", run.metadata.oracle_host)
    });
    compare_one(&mut all, "the command", &runs, |run| {
        run.execution.command.join(" ")
    });
    if !all.is_empty() {
        return Err(NoRule::NotTheSame(all));
    }

    compare_lines(&mut all, "output", &runs, |its| &its.stdout_raw);
    if !wrong!(ErrorOutputIsForgotten) {
        compare_lines(&mut all, "error output", &runs, |its| &its.stderr_raw)
    }
    compare_one(&mut all, "exit code", &runs, |run| {
        run.execution.exit_code.to_string()
    });
    compare_one(&mut all, "a failure around it", &runs, |run| {
        format!("{:?}", run.execution.infra_error)
    });
    if all.is_empty() {
        // The text has a sign in place of what is no UTF-8, so only these tell all bytes apart.
        compare_one(&mut all, "the output's bytes", &runs, |run| {
            run.execution.stdout_base64.clone()
        });
        if !wrong!(ErrorOutputIsForgotten) {
            compare_one(&mut all, "the error output's bytes", &runs, |run| {
                run.execution.stderr_base64.clone()
            })
        }
    }
    if wrong!(ASlowRunIsAnother) {
        compare_one(&mut all, "how long it took", &runs, |run| {
            format!("{:?}", run.metadata.took)
        })
    }
    if all.is_empty() {
        let took = runs.iter().flat_map(|run| run.metadata.took.clone());
        let took = took.collect();
        let mut first = runs.swap_remove(0);
        first.metadata.took = took;
        first.metadata.runs = Some(count);
        Ok(first)
    } else {
        Err(NoRule::Differs(all))
    }
}
