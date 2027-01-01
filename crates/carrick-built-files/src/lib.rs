//! Files that a repository builds from its own sources, and the hash of each.
//!
//! **Some have their hash in Git,** each in a file of its own in [`SUMS`]. Those bytes are meant, and a build that gives others is wrong, or the hash is.
//!
//! **Of the others Git says nothing,** because they change too often: they are whatever the sources make. [`LIST`] has what the last build made, and
//! [`MadeOf`] the sources of each. So whoever reads one hears if it isn't from that build, or if a source has changed since then.
//!
//! Nobody writes any of these by hand: [`Folder::keep`] does.
//!
//! **A build takes nothing from the machine it runs on.** [`Package`] says how.
#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod made_of;
#[cfg(carrick_planted)]
pub mod mistakes;
mod package;

pub use made_of::MadeOf;
pub use package::{Package, has_target};

use carrick_wire::wrong;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fmt, fs, io,
    path::{Path, PathBuf},
    str::FromStr,
};

/// The name of the list of all that was built last, in the folder of the files. Git doesn't have it.
pub const LIST: &str = "SHA256SUMS";
/// The folder in there with the hashes that Git has. Each is as a line of the list, in a file with the name of what it's about and `.sha256`.
pub const SUMS: &str = "sums";
/// Who says which bytes are meant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Said {
    /// A file in [`SUMS`].
    InGit,
    /// The [list](LIST) of the last build.
    ByTheBuild,
}

/// The SHA-256 of a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hash([u8; 32]);
impl Hash {
    /// The hash of these bytes.
    pub fn of(bytes: &[u8]) -> Hash {
        Hash(Sha256::digest(bytes).into())
    }
}
impl fmt::Display for Hash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
    }
}
/// This isn't the hash of anything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoHash;
impl FromStr for Hash {
    type Err = NoHash;
    fn from_str(text: &str) -> Result<Hash, NoHash> {
        let digits = text.as_bytes();
        let small = |digit: &u8| matches!(digit, b'0'..=b'9' | b'a'..=b'f');
        if !digits.iter().all(small) {
            return Err(NoHash);
        }
        let (pairs, []) = digits.as_chunks::<2>() else {
            return Err(NoHash);
        };
        let byte = |pair: &[u8; 2]| {
            let pair = str::from_utf8(pair).ok()?;
            u8::from_str_radix(pair, 16).ok()
        };
        let bytes: Option<Vec<u8>> = pairs.iter().map(byte).collect();
        let bytes = bytes.and_then(|bytes| bytes.try_into().ok());
        bytes.map(Hash).ok_or(NoHash)
    }
}

/// Names of files, each with its hash. It's written as `sha256sum` writes it, so that tool can check the files too.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct List(BTreeMap<String, Hash>);
impl List {
    /// The hash that this file must have.
    pub fn hash_of(&self, name: &str) -> Option<Hash> {
        self.0.get(name).copied()
    }
    /// All names, in order.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(String::as_str)
    }
}
impl fmt::Display for List {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut lines = self.0.iter();
        lines.try_for_each(|(name, hash)| writeln!(f, "{hash}  {name}"))
    }
}
impl FromStr for List {
    type Err = String;
    fn from_str(text: &str) -> Result<List, String> {
        let mut list = List::default();
        for line in text.lines() {
            let its = line.split_once("  ");
            let its = its.and_then(|(hash, name)| Some((hash.parse().ok()?, name)));
            let Some((hash, name)) = its.filter(|(_, name)| is_a_name(name)) else {
                return Err(format!("{line:?} isn't a hash and the name of a file"));
            };
            if list.0.insert(name.to_owned(), hash).is_some() {
                return Err(format!("{name} is there twice"));
            }
        }
        Ok(list)
    }
}
/// Of a file right in the folder, and nowhere else.
fn is_a_name(name: &str) -> bool {
    let mut parts = Path::new(name).components();
    let first = parts.next();
    matches!(first, Some(std::path::Component::Normal(its)) if its == name)
        && parts.next().is_none()
}

/// A file as its source makes it.
#[derive(Debug)]
pub struct Made {
    /// Its name in the folder.
    pub name: String,
    /// Who says that it's the right one.
    pub said: Said,
    /// All of it.
    pub bytes: Vec<u8>,
}
/// With what the files that were just built are compared, if Git says nothing of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Against {
    /// With the last build in this folder. There has to be one.
    TheLastBuild,
    /// With nothing. They are the first ones, and go elsewhere.
    Nothing,
}

/// Were all files of the folder built, or only some?
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    /// All that there are. Whatever else the list names has no source any more.
    All,
    /// Some. Nobody says anything about the others.
    Some,
}

/// The folder with the files and their list.
#[derive(Clone, Debug)]
pub struct Folder(PathBuf);
impl Folder {
    /// The one at this path.
    pub fn at(path: impl Into<PathBuf>) -> Folder {
        Folder(path.into())
    }
    /// Its list.
    pub fn list(&self) -> Result<List, String> {
        let path = self.0.join(LIST);
        let text = fs::read_to_string(&path);
        let text = text.map_err(|why| format!("no list at {}: {why}", path.display()))?;
        text.parse()
            .map_err(|why| format!("{}: {why}", path.display()))
    }
    /// The hashes that Git has.
    pub fn sums(&self) -> Result<List, String> {
        let path = self.0.join(SUMS);
        let all = fs::read_dir(&path).and_then(|all| all.collect::<io::Result<Vec<_>>>());
        let all = all.map_err(|why| format!("no hashes at {}: {why}", path.display()))?;
        let mut sums = List::default();
        for one in all {
            let name = one.file_name();
            let name = name.to_str().and_then(|name| name.strip_suffix(ENDING));
            let name = name.ok_or_else(|| format!("{} is no hash", one.path().display()))?;
            sums.0.insert(name.to_owned(), self.sum(name)?);
        }
        Ok(sums)
    }
    /// One of them.
    fn sum(&self, name: &str) -> Result<Hash, String> {
        let path = self.0.join(sum_of(name));
        let text = fs::read_to_string(&path);
        let text = text.map_err(|why| format!("no hash at {}: {why}", path.display()))?;
        let List(its) = text
            .parse()
            .map_err(|why| format!("{}: {why}", path.display()))?;
        let mut its = its.into_iter();
        match (its.next(), its.next()) {
            (Some((of, hash)), None) if of == name => Ok(hash),
            _ => Err(format!(
                "{} isn't the hash of the file in its name",
                path.display()
            )),
        }
    }
    /// Which bytes of this file are meant.
    pub fn hash_of(&self, name: &str, said: Said) -> Result<Hash, String> {
        if said == Said::InGit {
            return self.sum(name);
        }
        let its = self.list()?.hash_of(name);
        its.ok_or_else(|| format!("{name} isn't in {}", self.0.join(LIST).display()))
    }
    /// A file of the folder, if it's the one that is meant. One that lies there from another branch isn't.
    pub fn read(&self, name: &str, said: Said) -> Result<Vec<u8>, String> {
        let path = self.0.join(name);
        let meant = self.hash_of(name, said)?;
        let bytes = fs::read(&path).map_err(|why| format!("no {}: {why}", path.display()))?;
        if Hash::of(&bytes) != meant && !wrong!(WhateverLiesThereIsRead) {
            return Err(format!("{} isn't the file that is meant", path.display()));
        }
        Ok(bytes)
    }
    /// What isn't as it's meant, a line for each file. It changes nothing.
    pub fn check(
        &self,
        made: &[Made],
        which: Which,
        against: Against,
    ) -> Result<Vec<String>, String> {
        let sums = self.sums()?;
        let list = match against {
            Against::TheLastBuild => self.list()?,
            Against::Nothing => List::default(),
        };
        if wrong!(TheListFollowsTheBuild) {
            self.keep(made, which)?;
            return Ok(Vec::new());
        }
        let differs = made.iter().filter_map(|one| {
            let (name, its) = (&one.name, Hash::of(&one.bytes));
            let meant = match (one.said, against) {
                (Said::InGit, _) => sums.hash_of(name),
                (Said::ByTheBuild, Against::TheLastBuild) => list.hash_of(name),
                (Said::ByTheBuild, Against::Nothing) => return None,
            };
            match meant {
                None => Some(format!("{name}: nobody has its hash")),
                Some(hash) if hash != its && !wrong!(AnyBuildWillDo) => Some(format!(
                    "{name}: its source makes {its}, and {hash} is meant"
                )),
                Some(_) => None,
            }
        });
        let gone = sums
            .names()
            .chain(list.names().filter(|name| sums.hash_of(name).is_none()));
        let gone = gone
            .filter(|name| which == Which::All && !made.iter().any(|one| one.name == *name))
            .map(|name| format!("{name}: there is a hash, and nothing makes it"));
        // A library has no hash in Git, or two branches would change it again.
        let too_many = made.iter().filter(|one| one.said == Said::ByTheBuild);
        let too_many = too_many
            .filter(|one| sums.hash_of(&one.name).is_some())
            .map(|one| format!("{}: its hash doesn't belong into {SUMS}", one.name));
        Ok(differs.chain(gone).chain(too_many).collect())
    }
    /// Puts these files into the folder, with their hashes. Says which hashes are new.
    ///
    /// A file that is right already stays as it is. Otherwise Cargo would build whatever has it inside once more.
    pub fn keep(&self, made: &[Made], which: Which) -> Result<Vec<String>, String> {
        let before = match self.0.join(LIST).exists() {
            true => self.list()?,
            false => List::default(),
        };
        let sums = self.0.join(SUMS);
        fs::create_dir_all(&sums).map_err(|why| format!("{}: {why}", sums.display()))?;
        for one in made {
            if !is_a_name(&one.name) {
                return Err(format!("{:?} isn't the name of a file", one.name));
            }
            if one.said == Said::InGit {
                let alone = [(one.name.clone(), Hash::of(&one.bytes))];
                let alone = List(BTreeMap::from(alone));
                self.write(sum_of(&one.name), alone.to_string().as_bytes())?
            }
        }
        if which == Which::All {
            let is_made = |name: &str| {
                let mut in_git = made.iter().filter(|one| one.said == Said::InGit);
                in_git.any(|one| one.name == name)
            };
            for name in self.sums()?.names().filter(|name| !is_made(name)) {
                let path = self.0.join(sum_of(name));
                fs::remove_file(&path).map_err(|why| format!("{}: {why}", path.display()))?
            }
        }
        let mut list = match which {
            Which::All => List::default(),
            Which::Some => before.clone(),
        };
        self.takes(made, &mut list)?;
        let new = list.0.iter();
        let new = new.filter(|(name, hash)| before.hash_of(name) != Some(**hash));
        Ok(new.map(|(name, hash)| format!("{hash}  {name}")).collect())
    }
    /// Puts these files into the folder with their list, and nothing of what Git has. It makes the folder.
    pub fn get(&self, made: &[Made]) -> Result<(), String> {
        fs::create_dir_all(&self.0).map_err(|why| format!("{}: {why}", self.0.display()))?;
        self.takes(made, &mut List::default())
    }
    fn takes(&self, made: &[Made], list: &mut List) -> Result<(), String> {
        for one in made {
            self.write(&one.name, &one.bytes)?;
            list.0.insert(one.name.clone(), Hash::of(&one.bytes));
        }
        self.write(LIST, list.to_string().as_bytes())
    }
    /// From which sources this file was built, beside it. That is the last thing to be written, so a build that stops halfway leaves an old one.
    pub fn is_made_of(&self, name: &str, its: &MadeOf) -> Result<(), String> {
        self.write(sources_of(name), its.to_string().as_bytes())
    }
    /// The same, as it was written.
    pub fn made_of(&self, name: &str) -> Result<MadeOf, String> {
        let path = self.0.join(sources_of(name));
        let text = fs::read_to_string(&path);
        let text = text.map_err(|why| format!("no {}: {why}", path.display()))?;
        text.parse()
            .map_err(|why| format!("{}: {why}", path.display()))
    }
    fn write(&self, name: impl AsRef<Path>, bytes: &[u8]) -> Result<(), String> {
        let path = self.0.join(name);
        let done = match fs::read(&path) {
            Ok(there) if there == bytes => Ok(()),
            Err(why) if why.kind() != io::ErrorKind::NotFound => Err(why),
            Ok(_) | Err(_) => fs::write(&path, bytes),
        };
        done.map_err(|why| format!("{}: {why}", path.display()))
    }
}

const ENDING: &str = ".sha256";
fn sum_of(name: &str) -> PathBuf {
    Path::new(SUMS).join(format!("{name}{ENDING}"))
}
fn sources_of(name: &str) -> String {
    format!("{name}.sources")
}

/// The hashes say what this kind of machine makes. Cargo's hashes have the kind of machine in them, so another one may make other bytes.
pub fn may_keep(os: &str, cpu: &str) -> Result<(), String> {
    match (os, cpu) {
        ("linux", "x86_64") => Ok(()),
        _ => Err(format!(
            "The hashes say what Linux on x86-64 makes, and this is {os} on {cpu}. So nothing was written."
        )),
    }
}
