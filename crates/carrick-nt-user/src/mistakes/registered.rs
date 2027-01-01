//! What can go wrong in `registered`, and who notices.
carrick_wire::mistakes! {
    /// Two register the first waits of a program at the same moment, and each makes a thread.
    TwoMakeOneThread => ["carrick-nt-user registered::model::two_first_waits_make_one_thread" says "so many threads were made"];
    /// A time begins anew whenever the thread has heard of something else, so it's never over while others are busy.
    ATimeBeginsWithEachRound => ["carrick-nt-user registered::model::a_time_begins_once" says "late, and when"];
    /// An object is always there, and whoever waits beside it never hears that its time is over.
    ALateOneWaitsForTheOthers => ["carrick-nt-user registered::model::a_late_one_has_a_turn" says "it never hears that it's late"];
    /// The object was there, and has been used up. Somebody takes the wait back at that moment, and nobody hears of the object.
    ASignalIsLost => ["carrick-nt-user registered::model::a_signal_calls_or_stays" says "a signal is lost"];
    /// An object that is always there is called again and again, and nobody else is.
    TheFirstIsAlwaysFirst => ["carrick-nt-user registered::model::everybody_has_a_turn" says "in another order"];
    /// A copy is closed while the thread waits at it.
    ACopyIsClosedTooEarly => ["carrick-nt-user registered::model::whoever_waits_comes_back_after_the_function" says "it waits at a handle that is closed"];
    /// A wait is registered while the thread waits for others already, and nobody tells it.
    TheThreadHearsOfNoNewWait => ["carrick-nt-user registered::model::two_first_waits_make_one_thread" says "deadlock"];
    /// Whoever takes a wait back and wants to wait for its function doesn't.
    NobodyWaitsForTheFunction => ["carrick-nt-user registered::model::whoever_waits_comes_back_after_the_function" says "it hasn't waited"];
}
