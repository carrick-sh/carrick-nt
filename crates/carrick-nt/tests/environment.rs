//! The memory of the environment's lists in our `kernel32`. What a program sees of its words is in `windows.rs`.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
use carrick::How;
use carrick_conformance_nt::programs::WORDS_MEET;
use carrick_nt::{Parameters, Program};
use common::*;

/// `words_meet.exe` makes that happen in each of its 2,000 rounds: the reader copies into a page that fails once, and the program's handler sets the word
/// then. The reader goes on with the words that it began with, and no list is left behind. Then it
/// sets words of eight lengths, and each list keeps to its own block.
#[test]
fn a_word_is_set_in_the_middle_of_a_read() {
    alone(|| {
        let machine = machine(1);
        let program = Program::new(&WORDS_MEET.read()).expect("it can start");
        let output = run(
            &machine,
            program.launch(&Parameters::default()).expect("it starts"),
        );
        assert_eq!((output.end.how, output.end.code), (How::Exited, 0));
        let text = String::from_utf8(output.stdout.bytes.clone()).expect("text");
        let [read, left, kept] = text.lines().collect::<Vec<_>>()[..] else {
            panic!("three lines, and not {text}")
        };
        assert_eq!(read, "met: 2000, and read what it began with: 2000");
        let none = "a new block after 2000 rounds lies 0 bytes from the one after 1000";
        assert_eq!(left, none, "lists stay");
        let kept_to_it = "lists right before a block: 8, and it was left alone: 8";
        assert_eq!(
            kept, kept_to_it,
            "a list isn't where its block should be, or it's longer"
        );
        nothing_is_left(machine);
    })
}
