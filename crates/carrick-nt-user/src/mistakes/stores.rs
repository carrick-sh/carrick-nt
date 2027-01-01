//! What can go wrong in `stores`, and who notices.
carrick_wire::mistakes! {
    /// A program wants a new store of certificates, and gets an empty one that nobody keeps.
    AStoreIsMadeForWhoeverAsks => ["carrick-nt-user a_store_is_empty_or_not_there" says "a new one"];
    /// A program looks for a store that nobody has, and hears that it's there.
    EveryStoreIsThere => ["carrick-nt-user a_store_is_empty_or_not_there" says "another name"];
}
