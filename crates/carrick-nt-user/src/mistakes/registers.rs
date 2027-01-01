//! What can go wrong in `registers`, and who notices.
carrick_wire::mistakes! {
    /// A handler says which registers count, and all of them do.
    EveryRegisterCounts => ["carrick-nt-user only_what_a_handler_names_counts" says "rbx doesn't count"];
}
