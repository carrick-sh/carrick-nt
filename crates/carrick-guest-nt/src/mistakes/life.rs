//! What can go wrong in `life`, and who notices.
carrick_wire::mistakes! {
    /// A program has ended, and its times change with those of whoever asks.
    AnEndedProgramRunsOn => ["carrick-guest-nt life::tests::a_programs_times_stay_after_its_end" says "it's over"];
    /// What the kernel has done for a program is told as the program's own work.
    TheKernelsTimeIsThePrograms => ["carrick-guest-nt life::tests::a_programs_times_stay_after_its_end" says "while it runs"];
    /// A program is over, and its object still has it. So whoever ends it once more hears that this worked.
    AProgramKeepsItself => ["carrick-nt a_program_starts_and_ends_another" says "it's ended twice"];
    /// Somebody has told how long a thread has had a CPU while it counted for the last time, and its last number is smaller.
    AnEndTakesTimeBack => ["carrick-guest-nt life::tests::a_thread_never_loses_time_that_was_told" says "nothing is taken back"];
    /// A thread has ended, and nobody can say when.
    AnEndedThreadStillRuns => ["carrick-nt a_threads_times_are_its_own" says "it has ended"];
}
