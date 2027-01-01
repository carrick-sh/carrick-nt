//! Who may have a file open beside whom ("Creating and Opening Files", `open_rules.json`, `file_rules.json`).
//!
//! **One look, both ways.** Whoever comes has to share what the others do, and each of the others has to share what the new one does. Only reading, writing and deleting count. The rule knows
//! seven counts and nothing of who the others are, so it costs the same however many there are. Where the counts lie, and that nobody comes between the look and the entry, is the kernel's.
use carrick_nt_abi::{FileRights, FileShares, NtStatus};
use carrick_wire::wrong;

/// One of the three things that somebody does with a file, and shares or not.
const EACH: [(FileRights, FileShares); 3] = [
    (
        // To run a file is to read it, for this.
        FileRights::READ.with(FileRights::EXECUTE),
        FileShares::READING,
    ),
    (
        FileRights::WRITE.with(FileRights::APPEND),
        FileShares::WRITING,
    ),
    (FileRights::DELETE, FileShares::DELETING),
];

/// What one open does with the file, and what it shares. It stays the same for as long as that is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Claim {
    does: [bool; 3],
    shares: [bool; 3],
}
impl Claim {
    /// `None` if it does nothing that counts. Then it's never refused, and stands in nobody's way.
    ///
    /// The rights are those that the handle gets, and not `MAXIMUM_ALLOWED`.
    pub fn of(rights: FileRights, shares: FileShares) -> Option<Claim> {
        let does = EACH.map(|(right, _)| {
            let right = if wrong!(ToRunItIsNotToReadIt) && right.has(FileRights::READ) {
                FileRights::READ
            } else {
                right
            };
            rights.has_one_of(right)
        });
        let shares = EACH.map(|(_, share)| shares.has(share));
        (does != [false; 3] || wrong!(WhoeverOnlyAsksCounts)).then_some(Claim { does, shares })
    }
}

impl Claim {
    /// What an open claims until it has emptied the file: it writes as well, whatever it may do afterwards. One that claims nothing by itself lets everybody do all.
    pub fn until_it_is_emptied(claim: Option<Claim>) -> Claim {
        let Claim { does, shares } = claim.unwrap_or(Claim {
            does: [false; 3],
            shares: [true; 3],
        });
        let [reads, _, deletes] = does;
        Claim {
            does: [reads, true, deletes],
            shares,
        }
    }
}

/// All who have one file open, and count.
///
/// Bare: counts of opens, for reading, writing and deleting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Openers {
    all: u32,
    does: [u32; 3],
    shares: [u32; 3],
}
impl Openers {
    /// One more, or it's refused and nothing changes.
    pub fn enters(&mut self, claim: Claim) -> Result<(), NtStatus> {
        let theirs = self.does.iter().zip(&self.shares);
        let ours = claim.does.iter().zip(&claim.shares);
        let fits = theirs.zip(ours).all(|((do_it, share_it), (does, shares))| {
            let they_let = !does || *share_it == self.all;
            let it_lets = *shares || *do_it == 0 || wrong!(OnlyTheOthersAreAsked);
            they_let && it_lets
        });
        if !fits {
            return Err(NtStatus::STATUS_SHARING_VIOLATION);
        }
        self.counts(claim, |count| count.saturating_add(1));
        Ok(())
    }
    /// Whoever empties a file as it's opened writes to it, also by a handle that may only read (`copy_rules.json`). So everybody else has to share writing.
    pub fn let_it_be_emptied(&self) -> Result<(), NtStatus> {
        let [_, writing, _] = self.shares;
        (writing == self.all || wrong!(WhoeverEmptiesAsksNobody))
            .then_some(())
            .ok_or(NtStatus::STATUS_SHARING_VIOLATION)
    }
    /// One that has entered claims less from now on, or nothing. Nobody has to be asked about that.
    pub fn claims_less(&mut self, before: Claim, then: Option<Claim>) {
        self.leaves(before);
        if let Some(then) = then {
            self.counts(then, |count| count.saturating_add(1))
        }
    }
    /// One that has entered goes.
    pub fn leaves(&mut self, claim: Claim) {
        self.counts(claim, |count| count.saturating_sub(1))
    }
    /// Nobody has it open any more who counts.
    pub fn is_empty(&self) -> bool {
        self.all == 0
    }
    fn counts(&mut self, claim: Claim, step: impl Fn(u32) -> u32) {
        self.all = step(self.all);
        let does = self.does.iter_mut().zip(claim.does);
        let shares = self.shares.iter_mut().zip(claim.shares);
        for (count, _) in does.chain(shares).filter(|(_, is_so)| *is_so) {
            *count = step(*count)
        }
    }
}
