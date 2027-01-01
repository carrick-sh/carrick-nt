//! What can go wrong in `priority`, and who notices.
carrick_wire::mistakes! {
    /// A program names a class and another bit, and hears that there is no such class.
    OnlyOneClassAtOnce => ["carrick-nt-user a_number_is_a_class" says "two at once"];
    /// A program wants to come before everybody, and hears no. On Windows it's only more urgent than others.
    RealTimeIsRefused => ["carrick-nt-user a_number_is_a_class" says "real time without the right"];
    /// An urgent program starts another one, and that one is urgent too.
    AnUrgentProgramStartsUrgentOnes => ["carrick-nt-user only_a_patient_program_hands_its_class_on" says "as others"];
    /// A program asks for a priority one step beyond the last one, and hears no. On Windows it gets the last one.
    NothingIsBeyondTheEnds => ["carrick-nt-user a_number_is_a_threads_priority" says "one step beyond"];
}
