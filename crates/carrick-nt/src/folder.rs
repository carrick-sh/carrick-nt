//! Files that go along with a program. It finds them on its drive `C:`, and can only read them. Beside them there can be one folder in memory, in which it makes its own.
use crate::BadProgram;
use carrick_arch::PAGE;
use carrick_nt_payload::{DRIVE, FIRST, IN_MEMORY, Kept, MayLack, PROGRAM, Room};
use carrick_nt_user::{LONGEST_PATH, Spot, WholePath, is_a_name, large_name, names_no_folder};
use carrick_wire::{
    WallTime, bytes_of,
    image::{Facts, Name, NameNr, NodeNr, PackedHead, PackedName, PackedNode, Sizes},
    wrong,
};
use std::{
    collections::{BTreeMap, VecDeque},
    error::Error,
    fmt,
    io::{Seek, SeekFrom, Write},
    ptr,
};

/// A folder and all that is in it: what a program finds in `C:\`.
///
/// ```
/// use carrick_nt::Folder;
/// let mut files = Folder::default();
/// files.file("testdata/hello.txt", b"hello".as_slice())?;
/// files.folder("testdata/empty")?;
/// // For Windows this is the same name, and a folder can have it only once.
/// assert!(files.file("TestData/Hello.TXT", b"".as_slice()).is_err());
/// # Ok::<(), carrick_nt::BadPath>(())
/// ```
#[derive(Clone, Default)]
pub struct Folder {
    /// Each under its name in large letters, so nobody is there twice.
    all: BTreeMap<Vec<u16>, (String, Entry)>,
}
#[derive(Clone)]
enum Entry {
    File(Vec<u8>),
    Folder(Folder),
    /// It begins empty, and has room for so many files and folders.
    InMemory(Room),
}
/// Why a file can't be in a folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BadPath {
    /// Nothing can be called so on Windows, or it's longer than 255 bytes of UTF-8.
    Name(String),
    /// There is something with this name already. The size of its letters makes no difference.
    Twice(String),
    /// Something should be in there, and it's a file.
    NoFolder(String),
    /// Something should be in there, and it's the folder in memory. That begins empty.
    BeginsEmpty(String),
    /// More than 256 folders would be inside each other.
    TooDeep,
}
impl fmt::Display for BadPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BadPath::Name(name) => write!(f, "no file for Windows can be called {name:?}"),
            BadPath::Twice(name) => write!(f, "two files are called {name:?}, as Windows sees it"),
            BadPath::NoFolder(name) => write!(f, "{name:?} is a file, and no folder"),
            BadPath::BeginsEmpty(name) => write!(f, "{name:?} is in memory, and begins empty"),
            BadPath::TooDeep => write!(f, "only {DEEPEST} folders can be inside each other"),
        }
    }
}
impl Error for BadPath {}
/// So many folders can be inside each other. Whoever copies or drops them goes into each from the one above it, and a thread's stack has an end.
/// A path as long as most programs can use has room for half as many.
const DEEPEST: usize = 256;
/// The names, and nothing of what is in the files.
impl fmt::Debug for Folder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let all = self.all.values().map(|(name, what)| match what {
            Entry::File(_) | Entry::InMemory(_) => (name, None),
            Entry::Folder(its) => (name, Some(its)),
        });
        f.debug_map().entries(all).finish()
    }
}
impl Folder {
    /// One more file. Folders on the way to it are made too. A slash or a backslash is between two names.
    ///
    /// Bare: what is in the file.
    pub fn file(&mut self, path: &str, bytes: impl Into<Vec<u8>>) -> Result<(), BadPath> {
        let (above, name) = match path.rsplit_once(['/', '\\']) {
            Some((above, name)) => (self.goes(above)?, name),
            None => (self, path),
        };
        let key = key(name)?;
        if above.all.contains_key(&key) && !wrong!(TwoFilesHaveOneName) {
            return Err(BadPath::Twice(name.into()));
        }
        let what = Entry::File(bytes.into());
        above.all.insert(key, (name.into(), what));
        Ok(())
    }
    /// A folder, if it isn't there yet.
    pub fn folder(&mut self, path: &str) -> Result<(), BadPath> {
        self.goes(path).map(drop)
    }
    /// **The folder `C:\t` is in memory, and the program can make files and folders in it.** Call this on the folder that the program finds as `C:\`.
    ///
    /// It begins empty for each launch. The programs that this one starts find the same folder, and nobody else does. It's gone with the last of them. `room` says how many files and folders
    /// can be in it and how many bytes, and whoever wants more hears that the disk is full. All of it counts as the program's memory too, with the names and what the kernel keeps of each.
    ///
    /// ```
    /// use carrick_nt::{BadPath, Folder, Room};
    /// let room = Room {
    ///     files: 1_000.try_into()?,
    ///     bytes: 16 << 20,
    /// };
    /// let mut files = Folder::default();
    /// files.in_memory(room)?;
    /// // The name is taken now, in any letters, and nobody puts anything there.
    /// assert_eq!(files.in_memory(room), Err(BadPath::Twice("t".into())));
    /// assert_eq!(files.file("T/a.txt", b"".as_slice()), Err(BadPath::BeginsEmpty("T".into())));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn in_memory(&mut self, room: Room) -> Result<(), BadPath> {
        let key = key(IN_MEMORY)?;
        if self.all.contains_key(&key) && !wrong!(AFolderInMemoryHidesFiles) {
            return Err(BadPath::Twice(IN_MEMORY.into()));
        }
        let what = Entry::InMemory(room);
        self.all.insert(key, (IN_MEMORY.into(), what));
        Ok(())
    }
    /// The file with this name in the folder that these names lead to, and how its name is written. Large and small letters are the same.
    ///
    /// Bare: what is in the file.
    pub(crate) fn get(&self, folders: &[&str], name: &str) -> Option<(&str, &[u8])> {
        let mut here = self;
        for name in folders {
            let (_, what) = here.all.get(&key(name).ok()?)?;
            let Entry::Folder(next) = what else {
                return None;
            };
            here = next
        }
        match here.all.get(&key(name).ok()?)? {
            (name, Entry::File(bytes)) => Some((name, bytes)),
            (_, Entry::Folder(_) | Entry::InMemory(_)) => None,
        }
    }
    /// Only the outermost folder is ever asked.
    fn goes(&mut self, path: &str) -> Result<&mut Self, BadPath> {
        let names = path.split(['/', '\\']);
        if names.count() > DEEPEST && !wrong!(FoldersHaveNoDeepestOne) {
            return Err(BadPath::TooDeep);
        }
        let mut here = self;
        for name in path.split(['/', '\\']) {
            let new = || (name.into(), Entry::Folder(Folder::default()));
            let (_, next) = here.all.entry(key(name)?).or_insert_with(new);
            here = match next {
                Entry::Folder(next) => next,
                Entry::File(_) => return Err(BadPath::NoFolder(name.into())),
                Entry::InMemory(_) => return Err(BadPath::BeginsEmpty(name.into())),
            }
        }
        Ok(here)
    }
}
/// The folders that a program finds in `C:\`, each under its name in large letters. What is in the files, nobody needs for that.
#[derive(Clone, Debug, Default)]
pub(crate) struct Folders(BTreeMap<Vec<u16>, Folders>);
impl From<&Folder> for Folders {
    fn from(of: &Folder) -> Folders {
        let all = of.all.iter().filter_map(|(key, (_, what))| match what {
            Entry::File(_) => None,
            Entry::Folder(its) => Some((key.clone(), its.into())),
            Entry::InMemory(_) => Some((key.clone(), Folders::default())),
        });
        Folders(all.collect())
    }
}
impl Folders {
    /// Where a program begins that somebody starts in this folder: what is behind `C:\`, without a backslash at its end. `None` if there is no such folder. The path
    /// means what it means to a program that is in `C:\` (`SetCurrentDirectoryW`).
    ///
    /// Bare: UTF-16, in the letters in which it was said.
    pub(crate) fn begins_in(&self, path: &str) -> Option<Vec<u16>> {
        const DRIVE: usize = r"C:\".len();
        let said: Vec<u16> = path.encode_utf16().collect();
        if names_no_folder(&said) {
            return None;
        }
        let whole = WholePath::of(&said, &[])?;
        let mut below: Vec<u16> = match whole.place().ok()? {
            Spot::Made => {
                let mut all: Vec<_> = whole.units_backwards().collect();
                all.reverse();
                all.split_off(all.len().min(DRIVE))
            }
            Spot::Said(rest) => rest.to_vec(),
            Spot::Nothing => return None,
        };
        const BACKSLASH: u16 = b'\\' as u16;
        if below.last() == Some(&BACKSLASH) {
            below.pop();
        }
        // No program can be in a folder with a longer path, whoever says it.
        if below.len() > LONGEST_PATH.saturating_sub(DRIVE) {
            return None;
        }
        let is_there = below.is_empty() || {
            let mut names = below.split(|unit| *unit == BACKSLASH);
            let last = names.try_fold(self, |here, name| {
                let key: Vec<_> = large_name(name.iter().copied()).collect();
                here.0.get(&key)
            });
            last.is_some()
        };
        (is_there || wrong!(NobodyLooksForTheFolder)).then_some(below)
    }
}
/// A program couldn't find a name with a point or a space at its end: `kernel32` takes them away.
fn key(name: &str) -> Result<Vec<u16>, BadPath> {
    let units: Vec<_> = name.encode_utf16().collect();
    let fits = Name::new(name.as_bytes()).is_ok() && !name.ends_with(['.', ' ']);
    let is_right = fits && is_a_name(&units);
    let is_right = is_right.then(|| large_name(units).collect());
    is_right.ok_or_else(|| BadPath::Name(name.into()))
}

/// What a node of an image is.
#[derive(Clone, Copy)]
enum What<'a> {
    File(&'a [u8]),
    /// What all programs of the image have, and what holds for each of them.
    Programs(&'a [u8], MayLack),
    Folder(&'a Folder),
    InMemory(Room),
    /// [`What::Programs`] is there too, and the first program's file, where no path of a program leads.
    Root,
}
impl<'a> What<'a> {
    /// Bare: what is in a file. `None` if it's none.
    fn bytes(self) -> Option<&'a [u8]> {
        match self {
            What::File(bytes) | What::Programs(bytes, _) => Some(bytes),
            What::Folder(_) | What::InMemory(_) | What::Root => None,
        }
    }
}
struct Node<'a> {
    what: What<'a>,
    above: NodeNr,
    own: Option<NameNr>,
}
/// Writes an image with what every program begins with in [`PROGRAM`], the first program's file in [`FIRST`], and what is in `files` in the folder [`DRIVE`]. The core knows the format, and so does
/// the kernel's side: neither knows what a program for Windows is.
///
/// **If the first program's file is one of `files`, its bytes are there once,** and both names lead to them.
///
/// Bare: what is in those two files.
pub(crate) fn pack(
    (program, may_lack): (&[u8], MayLack),
    first: Option<&[u8]>,
    files: &Folder,
    into: &mut (impl Write + Seek),
) -> Result<u64, BadProgram> {
    let too_large = || BadProgram::TooLarge;
    let mut nodes = Vec::new();
    let mut names = Vec::new();
    let mut text = Vec::new();
    let mut data = 0u64;
    // Where the first program's bytes are.
    let mut firsts = None;
    let mut waiting = VecDeque::from([Node {
        what: What::Root,
        above: NodeNr::ROOT,
        own: None,
    }]);
    // Names and nodes get their numbers in the order in which they are found, so those of one folder are in a row.
    let mut newest = NodeNr::ROOT;
    let mut next_name = NameNr::FIRST;
    let mut here = Some(NodeNr::ROOT);
    while let Some(node) = waiting.pop_front() {
        let nr = here.ok_or_else(too_large)?;
        here = nr.next();
        let first_name = next_name;
        let mut inside: Vec<(&str, What<'_>)> = match node.what {
            What::File(_) | What::Programs(..) | What::InMemory(_) => Vec::new(),
            What::Root => {
                let all = [
                    Some((DRIVE, What::Folder(files))),
                    first.map(|bytes| (FIRST, What::File(bytes))),
                    Some((PROGRAM, What::Programs(program, may_lack))),
                ];
                all.into_iter().flatten().collect()
            }
            What::Folder(its) => {
                let all = its.all.values().map(|(name, what)| match what {
                    Entry::File(bytes) => (&**name, What::File(bytes)),
                    Entry::Folder(its) => (&**name, What::Folder(its)),
                    Entry::InMemory(room) => (&**name, What::InMemory(*room)),
                });
                all.collect()
            }
        };
        // Whoever looks for a name wants them in the order of their bytes.
        inside.sort_by_key(|(name, _)| *name);
        let folders = inside.iter().filter(|(_, what)| what.bytes().is_none());
        let folders = u32::try_from(folders.count()).map_err(|_| too_large())?;
        for (name, what) in &inside {
            newest = newest.next().ok_or_else(too_large)?;
            let len = u32::try_from(name.len()).map_err(|_| too_large())?;
            names.push((text.len() as u64, len, newest));
            text.extend_from_slice(name.as_bytes());
            waiting.push_back(Node {
                what: *what,
                above: nr,
                own: Some(next_name),
            });
            next_name = next_name.next().ok_or_else(too_large)?;
        }
        let many = u32::try_from(inside.len()).map_err(|_| too_large())?;
        let mut from = data;
        let is_first = |bytes: &[u8]| first.is_some_and(|first| ptr::eq(first, bytes));
        let its = node.what.bytes();
        if let Some(at) =
            firsts.filter(|_| its.is_some_and(is_first) && !wrong!(TheFirstFileIsThereTwice))
        {
            from = at
        } else if let Some(bytes) = its {
            if is_first(bytes) {
                firsts = Some(from)
            }
            let end = from.checked_add(bytes.len() as u64);
            let end = end.and_then(|end| end.checked_next_multiple_of(PAGE as u64));
            data = end.ok_or_else(too_large)?
        }
        nodes.push((node, from, first_name, many, folders));
    }
    let sizes = Sizes {
        nodes: nodes.len().try_into().map_err(|_| too_large())?,
        names: names.len().try_into().map_err(|_| too_large())?,
        text: text.len() as u64,
        data,
    };
    let head = head(sizes)?;
    let facts = |links| Facts {
        links,
        runnable: true,
        modified: WallTime(0),
        owner: Kept::default().into(),
    };
    into.write_all(bytes_of(&head))?;
    for (node, from, first, many, folders) in &nodes {
        let packed = match node.what {
            What::File(bytes) | What::Programs(bytes, _) => {
                let at = head.data_at().saturating_add(*from);
                let mut facts = facts(1);
                if let What::Programs(_, may_lack) = node.what {
                    let its = Kept::default();
                    facts.owner = Kept { may_lack, ..its }.into()
                }
                PackedNode::file(facts, at, bytes.len() as u64)
            }
            What::Folder(_) | What::InMemory(_) | What::Root => {
                let mut facts = facts(folders.saturating_add(2));
                if let What::InMemory(room) = node.what {
                    let (its, room) = (Kept::default(), Some(room));
                    facts.owner = Kept { room, ..its }.into()
                }
                PackedNode::folder(facts, *first, *many, node.above, node.own)
            }
        };
        into.write_all(bytes_of(&packed))?
    }
    for (at, len, node) in names {
        let at = head.text_at().saturating_add(at);
        into.write_all(bytes_of(&PackedName::new(at, len, node)))?
    }
    into.write_all(&text)?;
    // Whatever is there twice has been written already.
    let mut end = 0;
    for (node, from, ..) in &nodes {
        if let Some(bytes) = node.what.bytes().filter(|_| *from >= end) {
            end = from.saturating_add(bytes.len() as u64);
            into.seek(SeekFrom::Start(head.data_at().saturating_add(*from)))?;
            into.write_all(bytes)?
        }
    }
    Ok(head.file_len())
}
fn head(sizes: Sizes) -> Result<PackedHead, BadProgram> {
    PackedHead::new(sizes).ok_or(BadProgram::TooLarge)
}
#[cfg(test)]
mod tests;
