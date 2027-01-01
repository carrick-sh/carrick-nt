//! What can go wrong in `pipe_calls`, and who notices.
carrick_wire::mistakes! {
    /// A server's handle may only read and write, and a program that looks at its rights finds others than on Windows.
    AServerHasOnlyItsDirection => ["carrick-nt-user a_handle_has_the_rights_that_windows_gives" says "a server that does both"];
    /// `GENERIC_READ` stays the one bit that it is, and nobody can read with the handle.
    AGenericRightIsNone => ["carrick-nt-user a_handle_has_the_rights_that_windows_gives" says "`net`"];
    /// A program wants a pipe of messages, and gets one of bytes without a word.
    APipeOfMessagesIsOneOfBytes => ["carrick-nt-user a_pipe_is_one_of_bytes_that_waits" says "messages"];
    /// A pipe has no time of its own, and whoever waits as long as it says doesn't wait at all.
    NobodyWaitsForANameByItself => ["carrick-nt-user a_pipe_is_one_of_bytes_that_waits" says "the page says so"];
    /// A server that only writes may ask for its pipe's state too, and a program that looks at its rights finds others than on Windows.
    AServerMayAlwaysAsk => ["carrick-nt-user a_handle_has_the_rights_that_windows_gives" says "a server that writes"];
}
