//! What can go wrong in `socket_rules`, and who notices.
carrick_wire::mistakes! {
    /// Two sockets are bound to the same address and port.
    TwoHaveOneAddress => ["carrick-nt-user meets::sockets_meet_as_on_windows" says "the first is bound to 127.0.0.1"];
    /// Somebody has one address, and so nobody can have the same port for all of them.
    AllAddressesAreEachOfThem => ["carrick-nt-user meets::sockets_meet_as_on_windows" says "the first is bound to 127.0.0.1"];
    /// A socket that has an address is bound to another one.
    ASocketMoves => ["carrick-nt-user meets::sockets_meet_as_on_windows" says "one socket is bound a second time"];
    /// A socket without an address connects.
    AConnectNeedsNoAddress => ["carrick-nt-user meets::sockets_meet_as_on_windows" says "a socket without an address connects"];
    /// An accept goes on at a socket that doesn't listen.
    EverySocketAccepts => ["carrick-nt-user meets::sockets_meet_as_on_windows" says "an accept at a socket without an address"];
    /// An accept gets a socket that has a connection, and goes on.
    AnAcceptTakesAnySocket => ["carrick-nt-user meets::sockets_meet_as_on_windows" says "an accept with a connected socket"];
    /// An accepted socket says its address before the program has named the listener.
    AnAcceptKnowsItsAddress => ["carrick-nt-user meets::sockets_meet_as_on_windows" says "the accepted one: its own address -1"];
    /// A socket that has come there says who the other one is before the program has asked for that.
    AConnectNeedsNoUpdate => ["carrick-nt-user meets::sockets_meet_as_on_windows" says "the one that came: its own address"];
    /// A program wants the longest queue there is, and it has no end.
    AQueueHasNoEnd => ["carrick-nt-user meets::sockets_meet_as_on_windows" says "a queue for 511"];
    /// As many stand in a queue as can, and one more has a connection.
    AFullQueueHasRoom => ["carrick-nt-user meets::sockets_meet_as_on_windows" says "the queue has no end"];
    /// The other side breaks off, and a send says so with the status of a read.
    ABreakIsTheSameForAll => ["carrick-nt-user bytes::a_connection_goes_as_on_windows" says "0xc000013c"];
    /// A socket goes, and what goes on there says that somebody has cancelled it.
    ACloseIsACancel => ["carrick-nt-user bytes::a_connection_goes_as_on_windows" says "0xc0000241"];
    /// A thread ends, and its read goes on at a socket without a port.
    AThreadLeavesItsReads => ["carrick-nt-user bytes::a_connection_goes_as_on_windows" says "the socket has a port: false"];
    /// A socket goes while something waits there, and the other side hears only of the end.
    ACloseWaitsForNobody => ["carrick-nt-user bytes::a_connection_goes_as_on_windows" says "then error 10054"];
    /// A socket goes with bytes that nobody has read, and the other side never learns it.
    UnreadBytesAreNoBreak => ["carrick-nt-user bytes::a_connection_goes_as_on_windows" says "the read: told true, 0 error 10054"];
    /// A listener has gone and its connections haven't, and nobody can have its port.
    AConnectionKeepsThePort => ["carrick-nt-user meets::sockets_meet_as_on_windows" says "a new socket for the same port: true"];
    /// A program ends with an open socket at which nothing waits, and the other side takes that for a close.
    AProgramsEndIsAClose => ["carrick-nt-user bytes::ends::sockets_end_as_on_windows" says "in `nothing of a child waits, and nothing is unread`"];
    /// A read of 0 bytes waits as its socket goes, and ends with the status of one that has room.
    AReadOfNothingIsARead => ["carrick-nt-user bytes::ends::sockets_end_as_on_windows" says "the read of 0 bytes: told true, 0 error 10038 count 777, status 0xc0000241"];
    /// A program wants to share an address that somebody has, and hears the same as one that doesn't.
    AWishHearsTheSame => ["carrick-nt-user bytes::ends::sockets_end_as_on_windows" says "a second one, with `SO_REUSEADDR`: bound 10048"];
    /// A socket is closed, and nobody can have its port.
    AClosedPortStaysTaken => ["carrick-nt-user bytes::ends::sockets_end_as_on_windows" says "its own port, without a wish: bound 10048"];
    /// A connect is cancelled, and the socket has lost its address, so it can't connect again.
    ACancelledConnectTakesTheAddress => ["carrick-nt-user bytes::ends::sockets_end_as_on_windows" says "the same socket once more, and nobody listens: 0 error 10022"];
    /// A program sends to one that has closed, and our rules say that it can go on. The core says that it can't.
    ABrokenEndIsOnlyTheEnd => ["carrick-nt how_a_connection_ends" says "nothing can be sent, and nobody says why"];
    /// The other side breaks off, and what it had sent can still be read.
    ABreakLeavesTheBytes => ["carrick-nt-user bytes::a_connection_goes_as_on_windows" says "5 bytes come, and nobody reads"];
    /// The other side has closed, and every send there goes well.
    NobodyMissesABrokenEnd => ["carrick-nt-user bytes::a_connection_goes_as_on_windows" says "the next send: 0 error 10053"];
    /// A side has shut its sending, and sends.
    WhoHasShutCanSend => ["carrick-nt-user bytes::a_connection_goes_as_on_windows" says "the one that shut it sends"];
    /// A side has shut its receiving, and the other one never learns that nobody reads.
    BytesForNobodyStay => ["carrick-nt-user bytes::a_connection_goes_as_on_windows" says "the other side reads: 0 error 10054"];
    /// The other side shuts its sending, and a read that waits goes on waiting.
    AnEndWakesNobody => ["carrick-nt-user bytes::a_connection_goes_as_on_windows" says "the read: told true, 1 error 0 count 0"];
}
