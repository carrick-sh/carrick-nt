//! What can go wrong in `providers`, and who notices.
carrick_wire::mistakes! {
    /// A provider's mark isn't looked at, so one of events gives random bytes too.
    EveryProviderHasEverything => ["carrick-nt-user a_handle_is_only_for_its_own_calls" says "a handle without a mark"];
    /// A program asks for a provider with a place for keys, and gets one that has none.
    EveryKindProvides => ["carrick-nt-user only_one_kind_provides" says "somebody would look for keys"];
    /// A provider is given back with a flag that nobody has, and the program doesn't hear of that.
    AFlagOfTheEndIsNoError => ["carrick-nt-user only_one_kind_provides" says "a flag as it's given back"];
    /// A program says of its events what nobody can keep, and hears that it's done.
    AProviderTakesEverything => ["carrick-nt-user events_have_only_a_name" says "class 0"];
}
