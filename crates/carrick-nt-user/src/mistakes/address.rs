//! What can go wrong in `address`, and who notices.
carrick_wire::mistakes! {
    /// A thread wants to watch 8 bytes, and only the first 4 are.
    HalfOfItIsWatched => ["carrick-nt-user only_some_widths_can_be_watched" says "8 bytes"];
    /// A value of 8 bytes changes in its upper half, and whoever watches it sleeps on.
    OnlyTheFirstPartCounts => ["carrick-nt-user only_its_own_bytes_count" says "8 bytes at 0, and byte 4"];
}
