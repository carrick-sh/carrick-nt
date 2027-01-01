//! What can go wrong in `turns`, and who notices.
carrick_wire::mistakes! {
    /// Nobody waits for their turn, so two threads are in the program's functions at once, and the program ends in the middle of one.
    EverybodyHearsAtOnce => ["carrick-nt ends::one_thread_at_a_time_hears_as_on_windows" says "isn't as on Windows", "carrick-nt ends::a_programs_end_waits_for_a_function_as_on_windows" says "isn't as on Windows"];
    /// A thread ends with its turn. The next one gets it, hears that as an error, and gives it on only when it ends.
    ALeftTurnIsNobodys => ["carrick-nt a_thread_that_runs_has_no_turn" says "the next one never begins"];
    /// A thread has heard that it begins, and keeps its turn for as long as it runs.
    NobodyGivesATurnOn => ["carrick-nt a_thread_that_runs_has_no_turn" says "the next one never begins"];
}
