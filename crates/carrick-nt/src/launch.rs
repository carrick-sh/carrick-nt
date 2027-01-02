//! What a launch consists of. The bytes that all launches of a program have are in a file of an image, and they share it. The list of the
//! program's parts is the payload, and behind it is what only this launch has.
//!
//! A payload may be only so long, whatever is in it. An image has no limit that a program could reach.
use crate::{BadProgram, Folder, folder::pack};
use carrick::LaunchSpec;
use carrick_arch::{Rights, VaRange};
use carrick_guest_nt::NT;
use carrick_nt_payload::{Image, Lie, MayLack, Part, Region, Start, Stretch};
use carrick_wire::{MOST_BYTES, wrong};
use std::{
    env,
    fs::{self, File},
    hash::{BuildHasher, RandomState},
    io::{self, BufWriter, Write},
    os::unix::fs::OpenOptionsExt,
    process,
    sync::Arc,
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
/// The parts of a program, and the bytes that go with them, one behind the other.
///
/// Bare: `bytes` are the program's own.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Parts {
    pub all: Vec<Part>,
    pub bytes: Vec<u8>,
}
impl Parts {
    /// [`BadProgram::Place`] if there is no such place among so many bytes.
    pub(crate) fn of(parts: &[Laid<'_>], lie: Lie) -> Result<Parts, BadProgram> {
        let mut into = Parts::default();
        for part in parts {
            let from = into.bytes.len() as u64;
            into.bytes.extend_from_slice(part.bytes);
            let from = if wrong!(EachPartGetsTheFirstBytes) {
                0
            } else {
                from
            };
            let bytes = Stretch::new(from, part.bytes.len() as u64).ok_or(BadProgram::Place)?;
            into.all.push(Part {
                pages: part.pages,
                rights: part.rights,
                begins: part.begins,
                bytes,
                lie,
            })
        }
        Ok(into)
    }
}
/// So long may a payload be. The kernel has no room for a longer one.
///
/// Bare: a count of bytes.
pub(crate) const MOST: usize = MOST_BYTES as usize;
/// Bare: how many bytes a payload has.
pub(crate) fn fits(len: usize) -> Result<(), BadProgram> {
    if len > MOST && !wrong!(ALongLaunchIsFoundLate) {
        return Err(BadProgram::TooLong { most: MOST });
    }
    Ok(())
}
/// The payload for a program whose parts are in a file and in `own`. [`BadProgram::Place`] if two of them have the same page, or if one is where
/// no program can be.
///
/// Bare: a list that [`Image`] knows.
pub(crate) fn list(start: Start, in_file: &[Part], own: &Parts) -> Result<Vec<u8>, BadProgram> {
    let mut all = [in_file, &own.all].concat();
    all.sort_by_key(|part| part.pages.start);
    let len = Image::len(&all, &own.bytes).ok_or(BadProgram::Place)?;
    fits(len)?;
    let mut into = vec![0; len];
    Image::write(start, &all, &own.bytes, &mut into).ok_or(BadProgram::Place)?;
    Ok(into)
}
/// The file that all launches of a program share. It has no name, and is gone with the last of them.
#[derive(Clone, Debug)]
pub(crate) struct Shared(Arc<File>);
impl Shared {
    /// Bare: the bytes of all parts, and the file that the program reads itself.
    pub(crate) fn of(
        what: (&[u8], MayLack),
        first: Option<&[u8]>,
        files: &Folder,
    ) -> Result<Shared, BadProgram> {
        let image = packed(what, first, files)?;
        Ok(Shared(image.into()))
    }
    /// Bare: what [`list`] has made.
    pub(crate) fn launch(&self, list: Vec<u8>) -> LaunchSpec {
        #[cfg_attr(
            not(carrick_planted),
            expect(unused_mut, reason = "only a mistake has another one")
        )]
        let mut image = self.0.clone();
        #[cfg(carrick_planted)]
        if wrong!(EachLaunchHasItsOwnImage) {
            image = another(&image, &[]).into()
        }
        #[cfg(carrick_planted)]
        if wrong!(TheEnvironmentLiesInTheFile) {
            image = another(&image, &list).into()
        }
        LaunchSpec {
            image: Some(image),
            ..LaunchSpec::new(NT, list)
        }
    }
}
/// A launch of a program without a file, whose parts somebody has laid out already. They come in rising order.
///
/// It's for programs of a few instructions. Whoever has a program's file wants [`Program`](crate::Program).
pub fn launch_of(start: Start, parts: &[Laid<'_>]) -> Result<LaunchSpec, BadProgram> {
    launch_with(start, parts, &Folder::default())
}
/// The same, and it finds these files on its drive.
pub fn launch_with(
    start: Start,
    parts: &[Laid<'_>],
    files: &Folder,
) -> Result<LaunchSpec, BadProgram> {
    let parts = Parts::of(parts, Lie::InTheFile)?;
    let list = list(start, &parts.all, &Parts::default())?;
    Ok(Shared::of((&parts.bytes, MayLack::default()), None, files)?.launch(list))
}
/// The same bytes in a file of their own, and these behind them.
#[cfg(carrick_planted)]
fn another(image: &File, more: &[u8]) -> File {
    use io::Seek as _;
    let mut from = image;
    let mut to = nameless().expect("room for one more");
    from.rewind().expect("a file");
    io::copy(&mut from, &mut to).expect("room for one more");
    to.write_all(more).expect("room for one more");
    to
}

/// Bare: as in [`Shared::of`].
fn packed(
    what: (&[u8], MayLack),
    first: Option<&[u8]>,
    files: &Folder,
) -> Result<File, BadProgram> {
    let mut file = nameless()?;
    let mut to = BufWriter::new(&mut file);
    let len = pack(what, first, files, &mut to)?;
    to.flush()?;
    drop(to);
    file.set_len(len)?;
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
