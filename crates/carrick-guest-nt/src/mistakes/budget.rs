//! What can go wrong in `budget`, and who notices.
carrick_wire::mistakes! {
    /// A record has gone, and its container has no more room than before.
    ARecordCountsForEver => ["carrick-guest-nt budget::tests::a_count_is_exact" says "one has gone", "carrick-nt a_killed_container_gives_everything_back" says "records have gone, and still count"];
}
