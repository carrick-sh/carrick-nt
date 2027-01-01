//! What can go wrong in `reads`, and who notices.
carrick_wire::mistakes! {
    /// A read takes its bytes before it looks at the place for them, and nobody gets those that had no place.
    AReadLooksAtNothing => ["carrick-nt a_wrong_read_takes_nothing" says "the buffer goes on where nothing is"];
    /// At the end of a pipe a read says that 0 bytes have come, and not that this is the end.
    TheEndIsEmpty => ["carrick-nt a_read_takes_what_is_there" says "the end"];
    /// A read of 0 bytes is done before anybody looks whether there are any, or whether more can come.
    NoBytesNeedNoLook => [
        "carrick-nt a_read_takes_what_is_there" says "no bytes, at the end",
        "carrick-nt a_stopped_read_goes_on_where_it_was" says "a read is over, and no byte has come",
    ];
    /// A thread that is stopped in the middle of a read ends with it.
    AStoppedReadIsOver => ["carrick-nt a_stopped_read_goes_on_where_it_was" says "a read is over, and no byte has come"];
}
