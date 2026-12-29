//! Functions that nobody has, in a program that has been started all the same.
use carrick_nt_abi::{MissingFunctions, NtStatus, exception::ExceptionRecord};
use carrick_wire::wrong;

/// "ExceptionInformation": the second word of an access violation is the address that nobody may touch. The first says how it was touched.
const PAGE: u64 = 4096;

/// Which of them the program has just touched, if this exception comes from that. It's the same whether it has called, read or written there.
///
/// Bare: a place in the list.
pub fn touches(record: &ExceptionRecord, missing: &MissingFunctions) -> Option<u64> {
    let [how, at, ..] = record.arguments;
    let is_one = record.code == NtStatus::STATUS_ACCESS_VIOLATION.as_u32() && record.count >= 2;
    if !is_one || (wrong!(OnlyACallTouchesIt) && how != 8) {
        return None;
    }
    let nth = at.checked_sub(missing.pages.as_u64())? / PAGE;
    let is_there = nth < missing.count || wrong!(EverythingAboveIsMissing);
    is_there.then_some(nth)
}
