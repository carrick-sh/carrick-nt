//! Files that a repository builds from its own sources, and a list with the hash of each.
//!
//! **The list says which bytes are meant.** It lies beside the files and is reviewed like any source. A build that gives other bytes is
//! wrong, or the list is. Nobody writes it by hand: [`Folder::keep`] does.
//!
//! **A build takes nothing from the machine it runs on.** [`Package`] says how.
#![forbid(unsafe_code)]
#![deny(missing_docs)]

#[cfg(carrick_planted)]
pub mod mistakes;
mod package;

pub use package::{Package, has_target};

use carrick_wire::wrong;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fmt, fs, io,
    path::{Path, PathBuf},
    str::FromStr,
};

/// The name of the list, in the folder of the files.
pub const LIST: &str = "SHA256SUMS";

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
    /// All of it.
    pub bytes: Vec<u8>,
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
    /// A file of the folder, if it's the one that the list means. One that lies there from another branch isn't.
    pub fn read(&self, name: &str) -> Result<Vec<u8>, String> {
        let path = self.0.join(name);
        let meant = self.list()?.hash_of(name);
        let meant =
            meant.ok_or_else(|| format!("{name} isn't in {}", self.0.join(LIST).display()))?;
        let bytes = fs::read(&path).map_err(|why| format!("no {}: {why}", path.display()))?;
        if Hash::of(&bytes) != meant && !wrong!(WhateverLiesThereIsRead) {
            return Err(format!(
                "{} isn't the file that the list means",
                path.display()
            ));
        }
        Ok(bytes)
    }
    /// What isn't as the list says, a line for each file. It changes nothing.
    pub fn check(&self, made: &[Made], which: Which) -> Result<Vec<String>, String> {
        let list = self.list()?;
        if wrong!(TheListFollowsTheBuild) {
            self.keep(made, which)?;
            return Ok(Vec::new());
        }
        let differs = made.iter().filter_map(|one| {
            let (name, its) = (&one.name, Hash::of(&one.bytes));
            match list.hash_of(name) {
                None => Some(format!("{name}: it isn't in the list")),
                Some(hash) if hash != its && !wrong!(AnyBuildWillDo) => Some(format!(
                    "{name}: its source makes {its}, and the list has {hash}"
                )),
                Some(_) => None,
            }
        });
        let gone = list
            .names()
            .filter(|name| which == Which::All && !made.iter().any(|one| one.name == *name))
            .map(|name| format!("{name}: it's in the list, and nothing makes it"));
        Ok(differs.chain(gone).collect())
    }
    /// Puts these files into the folder and into its list. Says which lines of the list are new.
    ///
    /// A file that is right already stays as it is. Otherwise Cargo would build whatever has it inside once more.
    pub fn keep(&self, made: &[Made], which: Which) -> Result<Vec<String>, String> {
        let before = match self.0.join(LIST).exists() {
            true => self.list()?,
            false => List::default(),
        };
        let mut list = match which {
            Which::All => List::default(),
            Which::Some => before.clone(),
        };
        for one in made {
            if !is_a_name(&one.name) {
                return Err(format!("{:?} isn't the name of a file", one.name));
            }
            self.write(&one.name, &one.bytes)?;
            list.0.insert(one.name.clone(), Hash::of(&one.bytes));
        }
        self.write(LIST, list.to_string().as_bytes())?;
        let new = list.0.iter();
        let new = new.filter(|(name, hash)| before.hash_of(name) != Some(**hash));
        Ok(new.map(|(name, hash)| format!("{hash}  {name}")).collect())
    }
    fn write(&self, name: &str, bytes: &[u8]) -> Result<(), String> {
        let path = self.0.join(name);
        let done = match fs::read(&path) {
            Ok(there) if there == bytes => Ok(()),
            Err(why) if why.kind() != io::ErrorKind::NotFound => Err(why),
            Ok(_) | Err(_) => fs::write(&path, bytes),
        };
        done.map_err(|why| format!("{}: {why}", path.display()))
    }
}

/// The list says what this kind of machine makes. Cargo's hashes have the kind of machine in them, so another one may make other bytes.
pub fn may_keep(os: &str, cpu: &str) -> Result<(), String> {
    match (os, cpu) {
        ("linux", "x86_64") => Ok(()),
        _ => Err(format!(
            "The list says what Linux on x86-64 makes, and this is {os} on {cpu}. So nothing was written."
        )),
    }
}
