//! The rules for sockets against what Windows has said (`socket_meets.json`, `socket_bytes.json`, `socket_ends.json`), line by line and in its order. A line that isn't the same here, or that isn't about these
//! rules, is named with its reason. One in neither place is an error, and so is a name that nothing needs any more.
mod bytes;
mod meets;

/// A line and those below it that don't begin at the left.
type Part = Vec<String>;
/// The whole recording, and how far it has been played.
struct Recording {
    parts: std::vec::IntoIter<Part>,
    lines: usize,
    others: usize,
}
impl Recording {
    fn new(receipt: &str) -> Recording {
        let (_, from) = receipt
            .split_once("\"stdout_raw\": \"")
            .expect("it says something");
        let (its, _) = from.split_once("\",\n").expect("it ends");
        let mut parts: Vec<Part> = Vec::new();
        for line in its.split("\\r\\n").filter(|line| !line.is_empty()) {
            match parts.last_mut() {
                Some(part) if line.starts_with(' ') => part.push(line.to_owned()),
                _ => parts.push(vec![line.to_owned()]),
            }
        }
        Recording {
            parts: parts.into_iter(),
            lines: 0,
            others: 0,
        }
    }
    /// The next part has these lines and no other ones, but for `others`: how each of them begins on Windows, and why it isn't ours. One can name several lines.
    fn says(&mut self, others: &[(&str, &str)], ours: &[String]) {
        let theirs = self.parts.next().expect("there is one more part");
        let mut needed = vec![false; others.len()];
        let mut ours = ours.iter().peekable();
        for line in &theirs {
            let begins = |(begins, _): &(&str, &str)| line.trim().starts_with(begins);
            if let Some(nth) = others.iter().position(begins) {
                needed[nth] = true;
                // If ours has an answer to the same question, it's another one.
                let question = line.split_once(": ").map(|(question, _)| question);
                let same = |our: &&String| our.split_once(": ").map(|(its, _)| its) == question;
                if question.is_some()
                    && let Some(our) = ours.next_if(same)
                {
                    assert_ne!(
                        our,
                        line,
                        "`{begins}` is as on Windows after all",
                        begins = others[nth].0
                    )
                }
                self.others += 1;
                continue;
            }
            let our = ours.next().map_or("nothing", String::as_str);
            assert_eq!(our, line, "in `{}` a line isn't as on Windows", theirs[0]);
            self.lines += 1
        }
        assert_eq!(ours.next(), None, "`{}` says less", theirs[0]);
        for ((begins, why), needed) in others.iter().zip(needed) {
            assert!(
                needed,
                "in `{}` nothing is `{begins}`, which {why}",
                theirs[0]
            )
        }
    }
    /// So many parts aren't about these rules. Each has to begin like this.
    fn leaves_out(&mut self, heads: &[&str], why: &str) {
        for head in heads {
            let theirs = self.parts.next().expect("there is one more part");
            assert!(
                theirs[0].starts_with(head),
                "`{}` isn't `{head}`, which {why}",
                theirs[0]
            );
            self.others += theirs.len()
        }
    }
    fn ends(mut self) {
        assert_eq!(self.parts.next(), None, "nobody plays this part");
        let (lines, others) = (self.lines, self.others);
        assert!(lines > others, "only {lines} lines, and {others} others")
    }
}
