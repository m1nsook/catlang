use std::{
    fmt::Write as _,
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

use sha2::{Digest, Sha256};

use super::{ProjectPackage, files::Filesystem, manifest::Manifest};
use crate::{
    Error,
    modules::{Graph, input},
};

const NAME: &str = "Blackwall.lock";
const MAX_LOCK: usize = 4 * 1024 * 1024;

pub(super) fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub(super) fn canonical(
    packages: &[ProjectPackage],
    manifests: &[Manifest],
    graph: &Graph,
) -> Result<String, Error> {
    let mut out = String::from("format = 1\nroot = \".\"\n");
    let mut ordered: Vec<_> = (0..packages.len()).collect();
    ordered.sort_unstable_by_key(|&id| &packages[id].identity);
    for id in ordered {
        let package = &packages[id];
        let manifest = &manifests[id];
        write!(out, "\n[[package]]\npath = \"{}\"\nname = \"{}\"\nversion = \"{}\"\nkind = \"{}\"\nmanifest_sha256 = \"{}\"\ndependencies = {{",
            package.identity, manifest.name, manifest.version, manifest.kind.label(), manifest.hash,
        ).expect("writing to a String cannot fail");
        for (index, (alias, &target)) in package.dependencies.iter().enumerate() {
            let separator = if index == 0 { " " } else { ", " };
            write!(
                out,
                "{separator}{alias} = {{ path = \"{}\", version = \"{}\" }}",
                packages[target].identity, manifests[target].version,
            )
            .expect("writing to a String cannot fail");
            ensure_size(out.len())?;
        }
        if !package.dependencies.is_empty() {
            out.push(' ');
        }
        out.push_str("}\n");
        ensure_size(out.len())?;
    }
    let mut ordered: Vec<_> = graph.keys.iter().zip(&graph.files).collect();
    ordered.sort_by_cached_key(|(key, _)| match packages.get(key.package) {
        Some(package) => (package.identity.as_str(), key.filename(package.kind)),
        None => ("", key.path.clone()),
    });
    for (key, file) in &ordered {
        if let Some(package) = packages.get(key.package) {
            write!(
                out,
                "\n[[source]]\npackage = \"{}\"\npath = \"{}\"\nsha256 = \"{}\"\n",
                package.identity,
                key.filename(package.kind),
                digest(&file.bytes),
            )
            .expect("writing to a String cannot fail");
            ensure_size(out.len())?;
        }
    }
    for (key, file) in ordered {
        if packages.get(key.package).is_none() {
            write!(
                out,
                "\n[[std]]\nmodule = \"{}\"\nsha256 = \"{}\"\n",
                key.path,
                digest(&file.bytes)
            )
            .expect("writing to a String cannot fail");
        }
    }
    ensure_size(out.len())?;
    Ok(out)
}

fn ensure_size(len: usize) -> Result<(), Error> {
    if len > MAX_LOCK {
        return Err(input("generated lockfile exceeds 4 MiB"));
    }
    Ok(())
}

pub(super) fn check(files: &mut Filesystem, canonical: &str) -> Result<(), Error> {
    let hint = |message| {
        input(format!(
            "{NAME}: {message}; run bwc lock DIR to regenerate it"
        ))
    };
    let lock = files
        .read(NAME, MAX_LOCK)
        .map_err(|error| hint(error.to_string()))?
        .ok_or_else(|| hint("lockfile is missing".into()))?;
    if lock.len() > MAX_LOCK {
        return Err(hint("lockfile exceeds 4 MiB".into()));
    }
    if lock != canonical.as_bytes() {
        return Err(hint(
            "lockfile is stale, malformed or uses an unsupported format".into(),
        ));
    }
    Ok(())
}

pub(super) fn publish(files: &mut Filesystem, canonical: &str) -> Result<(), Error> {
    let fail = |error: io::Error| input(format!("{NAME}: {error}"));
    if files.read(NAME, canonical.len()).map_err(fail)?.as_deref() == Some(canonical.as_bytes()) {
        return Ok(());
    }
    write_atomic(&files.root, canonical.as_bytes()).map_err(fail)
}

fn write_atomic(root: &Path, bytes: &[u8]) -> io::Result<()> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    for _ in 0..128 {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = root.join(format!(".Blackwall.lock.{}.{id}.tmp", std::process::id()));
        let mut file = match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        };
        let temporary = Temporary(path);
        let written = file.write_all(bytes).and_then(|()| file.sync_all());
        drop(file);
        written?;
        // std rename replaces an existing regular destination on Unix and Windows.
        return fs::rename(&temporary.0, root.join(NAME));
    }
    Err(io::Error::other(
        "could not create a unique lockfile temporary",
    ))
}

struct Temporary(PathBuf);

impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_atomic_rename_removes_temporary_and_keeps_destination() {
        let root =
            std::env::temp_dir().join(format!("blackwall-lock-rename-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let destination = root.join(NAME);
        fs::create_dir(&destination).unwrap();
        let result = write_atomic(&root, b"replacement");
        let remaining: Vec<_> = fs::read_dir(&root)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        fs::remove_dir_all(root).unwrap();
        assert!(result.is_err());
        assert_eq!(remaining, [NAME]);
    }
}
