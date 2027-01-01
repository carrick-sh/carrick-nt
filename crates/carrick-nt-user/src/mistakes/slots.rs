//! What can go wrong in `slots`, and who notices.
carrick_wire::mistakes! {
    /// A slot is given out again, and a thread finds in it what it had there before.
    AnOldValueCounts => ["carrick-nt-user an_old_value_is_gone" says "an old value"];
    /// A slot that nobody has is taken back, and then the next two threads that ask get the same one.
    ASlotIsTakenBackTwice => ["carrick-nt-user a_slot_is_taken_back_once" says "nobody has it"];
}
