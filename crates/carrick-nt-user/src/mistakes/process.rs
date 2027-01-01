//! What can go wrong in `process`, and who notices.
carrick_wire::mistakes! {
    /// A program sets another error mode, and the one bit that has to stay goes with the others.
    EveryErrorBitGoes => ["carrick-nt-user one_bit_of_the_error_mode_stays" says "this bit stays"];
    /// A program takes out a control handler that it never added, and hears that it's done.
    AnyHandlerCanBeTakenOut => ["carrick-nt-user a_control_handler_is_taken_out_once_for_each_time_that_it_was_added" says "it isn't there"];
    /// A program that has set no flags for reports finds 0, as if it had.
    NoFlagsAreFlags => ["carrick-nt-user reports_begin_without_flags" says "nobody has set any"];
    /// The CPU can compute with longer registers, and a program uses them although nobody keeps them for it.
    NobodyKeepsThem => ["carrick-nt-user a_register_counts_if_somebody_keeps_it" says "the kernel doesn't keep it"];
    /// Microsoft's page says that a feature is there on every x86-64 CPU, and a program hears no.
    OnlyOldFeaturesCount => ["carrick-nt-user each_feature_has_its_bit" says "9 is always there"];
    /// A thread wants less of its stack kept free than before, and gets that.
    AGuaranteeShrinks => ["carrick-nt-user a_thread_keeps_what_it_was_promised" says "it was promised more"];
    /// `EncodePointer` gives back what it got.
    APointerIsntHidden => ["carrick-nt-user a_hidden_pointer_comes_back" says "anybody can see it"];
}
