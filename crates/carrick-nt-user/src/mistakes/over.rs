//! What can go wrong in `over`, and who notices.
carrick_wire::mistakes! {
    /// A program asks how a read went, and looks at the count before it looks whether the read is over.
    TheCountIsReadFirst => ["carrick-nt-user over::model::a_status_brings_its_count" says "the count is an old one"];
    /// It looks at them in their order, and nothing keeps a CPU from doing it the other way round.
    TheCountIsntBehindItsStatus => ["carrick-nt-user over::model::a_status_brings_its_count" says "the count is an old one"];
}
