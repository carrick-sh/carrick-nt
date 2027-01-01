//! Our libraries, and where those of others lie. Which ones a program needs, and in which order, is in [`carrick_pe_loader::needs`].
use crate::{BadProgram, Folder};
use carrick_pe_loader::{
    VirtualAddress, names_of_ours,
    needs::{BadFiles, Files},
};

/// One of ours, which `cargo xtask programs` makes from its source.
pub(crate) struct Ours {
    pub name: &'static str,
    /// Bare: its file.
    pub file: &'static [u8],
    pub at: u64,
}
/// Each has 256 MiB for itself. One that names another comes after it.
pub(crate) const OURS: [Ours; 11] = [
    Ours {
        name: names_of_ours::NTDLL,
        file: include_bytes!("../../../programs/ntdll.dll"),
        at: 0x7ffd_1000_0000,
    },
    Ours {
        name: names_of_ours::KERNEL32,
        file: include_bytes!("../../../programs/kernel32.dll"),
        at: 0x7ffd_0000_0000,
    },
    Ours {
        name: names_of_ours::KERNELBASE,
        file: include_bytes!("../../../programs/kernelbase.dll"),
        at: 0x7ffd_3000_0000,
    },
    Ours {
        name: names_of_ours::BCRYPTPRIMITIVES,
        file: include_bytes!("../../../programs/bcryptprimitives.dll"),
        at: 0x7ffd_2000_0000,
    },
    Ours {
        name: names_of_ours::WS2_32,
        file: include_bytes!("../../../programs/ws2_32.dll"),
        at: 0x7ffd_4000_0000,
    },
    Ours {
        name: names_of_ours::USER32,
        file: include_bytes!("../../../programs/user32.dll"),
        at: 0x7ffd_5000_0000,
    },
    Ours {
        name: names_of_ours::ADVAPI32,
        file: include_bytes!("../../../programs/advapi32.dll"),
        at: 0x7ffd_6000_0000,
    },
    Ours {
        name: names_of_ours::WINMM,
        file: include_bytes!("../../../programs/winmm.dll"),
        at: 0x7ffd_7000_0000,
    },
    Ours {
        name: names_of_ours::IPHLPAPI,
        file: include_bytes!("../../../programs/iphlpapi.dll"),
        at: 0x7ffd_8000_0000,
    },
    Ours {
        name: names_of_ours::CRYPT32,
        file: include_bytes!("../../../programs/crypt32.dll"),
        at: 0x7ffd_9000_0000,
    },
    Ours {
        name: names_of_ours::DBGHELP,
        file: include_bytes!("../../../programs/dbghelp.dll"),
        at: 0x7ffd_a000_0000,
    },
];
/// The libraries of others lie here, one behind the other. There is room for more than [`Left`] lets them have.
pub(crate) const MORE_AT: VirtualAddress = VirtualAddress::new(0x7ffd_b000_0000);
/// The pages of the functions that nobody has. Behind them is room for as many as there can be imports.
pub(crate) const MISSING_AT: u64 = 0x7ffc_5000_0000;

impl Files for Folder {
    fn find(&self, folders: &[&str], name: &str) -> Option<(&str, &[u8])> {
        self.get(folders, name)
    }
}
impl From<BadFiles> for BadProgram {
    fn from(why: BadFiles) -> Self {
        match why {
            BadFiles::File(why) => why.into(),
            BadFiles::Missing { library, function } => BadProgram::Missing { library, function },
            BadFiles::NotInTheSystem { library } => BadProgram::NotInTheSystem { library },
            BadFiles::Fixed => BadProgram::Fixed,
            BadFiles::SharedData => BadProgram::SharedData,
            BadFiles::NamesTheProgram => BadProgram::NamesTheProgram,
            BadFiles::Place => BadProgram::Place,
            BadFiles::NoFile { path } => BadProgram::NoFile { path },
            BadFiles::TooMuch(of) => BadProgram::TooMuch(of),
            BadFiles::Library { name, why } => BadProgram::from(*why).of_library(&name),
        }
    }
}
#[cfg(test)]
mod tests;
