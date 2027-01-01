//! What can go wrong in `section`, and who notices.
carrick_wire::mistakes! {
    /// A thread takes a critical section that another one has.
    TwoHaveOneSection => ["carrick-nt-user section::model::two_threads_never_have_one_section" says "two had it at once"];
    /// A thread has a critical section and wants it once more. It waits for itself, for good.
    AnOwnerWaitsForItself => ["carrick-nt-user section::model::two_threads_never_have_one_section" says "deadlock"];
    /// A thread is woken, finds the section taken, and waits again. The section still says that somebody is on the way, so nobody is ever woken again.
    WhoComesIsntForgotten => ["carrick-nt-user section::model::whoever_finds_it_taken_waits_again" says "the count isn't as at the beginning"];
    /// One thread has been woken and hasn't looked yet, and the next one that leaves takes another one off the count.
    EachLeaveWakesOne => ["carrick-nt-user section::model::whoever_finds_it_taken_waits_again" says "deadlock"];
    /// A thread has left a section, and another one has given its memory back. Then the first one writes there.
    WhoLeavesTouchesItLater => ["carrick-nt-user section::model::nobody_touches_a_section_that_is_gone" says "somebody has touched it"];
    /// A thread has entered a critical section twice and leaves once, and somebody else gets it.
    AnInnerLeaveFreesASection => ["carrick-nt-user section::model::two_threads_never_have_one_section" says "two had it at once"];
}
