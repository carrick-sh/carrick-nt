//! What can go wrong in `land`, and who notices.
carrick_wire::mistakes! {
    /// Something went wrong while a frame was left. It hears that it's left once more, but not why.
    NobodySaysCollided => ["carrick-conformance-nt both_passes_go_as_on_windows" says "another one while frame 2 is unwound"];
    /// The frame where the program goes on isn't told that it's the one.
    NobodySaysWhereItLands => ["carrick-nt-user every_frame_on_the_way_is_left" says "nobody says that it's the last"];
    /// It isn't even told that something happens.
    TheLastFrameHearsNothing => ["carrick-nt-user every_frame_on_the_way_is_left" says "not every frame has heard"];
    /// An exception has come out of a part of a handler. When its frame is left again, the handler begins with its first part once more.
    AHandlerBeginsAgain => ["carrick-nt-user a_handler_goes_on_where_it_was" says "it begins again, and was ending: false"];
    /// The handler of the frame above finds how far the one below has come, and leaves out parts of its own.
    TheNextHandlerGoesOnThere => ["carrick-nt-user a_handler_goes_on_where_it_was" says "the next one begins in the middle"];
    /// An exception has arguments of its own, and the first one is taken for a function that the program calls before it goes on.
    AnyCodeCallsAFunction => ["carrick-nt-user a_record_names_who_is_called_first" says "an ordinary exception"];
    /// A record says that it has no arguments, and whatever lies there is called.
    ARecordWithoutArgumentsHasOne => ["carrick-nt-user a_record_names_who_is_called_first" says "there is no argument"];
    /// A function of the program's will say where it goes on, and until then it looks as if the program were at the unwind's target.
    ItsAlreadyWhereItGoes => ["carrick-nt-user a_record_names_who_is_called_first" says "it stays where it was"];
    /// The program was ending when the exception came out of a handler, and that handler begins with its first part once more.
    AnEndBeginsItAgain => ["carrick-nt-user a_handler_goes_on_where_it_was" says "it begins again, and was ending: true"];
    /// The program goes on in the right place, and what the frames have kept for it on the stack stays there.
    ARegisterIsLostOnTheWay => ["carrick-conformance-nt both_passes_go_as_on_windows" says "it goes on with other registers"];
    /// The same for 3 while a frame is left.
    NobodyMayMeetInTheSecondPass => ["carrick-nt-user a_frame_that_is_left_is_asked_again" says "after the answer 3"];
    /// Nobody takes an exception. The program ends, and no frame can clean up before.
    NobodyHearsOfTheEnd => ["carrick-nt-user every_frame_hears_of_the_end" says "not every frame has heard"];
    /// A program leaves all of its frames, and they hear only that they are left.
    NobodySaysThatAllAreLeft => ["carrick-nt-user a_program_may_leave_all_of_its_frames" says "nobody says that all are left"];
    /// The frame that should be the last one isn't there, and all others are left.
    TheLandingIsMissed => ["carrick-nt-user a_landing_that_isnt_there_is_refused" says "frames were left for nothing"];
    /// The frame from which a function is called before the program goes on has xmm5 to xmm14 where xmm6 to xmm15 belong.
    ALandingKeepsTheWrongVectors => ["carrick-conformance-nt a_landing_can_be_found_from_the_function_that_is_called_first" says "nobody comes to the landing"];
    /// The handler of the frame in which the program goes on has changed its registers, and the program finds the old ones.
    AChangedRegisterIsLost => ["carrick-nt-user every_frame_on_the_way_is_left" says "what its handler has changed"];
}
