//! The answers of GitHub's Windows machine, out of the log of `ask-windows`, and the recordings that they make.
//!
//! `scripts/ask_windows.ps1` prints a line for each run. That it ran often enough, and did the same each time, is decided here, with the same rule as
//! for our own machine ([`agreed`]).
use crate::{
    programs::{Recording, RECORDINGS},
    receipt::{AskedOn, OracleHostInfo, OracleReceipt},
    runs::{agreed, in_one_line},
};
use base64::{prelude::BASE64_STANDARD, Engine};
use carrick_wire::wrong;
use serde::Deserialize;
use std::{collections::BTreeMap, fs, time::Duration};

/// What a line of the log has before the answer.
const MARK: &str = "answer: ";
/// How often a program runs before it's recorded.
pub const RUNS: usize = 20;

/// One run.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Answer {
    recording: String,
    /// The first is 1.
    run: usize,
    binary_hash_sha256: String,
    captured_at_utc: String,
    oracle_host: OracleHostInfo,
    did: Did,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Did {
    exit_code: i32,
    took_ms: u64,
    stdout_base64: String,
    stderr_base64: String,
}
impl Answer {
    fn receipt(self, of: &Recording) -> Result<OracleReceipt, String> {
        let bytes = |text: &str| {
            let bytes = BASE64_STANDARD.decode(text);
            bytes.map_err(|why| format!("{}, run {}: {why}", self.recording, self.run))
        };
        let source = of.kept.source();
        let source = fs::read(&source).map_err(|why| format!("no {}: {why}", source.display()))?;
        let words = of.words.iter().copied();
        let mut its = OracleReceipt::new(
            of.kept.file.trim_end_matches(".exe"),
            "x86_64",
            self.oracle_host.clone(),
            Some(&source),
            &[],
            self.captured_at_utc.clone(),
            [of.kept.file]
                .into_iter()
                .chain(words)
                .map(Into::into)
                .collect(),
            self.did.exit_code,
            &bytes(&self.did.stdout_base64)?,
            &bytes(&self.did.stderr_base64)?,
        );
        // The machine says what it ran, and `Recording::check` compares.
        its.metadata.binary_hash_sha256 = self.binary_hash_sha256;
        its.metadata.took = vec![Duration::from_millis(self.did.took_ms).into()];
        Ok(its)
    }
}

/// A recording of each program that the log has answers of. One that isn't good stops all of them.
///
/// Bare: a log as GitHub gives it, with a job and a time before each line.
pub fn recordings(log: &str) -> Result<Vec<(&'static Recording, OracleReceipt)>, String> {
    let mut all = BTreeMap::<String, Vec<Answer>>::new();
    for line in log.lines() {
        let Some((_, answer)) = line.split_once(MARK) else {
            continue;
        };
        let answer: Answer =
            serde_json::from_str(answer).map_err(|why| format!("a line is no answer: {why}"))?;
        all.entry(answer.recording.clone())
            .or_default()
            .push(answer);
    }
    if all.is_empty() {
        return Err("there is no answer in this log".into());
    }
    let made = all.into_iter().map(|(name, answers)| {
        let of = RECORDINGS.iter().find(|one| one.name == name);
        let of = of.ok_or_else(|| format!("nobody wants a recording {name}"))?;
        let runs = answers.iter().map(|one| one.run);
        if !runs.eq(1..=RUNS) && !wrong!(ALogMayLackRuns) {
            return Err(format!("{name}: these aren't the runs 1 to {RUNS}"));
        }
        let runs = answers.into_iter().map(|one| one.receipt(of));
        let runs = runs.collect::<Result<Vec<_>, _>>()?;
        let times = runs.iter().enumerate();
        let times: Vec<_> = times.map(|(nth, run)| in_one_line(nth + 1, run)).collect();
        let its = agreed(runs).map_err(|why| format!("{name}: {why}\n  {}", times.join("\n  ")))?;
        if its.metadata.oracle_host.asked_on != AskedOn::GitHubs {
            return Err(format!("{name}: it's not from GitHub's machine"));
        }
        of.check(&its)?;
        Ok((of, its))
    });
    made.collect()
}
