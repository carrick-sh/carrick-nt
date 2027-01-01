//! What can go wrong in `sockets`, and who notices.
carrick_wire::mistakes! {
    /// A socket is closed in the middle of its bind, and the port stays taken for ever.
    NobodyLooksForAClose => [
        "carrick-guest-nt sockets::model::a_close_in_the_middle_of_a_bind" says "a closed socket has a port",
        "carrick-guest-nt sockets::model::a_close_beside_a_listen_that_comes_to_nothing" says "a `listen` comes to nothing, and nobody has begun one",
        "carrick-guest-nt sockets::tests::a_close_while_the_port_is_taken" says "a closed socket is bound"];
    /// Two threads bind one socket, and it has two addresses. Or one connects it, and the other one makes it listen.
    NobodyHasASocketsTurn => [
        "carrick-guest-nt sockets::model::two_binds_of_one_socket" says "a socket has two addresses",
        "carrick-guest-nt sockets::model::a_listen_beside_a_connect" says "a socket that connects is something else"];
    /// A program closes one of two handles of a server, and somebody else gets the port.
    TheFirstCloseFreesAPort => [
        "carrick-guest-nt sockets::model::a_copy_keeps_the_port" says "the other handle is there",
        "carrick-nt a_port_is_taken_until_the_last_handle_goes" says "a socket with an address knows it"];
    /// A program is ended, and nobody gets its port for as long as others run.
    AnEndedProgramKeepsItsPorts => ["carrick-nt an_ended_program_has_no_port" says "a socket has gone, and still has a port"];
    /// A function that is only for sockets closes a file.
    ASocketsCloseTakesAnything => ["carrick-nt what_sockets_refuse" says "an event is closed as a socket"];
    /// A server wants its port alone and together with others, and nobody says that it can't have both.
    ASocketHasTwoWishes => ["carrick-nt what_sockets_refuse" says "and together"];
    /// A program makes sockets without end, and none of them counts.
    ASocketCountsForNobody => ["carrick-nt each_kind_of_record_has_a_limit" says "so many sockets fit"];
    /// The same for ports.
    ATakenPortCountsForNobody => ["carrick-nt a_taken_port_counts_too" says "so many bound sockets fit"];
    /// One thread binds a socket, and another one asks where it is. The socket says that it's bound, and has no address yet.
    ASocketIsBoundBeforeItHasAnAddress => ["carrick-guest-nt sockets::model::a_question_for_the_address_beside_a_bind" says "a socket with an address knows it"];
    /// A program listens, and wants a longer queue after that. Nobody hears it.
    ASecondListenChangesNothing => ["carrick-nt a_queue_has_a_length" says "a longer queue"];
    /// The last handle of a listener goes while another thread is in a call of it, and the port stays taken for as long as that takes.
    AClosedListenerIsLeft => ["carrick-guest-nt sockets::tests::a_closed_listener_has_no_port" says "a closed listener has its port"];
    /// The other side breaks off, and a program still reads what had come before.
    ABreakIsReadLater => ["carrick-nt how_a_connection_ends" says "a break while it reads"];
}
