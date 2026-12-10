use std::collections::BTreeMap;

use toml_edit::{ImDocument, TableLike};

use crate::{
    Error,
    modules::{
        MAX_EDGES, MAX_PACKAGES, MAX_PATH_BYTES, MAX_PATH_COMPONENTS, identifier, input,
        portable_component,
    },
};

use super::{
    Kind, ProjectPackage,
    files::{Filesystem, within},
    lock::digest,
    valid_identity, validate_packages,
};

const MAX_MANIFEST: usize = 64 * 1024;
const MAX_TOTAL_MANIFEST: usize = 4 * 1024 * 1024;

pub(super) struct Manifest {
    pub name: String,
    pub version: String,
    pub kind: Kind,
    pub hash: String,
    dependencies: BTreeMap<String, Dependency>,
}

struct Dependency {
    path: String,
    version: String,
}

pub(super) fn resolve(
    files: &mut Filesystem,
) -> Result<(Vec<ProjectPackage>, Vec<Manifest>), Error> {
    let mut identities = vec![".".to_owned()];
    let mut ids = BTreeMap::from([(".".to_owned(), 0)]);
    let mut packages = Vec::new();
    let mut manifests = Vec::new();
    let mut edges = 0;
    let mut bytes = 0;
    let mut id = 0;
    while id < identities.len() {
        let identity = identities[id].clone();
        let path = within(&identity, "Blackwall.toml");
        let manifest = (|| -> Result<Manifest, String> {
            let raw = files
                .read(&path, MAX_MANIFEST.min(MAX_TOTAL_MANIFEST - bytes))
                .map_err(|error| error.to_string())?
                .ok_or("manifest is missing")?;
            if raw.len() > MAX_MANIFEST {
                return Err("manifest exceeds 64 KiB".into());
            }
            bytes += raw.len();
            if bytes > MAX_TOTAL_MANIFEST {
                return Err("project manifest data exceeds 4 MiB".into());
            }
            parse(&raw)
        })()
        .map_err(|error| input(format!("{path}: {error}")))?;
        let mut dependencies = BTreeMap::new();
        for (alias, dependency) in &manifest.dependencies {
            edges += 1;
            if edges > MAX_EDGES {
                return Err(input("project exceeds 4096 dependency and import edges"));
            }
            let normalized = normalize(&identity, &dependency.path)
                .map_err(|message| input(format!("{path}: dependency '{alias}': {message}")))?;
            let target = match ids.get(&normalized) {
                Some(&found) => found,
                None => {
                    if identities.len() == MAX_PACKAGES {
                        return Err(input("project exceeds 256 packages"));
                    }
                    let index = identities.len();
                    ids.insert(normalized.clone(), index);
                    identities.push(normalized);
                    index
                }
            };
            dependencies.insert(alias.clone(), target);
        }
        packages.push(ProjectPackage {
            identity,
            kind: manifest.kind,
            dependencies,
        });
        manifests.push(manifest);
        id += 1;
    }
    validate_packages(&packages)?;
    for (package, manifest) in packages.iter().zip(&manifests) {
        for (alias, &target) in &package.dependencies {
            let expected = &manifest.dependencies[alias].version;
            let actual = &manifests[target].version;
            if expected != actual {
                return Err(input(format!(
                    "{}: dependency '{alias}' at '{}' requires version {expected}, found {actual}",
                    within(&package.identity, "Blackwall.toml"),
                    packages[target].identity
                )));
            }
        }
    }
    Ok((packages, manifests))
}

fn parse(raw: &[u8]) -> Result<Manifest, String> {
    let text = std::str::from_utf8(raw)
        .map_err(|error| format!("manifest is not valid UTF-8: {error}"))?;
    let document = ImDocument::parse(text).map_err(|error| error.to_string())?;
    let root = document.as_table();
    exact_keys(root, &["package", "dependencies"])?;
    let package = table(root, "package")?;
    exact_keys(package, &["name", "version", "kind"])?;
    let name = string(package, "name")?;
    let valid_name = !name.is_empty()
        && !name.as_bytes()[0].is_ascii_digit()
        && !name.starts_with('-')
        && !name.ends_with('-')
        && portable_component(name);
    if !valid_name {
        return Err(format!("invalid package name '{name}'"));
    }
    let version = version(package)?;
    let kind = match string(package, "kind")? {
        "app" => Kind::App,
        "lib" => Kind::Lib,
        _ => return Err("package kind must be 'app' or 'lib'".into()),
    };
    let mut dependencies = BTreeMap::new();
    if root.contains_key("dependencies") {
        for (alias, value) in table(root, "dependencies")?.iter() {
            if !identifier(alias) {
                return Err(format!("invalid dependency alias '{alias}'"));
            }
            let fields = value
                .as_table_like()
                .ok_or_else(|| format!("dependency '{alias}' must be a table"))?;
            exact_keys(fields, &["path", "version"])?;
            let dependency = Dependency {
                path: string(fields, "path")?.into(),
                version: self::version(fields)?.into(),
            };
            dependencies.insert(alias.into(), dependency);
        }
    }
    Ok(Manifest {
        name: name.into(),
        version: version.into(),
        kind,
        hash: digest(raw),
        dependencies,
    })
}

fn normalize(identity: &str, path: &str) -> Result<String, &'static str> {
    if path.len() > MAX_PATH_BYTES || path.split('/').count() > MAX_PATH_COMPONENTS {
        return Err("dependency path exceeds 1024 bytes or 64 components");
    }
    let mut components: Vec<_> = if identity == "." {
        Vec::new()
    } else {
        identity.split('/').collect()
    };
    for part in path.split('/') {
        if part == ".." {
            if components.pop().is_none() {
                return Err("dependency path escapes the project root");
            }
        } else if part != "." {
            if !portable_component(part) {
                return Err("dependency path contains an invalid or nonportable component");
            }
            components.push(part);
        }
    }
    let normalized = if components.is_empty() {
        ".".into()
    } else {
        components.join("/")
    };
    if normalized == identity {
        return Err("self-dependency");
    }
    if !valid_identity(&normalized) {
        return Err("normalized dependency path exceeds 1024 bytes or 64 components");
    }
    Ok(normalized)
}

fn table<'a>(parent: &'a dyn TableLike, key: &str) -> Result<&'a dyn TableLike, String> {
    parent
        .get(key)
        .and_then(toml_edit::Item::as_table_like)
        .ok_or_else(|| format!("expected a '{key}' table"))
}

fn string<'a>(table: &'a dyn TableLike, key: &str) -> Result<&'a str, String> {
    table
        .get(key)
        .and_then(toml_edit::Item::as_str)
        .ok_or_else(|| format!("expected a '{key}' string"))
}

fn exact_keys(table: &dyn TableLike, expected: &[&str]) -> Result<(), String> {
    if let Some((key, _)) = table.iter().find(|(key, _)| !expected.contains(key)) {
        return Err(format!("unknown manifest key '{key}'"));
    }
    Ok(())
}

fn version(table: &dyn TableLike) -> Result<&str, String> {
    let raw = string(table, "version")?;
    let parts: Vec<_> = raw.split('.').take(4).collect();
    if parts.len() != 3
        || parts.iter().any(|part| {
            part.is_empty()
                || (part.len() > 1 && part.starts_with('0'))
                || !part.bytes().all(|byte| byte.is_ascii_digit())
                || part.parse::<u32>().is_err()
        })
    {
        return Err(format!("invalid exact version '{raw}'"));
    }
    Ok(raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dependency_path_limits_apply_before_and_after_normalization() {
        let four = "a".repeat(255);
        let bytes = format!("{four}/{four}/{four}/{}/a", &four[..254]);
        assert_eq!(bytes.len(), MAX_PATH_BYTES);
        assert_eq!(normalize(".", &bytes).unwrap(), bytes);
        assert!(normalize(".", &format!("{bytes}a")).is_err());
        assert!(
            normalize(&bytes, "nested")
                .unwrap_err()
                .contains("normalized")
        );

        let components = vec!["a"; MAX_PATH_COMPONENTS].join("/");
        assert_eq!(normalize(".", &components).unwrap(), components);
        assert!(normalize(".", &format!("{components}/a")).is_err());
        assert!(
            normalize(&components, "nested")
                .unwrap_err()
                .contains("normalized")
        );
        assert_eq!(normalize("packages/a", "../b/./c").unwrap(), "packages/b/c");
        assert!(normalize("packages/a", "../../../packages/a").is_err());
    }
}
