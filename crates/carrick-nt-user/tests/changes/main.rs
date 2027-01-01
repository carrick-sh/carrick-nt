//! The rules about names, deletes, times, lengths and bytes, against each line of `rename_rules.json`, `delete_rules.json`, `time_rules.json` and `write_rules.json`, the parts of `copy_rules.json` about the same things, and `folder_changes.json` about who hears of it.
//!
//! The six programs are here once more, and ask a folder on paper (`paper.rs`) instead of Windows. What they say has to be what they said there, letter by letter. So a line that Windows says and
//! nobody asks for is an error too, but for those that a test [names](But). The folder knows who is where and who has what open, and has no rule of its own: each yes and no is one of `carrick_nt_user::changes`, or of an open.
mod copies;
mod deletes;
mod paper;
mod renames;
mod times;
mod watch;
mod writes;

/// All lines of a recording, as its program has written them.
fn lines(recorded: &str) -> Vec<String> {
    let (_, from) = recorded
        .split_once("\"stdout_raw\": \"")
        .expect("it says something");
    let (its, _) = from.split_once("\",\n").expect("it ends");
    let its = its.strip_suffix("\\r\\n").unwrap_or(its);
    let lines = its.split("\\r\\n").map(|line| line.replace("\\\\", "\\"));
    lines.collect()
}
/// What a program says here.
#[derive(Default)]
struct Said(Vec<String>);
impl Said {
    fn line(&mut self, text: std::fmt::Arguments<'_>) {
        self.0.push(text.to_string())
    }
    /// `but` is what isn't compared, or not with what Windows says. The test's output names each line that nobody checks.
    fn is_what_windows_says(&self, recorded: &str, but: &But) {
        let windows = lines(recorded);
        self.is_what_these_say(&windows, but)
    }
    /// The same for a part of a recording.
    fn is_what_these_say(&self, windows: &[String], but: &But) {
        let (mut differ, mut unchecked) = (0, 0);
        let mut ours = self.0.iter();
        let mut head = "";
        for (nr, theirs) in (1..).zip(windows) {
            if !theirs.starts_with(' ') {
                head = theirs
            }
            if but.unchecked.contains(&theirs.as_str()) {
                println!("nobody checks line {nr}, `{theirs}`");
                unchecked += 1;
                continue;
            }
            let on_purpose = but.differs.iter().find(|(from, _)| from == theirs);
            differ += usize::from(on_purpose.is_some());
            let wanted = on_purpose.map_or(theirs.as_str(), |(_, to)| to);
            assert_eq!(
                ours.next().map_or("nothing more", String::as_str),
                wanted,
                "another answer than Windows' in line {nr}, `{theirs}`, below `{head}`"
            );
        }
        println!(
            "{} lines of Windows: {unchecked} unchecked, {differ} others on purpose",
            windows.len()
        );
        assert_eq!(ours.next(), None, "we say more than Windows");
        // Each of them stands there once. So nothing else can hide behind one.
        assert_eq!(
            [unchecked, differ],
            [but.unchecked.len(), but.differs.len()],
            "lines that nobody checks, and those that differ"
        );
    }
}
/// The lines of Windows that a test doesn't take word for word.
#[derive(Default)]
struct But {
    /// We say something else on purpose: the line, and ours. `docs/windows.md` has the reason.
    differs: &'static [(&'static str, &'static str)],
    /// There is no rule for them here.
    unchecked: &'static [&'static str],
}
/// As the programs write a line.
macro_rules! say {
    ($said:expr, $($text:tt)*) => { $said.line(format_args!($($text)*)) };
}
pub(crate) use say;
