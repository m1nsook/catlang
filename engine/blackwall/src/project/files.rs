use std::{
    collections::{HashMap, hash_map::Entry},
    fs::{self, File, Metadata},
    io::{self, Read},
    path::{Path, PathBuf},
};

use super::{ProjectPackage, SourceProvider};
use crate::{Error, modules::input};

const MAX_DIRECTORY_ENTRIES: usize = 100_000;

pub(super) struct Filesystem {
    pub root: PathBuf,
    dirs: HashMap<PathBuf, HashMap<String, DirectoryEntry>>,
    entries: usize,
}

enum DirectoryEntry {
    Exact(String),
    Collision,
}

impl Filesystem {
    pub fn new(root: &Path) -> Result<Self, Error> {
        let root = root
            .canonicalize()
            .map_err(|error| input(format!("{}: {error}", root.display())))?;
        if !root.is_dir() {
            return Err(input("project root must be a directory"));
        }
        Ok(Self {
            root,
            dirs: HashMap::new(),
            entries: 0,
        })
    }

    /// Inspect only declared path components; directory enumeration checks
    /// spelling and collisions, including on case-insensitive filesystems.
    pub fn locate(&mut self, relative: &str, directory: bool) -> io::Result<Option<PathBuf>> {
        let mut full = self.root.clone();
        if relative == "." {
            return Ok(Some(full));
        }
        let mut parts = relative.split('/').peekable();
        while let Some(part) = parts.next() {
            let entries = match self.dirs.entry(full.clone()) {
                Entry::Occupied(entry) => entry.into_mut(),
                Entry::Vacant(entry) => {
                    let mut names = HashMap::new();
                    for item in fs::read_dir(&full)? {
                        self.entries += 1;
                        if self.entries > MAX_DIRECTORY_ENTRIES {
                            return Err(io::Error::other(
                                "project exceeds 100000 inspected directory entries",
                            ));
                        }
                        let name = item?.file_name();
                        let Some(name) = name.to_str().filter(|name| name.is_ascii()) else {
                            continue;
                        };
                        match names.entry(name.to_ascii_lowercase()) {
                            Entry::Occupied(mut entry) => {
                                entry.insert(DirectoryEntry::Collision);
                            }
                            Entry::Vacant(entry) => {
                                entry.insert(DirectoryEntry::Exact(name.into()));
                            }
                        }
                    }
                    entry.insert(names)
                }
            };
            match entries.get(&part.to_ascii_lowercase()) {
                None => return Ok(None),
                Some(DirectoryEntry::Exact(name)) if name == part => {}
                _ => {
                    return Err(io::Error::other(format!(
                        "case mismatch or collision at '{part}'"
                    )));
                }
            }
            full.push(part);
            let metadata = fs::symlink_metadata(&full)?;
            if redirected(&metadata) {
                return Err(io::Error::other(format!(
                    "symlink or reparse point at '{part}'"
                )));
            }
            if (directory || parts.peek().is_some()) && !metadata.is_dir() {
                return Err(io::Error::other(format!("'{part}' must be a directory")));
            }
        }
        let metadata = fs::symlink_metadata(&full)?;
        if !directory && !metadata.is_file() {
            return Err(io::Error::other("expected a regular file"));
        }
        let canonical = full.canonicalize()?;
        if !canonical.starts_with(&self.root) {
            return Err(io::Error::other("resolved path escapes the project root"));
        }
        Ok(Some(full))
    }

    pub fn read(&mut self, relative: &str, limit: usize) -> io::Result<Option<Vec<u8>>> {
        self.locate(relative, false)?
            .map(|path| read_bounded(&path, limit))
            .transpose()
    }
}

pub(super) fn read_bounded(path: &Path, limit: usize) -> io::Result<Vec<u8>> {
    let file = File::open(path)?;
    let mut bytes = Vec::new();
    file.take((limit + 1) as u64).read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn redirected(metadata: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt as _;
        // FILE_ATTRIBUTE_REPARSE_POINT includes junctions.
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

impl SourceProvider for Filesystem {
    fn read_source(
        &mut self,
        package: &ProjectPackage,
        file: &str,
        limit: usize,
    ) -> io::Result<Option<Vec<u8>>> {
        self.read(&within(&package.identity, file), limit)
    }
}

pub(super) fn within(identity: &str, file: &str) -> String {
    if identity == "." {
        file.into()
    } else {
        format!("{identity}/{file}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directory_inspection_budget_counts_each_cached_directory_once() {
        let root =
            std::env::temp_dir().join(format!("blackwall-directory-budget-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let result = (|| {
            fs::write(root.join("one"), [])?;
            let mut fs = Filesystem::new(&root).map_err(io::Error::other)?;
            fs.entries = MAX_DIRECTORY_ENTRIES - 1;
            assert!(fs.locate("one", false)?.is_some());
            assert_eq!(fs.entries, MAX_DIRECTORY_ENTRIES);
            assert!(fs.locate("one", false)?.is_some());
            assert_eq!(fs.entries, MAX_DIRECTORY_ENTRIES);
            let mut fs = Filesystem::new(&root).map_err(io::Error::other)?;
            fs.entries = MAX_DIRECTORY_ENTRIES;
            assert!(
                fs.locate("one", false)
                    .unwrap_err()
                    .to_string()
                    .contains("100000")
            );
            Ok::<_, io::Error>(())
        })();
        fs::remove_dir_all(root).unwrap();
        result.unwrap();
    }
}
