//! Which widths a thread can watch. `address_waits.exe` has asked real Windows.
use carrick_nt_abi::Win32Error;
use carrick_nt_user::Width;

#[test]
fn only_some_widths_can_be_watched() {
    for len in [1, 2, 4, 8] {
        let bytes = Width::of(len).map(|its| usize::from(its.bytes()));
        assert_eq!(bytes, Ok(len), "{len} bytes");
    }
    for len in [0, 3, 5, 16, usize::MAX] {
        let refused = Err(Win32Error::INVALID_PARAMETER);
        assert_eq!(Width::of(len), refused, "{len} bytes");
    }
}
/// The CPU reads 4 bytes at a time, at multiples of 4. Wherever the value lies, exactly its own bytes count.
#[test]
fn only_its_own_bytes_count() {
    const FIRST: u64 = 0x1000;
    let memory: [u8; 16] = std::array::from_fn(|nth| 7 * nth as u8 + 1);
    let reads = |memory: [u8; 16]| {
        move |at: u64| {
            assert_eq!(at % 4, 0, "it isn't one step there");
            let from = (at - FIRST) as usize;
            let bytes = memory[from..from + 4].iter().rev();
            Some(bytes.fold(0, |all, byte| all << 8 | u32::from(*byte)))
        }
    };
    for len in [1, 2, 4, 8] {
        let width = Width::of(len).expect("a width");
        for from in 0..8 {
            let at = FIRST + from as u64;
            let its = from..from + len;
            let was = memory[its.clone()].iter().rev();
            let was = was.fold(0, |all, byte| all << 8 | u64::from(*byte));
            // Whatever is above the bytes that count means nothing.
            let was = if len == 8 {
                was
            } else {
                was | u64::MAX << (8 * len)
            };
            assert_eq!(width.is_still(at, was, reads(memory)), Some(true));
            for changed in 0..memory.len() {
                let mut other = memory;
                other[changed] ^= 0x80;
                let is_still = width.is_still(at, was, reads(other));
                let says = Some(!its.contains(&changed));
                assert_eq!(is_still, says, "{len} bytes at {from}, and byte {changed}");
            }
        }
    }
    let nowhere = |at| (at != FIRST + 4).then_some(0);
    let eight = Width::of(8).expect("a width");
    assert_eq!(
        eight.is_still(FIRST, 0, nowhere),
        None,
        "a part isn't there"
    );
}
