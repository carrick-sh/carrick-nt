//! What can go wrong in `pipe_name`, and who notices.
carrick_wire::mistakes! {
    /// `\\.\PIPE\a` is taken for another device, and nobody finds the pipe.
    APipesDeviceHasSmallLetters => ["carrick-nt-user a_pipe_has_many_names" says "in large letters"];
    /// Behind `\\?\` a `/` ends the word `pipe` as a `\` does, and somebody finds a pipe that isn't there.
    ASlashEndsAnyWord => ["carrick-nt-user a_name_is_no_pipes" says "pipe/ is no beginning"];
    /// A name is longer than our kernel takes, and nobody says so.
    APipesNameHasNoEnd => ["carrick-nt-user a_pipes_name_has_an_end" says "one letter too many"];
    /// A name has a backslash at its end, and somebody opens a pipe by it.
    APipeMayBeAFolder => ["carrick-nt-user a_name_is_no_pipes" says "a folder"];
    /// `WaitNamedPipeW` takes a name that begins with `\\?\`.
    EveryPipeCanBeWaitedFor => ["carrick-nt-user only_one_beginning_can_be_waited_for" says "Windows doesn't know it"];
}
