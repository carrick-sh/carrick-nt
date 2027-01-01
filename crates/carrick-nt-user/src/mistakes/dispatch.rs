//! What can go wrong in `dispatch`, and who notices.
carrick_wire::mistakes! {
    /// The program goes on, and those who want to hear of that don't.
    ContinueHandlersAreForgotten => ["carrick-conformance-nt everybody_is_asked_in_the_order_of_windows" says "asked in another order"];
    /// A program says that it can't go on after an exception, and it does.
    EveryExceptionIsOver => ["carrick-nt-user a_final_exception_stays_final" says "it went on after a final exception"];
    /// A handler out of the list says "go on" after a final exception. The program does, and isn't told of another exception.
    TheListMayNotGoOn => ["carrick-nt-user a_final_exception_stays_final" says "asked in another order"];
    /// A handler has moved the program to another place, and the frames are looked for at the old one.
    TheWayUpBeginsAtTheFault => ["carrick-nt-user the_way_up_begins_where_the_list_has_left_the_program" says "another frame was asked first"];
    /// The handler of a frame may answer 2, and it's taken for an answer that nobody knows.
    NobodyMaySayNested => ["carrick-nt-user a_frame_says_that_it_is_nested" says "after the answer 2"];
    /// The same for 3.
    NobodyMaySayCollided => ["carrick-nt-user a_frame_says_that_two_searches_met" says "after the answer 3"];
    /// The stack pointer isn't a multiple of 8, and somebody goes up from there all the same.
    AStackMayBeOdd => ["carrick-nt-user a_stack_pointer_that_is_odd_ends_the_search" says "a frame of an odd stack was asked"];
    /// There is no way up, and only those who were asked before have heard of the exception.
    NobodyHearsOfALostWay => ["carrick-nt-user a_frame_that_goes_down_ends_the_search" says "the continue handlers haven't heard"];
    /// A frame's caller may lie below it, or be the frame itself.
    AFrameMayGoDown => ["carrick-nt-user a_frame_that_goes_down_ends_the_search" says "a frame that isn't above the last one was asked"];
    /// Nobody counts the steps of a search.
    ASearchHasNoEnd => ["carrick-nt-user a_search_has_an_end" says "the search has no end"];
    /// A handler can say "go on" to a final exception each time. Each new exception is searched as if it were the first one.
    EachExceptionHasItsOwnSteps => ["carrick-nt-user a_search_has_an_end" says "the search has no end"];
    /// The first list has used up nearly all steps, and the frames after it can take as many again.
    TheFramesHaveTheirOwnSteps => ["carrick-nt-user a_search_has_an_end" says "the steps began anew"];
    /// A handler hears of an exception that happened inside itself, and nobody tells it.
    NobodySaysNested => ["carrick-conformance-nt both_passes_go_as_on_windows" says "another one while frame 2 is asked"];
    /// The same exception looks for somebody who takes it. The frame that it came out of is asked as if nothing had run there yet.
    TheSearchBeginsAHandlerAgain => ["carrick-nt-user a_search_finds_where_a_handler_was" says "it's asked as if it were new"];
    /// And the frame above it is asked as if something had.
    TheSearchGoesOnInTheMiddle => ["carrick-nt-user a_search_finds_where_a_handler_was" says "the next one has done nothing yet"];
    /// A program calls the address 0, and whoever goes up from there thinks that the thread's first function is that.
    ACallOfNothingIsTheEnd => ["carrick-nt-user a_call_of_nothing_isnt_the_end" says "the frames above it"];
    /// It comes to a frame that isn't asked in the search, and the next one is asked as if something had run there.
    ItGoesPastAFrame => ["carrick-nt-user a_search_forgets_where_a_handler_was" says "the frame between them has no handler"];
    /// The frame says that it wants to be asked once more, and is asked as if nothing had run there.
    ASecondLookBeginsItAgain => ["carrick-nt-user a_search_forgets_where_a_handler_was" says "it has asked for that itself"];
    /// The second pass can't go on, and the program ends with the first exception's code.
    ALostWayIsNoException => ["carrick-nt-user a_landing_that_isnt_there_is_refused" says "no other exception"];
    /// A filter has looked through the stack with the registers that it was shown, and the frames below hear nothing of the end.
    TheEndBeginsWhereTheFilterWas => ["carrick-nt-user a_filter_may_change_the_registers" says "not every frame has heard"];
    /// It does the same and says "go on" to a final exception. The frames below hear nothing of the one that comes instead.
    AnotherBeginsWhereTheFilterWas => ["carrick-nt-user a_filter_may_go_up_and_say_go_on" says "the frames below haven't heard"];
    /// The program was ending already when a frame raised another exception. Nobody takes that one either, and the frames hear of the end again.
    TheEndIsToldTwice => ["carrick-conformance-nt a_handler_does_more_than_listen_at_the_end" says "RaisesWhenLeft: others were asked"];
}
