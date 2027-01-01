//! The sources of a file that was built, as they were then.
use crate::Hash;
use carrick_wire::wrong;
use std::{
    collections::BTreeMap,
    fmt, fs,
    path::{Component, Path, PathBuf},
    str::FromStr,
};

/// Each source of a file, by its path in the repository, and its hash. It's written as `sha256sum` writes it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MadeOf(BTreeMap<String, Hash>);
impl MadeOf {
    /// These files of the repository in this folder, as they are now.
    pub fn now(root: &Path, files: impl Iterator<Item = PathBuf>) -> Result<MadeOf, String> {
        let mut all = BTreeMap::new();
        for file in files {
            let path = file.strip_prefix(root).ok().and_then(Path::to_str);
            let path = path
                .filter(|path| is_inside(path))
                .ok_or_else(|| format!("{} isn't a file of {}", file.display(), root.display()))?;
            if !all.contains_key(path) {
                all.insert(path.to_owned(), hash_of(&file)?);
            }
        }
        Ok(MadeOf(all))
    }
    /// The paths in the repository.
    pub fn files(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(String::as_str)
    }
    /// The first source that isn't any more as it was. None at all is no answer either.
    pub fn changed(&self, root: &Path) -> Option<String> {
        if self.0.is_empty() {
            return Some("no source".into());
        }
        let differs = |path: &str, hash| hash_of(&root.join(path)) != Ok(hash);
        let mut all = self.0.iter();
        let its = all.find(|(path, hash)| differs(path, **hash))?;
        (!wrong!(AnOldLibraryIsStillGood)).then(|| its.0.clone())
    }
}
fn hash_of(file: &Path) -> Result<Hash, String> {
    let bytes = fs::read(file).map_err(|why| format!("{}: {why}", file.display()))?;
    Ok(Hash::of(&bytes))
}
fn is_inside(path: &str) -> bool {
    let mut parts = Path::new(path).components();
    !path.is_empty() && !path.contains('\n') && parts.all(|one| matches!(one, Component::Normal(_)))
}
impl fmt::Display for MadeOf {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut lines = self.0.iter();
        lines.try_for_each(|(path, hash)| writeln!(f, "{hash}  {path}"))
    }
}
impl FromStr for MadeOf {
    type Err = String;
    fn from_str(text: &str) -> Result<MadeOf, String> {
        let one = |line: &str| {
            let (hash, path) = line.split_once("  ")?;
            let hash = hash.parse().ok()?;
            is_inside(path).then(|| (path.to_owned(), hash))
        };
        let lines = text.lines();
        let all = lines.map(|line| {
            one(line).ok_or_else(|| format!("{line:?} isn't a hash and the path of a file"))
        });
        all.collect::<Result<_, _>>().map(MadeOf)
    }
}
