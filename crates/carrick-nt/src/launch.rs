//! A program that lies ready becomes a launch: the list of its parts is the payload, and their bytes are the one file of an image.
//!
//! The payload has a limit, whatever is in it. An image has none that a program could reach.
use crate::BadProgram;
use carrick::LaunchSpec;
use carrick_arch::{PAGE, Rights, VaRange};
use carrick_guest_nt::NT;
use carrick_nt_payload::{Image, PROGRAM, Part, Region, Start, Stretch};
use carrick_wire::{
    WallTime, bytes_of,
    image::{Facts, NameNr, NodeNr, OwnerBytes, PackedHead, PackedName, PackedNode, Sizes},
    wrong,
};
use std::{
    env,
    fs::{self, File},
    hash::{BuildHasher, RandomState},
    io::{self, BufWriter, Seek, SeekFrom, Write},
    os::unix::fs::OpenOptionsExt,
    process,
};

/// A part of a program, and its own bytes.
#[derive(Clone, Copy, Debug)]
pub struct Laid<'a> {
    /// Where they are.
    pub pages: VaRange,
    /// `None`: nobody may touch them, and then there are no bytes either.
    pub rights: Option<Rights>,
    /// Which region begins here. `None`: it goes on, right behind the part before.
    pub begins: Option<Region>,
    /// They go to the front. The rest is zeros.
    ///
    /// Bare: the program's own.
    pub bytes: &'a [u8],
}
/// Both halves of a launch.
///
/// Bare: a list of parts that [`Image`] knows, and the bytes of all parts.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Ready {
    pub list: Vec<u8>,
    pub bytes: Vec<u8>,
}
impl Ready {
    /// [`BadProgram::Place`] if two of them have the same page, or if one is where no program can be.
    pub(crate) fn of(start: Start, parts: &[Laid<'_>]) -> Result<Ready, BadProgram> {
        let mut bytes = Vec::new();
        let mut list = Vec::new();
        for part in parts {
            let from = bytes.len() as u64;
            bytes.extend_from_slice(part.bytes);
            let from = if wrong!(EachPartGetsTheFirstBytes) {
                0
            } else {
                from
            };
            let len = part.bytes.len() as u64;
            let bytes = Stretch::new(from, len).ok_or(BadProgram::Place)?;
            list.push(Part {
                pages: part.pages,
                rights: part.rights,
                begins: part.begins,
                bytes,
            })
        }
        let mut into = vec![0; Image::len(&list).ok_or(BadProgram::Place)?];
        Image::write(start, &list, &mut into).ok_or(BadProgram::Place)?;
        Ok(Ready { list: into, bytes })
    }
    /// Nobody hears what it says, unless you say so.
    pub(crate) fn launch(self) -> Result<LaunchSpec, BadProgram> {
        let image = packed(&self.bytes).map_err(|why| BadProgram::NoRoom(why.kind()))?;
        Ok(LaunchSpec {
            image: Some(image.into()),
            ..LaunchSpec::new(NT, self.list)
        })
    }
}
/// A program without a file, whose parts somebody has laid out already. They come in rising order.
///
/// It's for programs of a few instructions. Whoever has a program's file wants [`Program`](crate::Program).
pub fn launch(start: Start, parts: &[Laid<'_>]) -> Result<LaunchSpec, BadProgram> {
    Ready::of(start, parts)?.launch()
}

/// An image with nothing but this file. The core knows the format, and so does the kernel's side: neither knows what a program for Windows is.
///
/// Bare: what is in the file.
fn packed(bytes: &[u8]) -> io::Result<File> {
    let file_len = bytes.len() as u64;
    let sizes = Sizes {
        nodes: 2,
        names: 1,
        text: PROGRAM.len() as u64,
        data: file_len.next_multiple_of(PAGE as u64),
    };
    let too_large = || io::Error::from(io::ErrorKind::FileTooLarge);
    let head = PackedHead::new(sizes).ok_or_else(too_large)?;
    let node = NodeNr::ROOT.next().ok_or_else(too_large)?;
    let name_len = u32::try_from(PROGRAM.len()).map_err(|_| too_large())?;
    let facts = |links| Facts {
        links,
        runnable: true,
        modified: WallTime(0),
        // Nobody asks whose it is.
        owner: OwnerBytes::of(&[0u64; 3]),
    };

    let mut file = nameless()?;
    file.set_len(head.file_len())?;
    let mut to = BufWriter::new(&mut file);
    to.write_all(bytes_of(&head))?;
    let root = PackedNode::folder(facts(2), NameNr::FIRST, 1, NodeNr::ROOT, None);
    to.write_all(bytes_of(&root))?;
    to.write_all(bytes_of(&PackedNode::file(
        facts(1),
        head.data_at(),
        file_len,
    )))?;
    to.write_all(bytes_of(&PackedName::new(head.text_at(), name_len, node)))?;
    to.write_all(PROGRAM.as_bytes())?;
    to.seek(SeekFrom::Start(head.data_at()))?;
    to.write_all(bytes)?;
    to.flush()?;
    drop(to);
    Ok(file)
}
/// It has a name for a moment, which nobody can guess, and only this user may open it.
#[expect(
    clippy::disallowed_methods,
    reason = "nobody runs this file, and for that moment no other user may open it"
)]
fn nameless() -> io::Result<File> {
    let number = RandomState::new().hash_one(process::id());
    let path = env::temp_dir().join(format!("carrick-nt-{number:016x}"));
    let mut how = File::options();
    let file = how.read(true).write(true).create_new(true).mode(0o600);
    let file = file.open(&path)?;
    fs::remove_file(&path)?;
    Ok(file)
}
