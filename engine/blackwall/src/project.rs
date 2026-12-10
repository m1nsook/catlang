//! Explicit project loading and compilation. Only the filesystem adapter reads
//! manifests or writes a lock, and the runtime never accesses this module.

use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    path::Path,
};

use crate::{
    Error, Program, SourceId,
    modules::{
        Edge, Graph, MAX_EDGES, MAX_PACKAGES, MAX_PATH_BYTES, MAX_PATH_COMPONENTS, cycle, input,
        portable_component,
    },
};

mod files;
mod lock;
mod manifest;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    App,
    Lib,
}

impl Kind {
    fn label(self) -> &'static str {
        match self {
            Self::App => "app",
            Self::Lib => "lib",
        }
    }
}

/// An entry in a resolved project. Dependency targets index the supplied
/// package list, whose first entry is the root project.
pub struct ProjectPackage {
    pub identity: String,
    pub kind: Kind,
    pub dependencies: BTreeMap<String, usize>,
}

/// Supplies a package-relative source file. Return `None` for a missing file.
/// Implementations should avoid allocating more than `limit` bytes plus a
/// sentinel byte used to detect an oversized file.
pub trait SourceProvider: Send {
    fn read_source(
        &mut self,
        package: &ProjectPackage,
        file: &str,
        limit: usize,
    ) -> io::Result<Option<Vec<u8>>>;
}

#[derive(Debug)]
pub struct SourceFile {
    pub path: String,
    pub(crate) bytes: Vec<u8>,
}

impl SourceFile {
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}

pub struct CheckedProject {
    pub program: Program,
    pub(crate) sources: Vec<SourceFile>,
}

#[derive(Debug)]
pub struct ProjectErrors {
    pub errors: Vec<Error>,
    pub(crate) sources: Vec<SourceFile>,
}

impl ProjectErrors {
    pub fn sources(&self) -> &[SourceFile] {
        &self.sources
    }
}

impl From<Vec<Error>> for ProjectErrors {
    fn from(errors: Vec<Error>) -> Self {
        Self {
            errors,
            sources: Vec::new(),
        }
    }
}

impl From<Error> for ProjectErrors {
    fn from(error: Error) -> Self {
        vec![error].into()
    }
}

/// Compile a project from an explicit package graph and source provider.
/// Bundled modules are supplied by the compiler. No lockfile or filesystem is
/// required by this entry point.
pub fn compile(
    packages: &[ProjectPackage],
    provider: &mut impl SourceProvider,
) -> Result<CheckedProject, ProjectErrors> {
    validate_packages(packages)?;
    crate::compiler_worker(|| {
        let graph = Graph::load(packages, provider)?;
        finish(graph, packages)
    })
}

fn finish(graph: Graph, packages: &[ProjectPackage]) -> Result<CheckedProject, ProjectErrors> {
    match graph.compile(packages) {
        Ok(program) => Ok(CheckedProject {
            program,
            sources: graph.files,
        }),
        Err(errors) => Err(ProjectErrors {
            errors,
            sources: graph.files,
        }),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Check,
    Run,
    Lock,
}

/// Load and verify a directory project. For `Lock`, atomically publish the
/// canonical lock only after verification. This function never executes guest
/// code, including when called with `Run`.
pub fn load(root: &Path, action: Action) -> Result<CheckedProject, ProjectErrors> {
    crate::compiler_worker(|| {
        let mut files = files::Filesystem::new(root)?;
        let (packages, manifests) = manifest::resolve(&mut files)?;
        if action == Action::Run && packages[0].kind == Kind::Lib {
            return Err(input("cannot run a library project; use bwc check DIR").into());
        }
        let graph = Graph::load(&packages, &mut files)?;
        let canonical = lock::canonical(&packages, &manifests, &graph)?;
        if action != Action::Lock {
            lock::check(&mut files, &canonical)?;
        }
        let checked = finish(graph, &packages)?;
        if action == Action::Lock {
            lock::publish(&mut files, &canonical)?;
        }
        Ok(checked)
    })
}

fn validate_packages(packages: &[ProjectPackage]) -> Result<(), Error> {
    if packages.is_empty() || packages[0].identity != "." {
        return Err(input("the first project package must be the root '.'"));
    }
    if packages.len() > MAX_PACKAGES {
        return Err(input("project exceeds 256 packages"));
    }
    let mut seen = BTreeSet::new();
    let mut edges = Vec::new();
    let mut count = 0;
    for package in packages {
        if !valid_identity(&package.identity) || !seen.insert(package.identity.as_str()) {
            return Err(input(format!(
                "invalid or duplicate package identity '{}'",
                package.identity
            )));
        }
        count += package.dependencies.len();
        if count > MAX_EDGES {
            return Err(input("project exceeds 4096 dependency and import edges"));
        }
        let mut outgoing = Vec::new();
        for (alias, &target) in &package.dependencies {
            if !crate::modules::identifier(alias) {
                return Err(input(format!("invalid dependency alias '{alias}'")));
            }
            if target >= packages.len() {
                return Err(input(format!(
                    "dependency '{alias}' identifies an unknown package"
                )));
            }
            outgoing.push(Edge {
                target,
                label: alias.clone(),
                span: Default::default(),
            });
        }
        edges.push(outgoing);
    }
    for package in packages.iter().skip(1) {
        let mut ancestor = ".";
        let mut offset = 0;
        for part in package.identity.split('/') {
            if part == "src" && seen.contains(ancestor) {
                return Err(input(format!(
                    "package '{}' overlaps source directory of '{ancestor}'",
                    package.identity
                )));
            }
            offset += part.len();
            ancestor = &package.identity[..offset];
            offset += 1;
        }
    }
    if let Some(chain) = cycle(&edges) {
        let mut message = String::from("package dependency cycle");
        for (id, index) in chain {
            let edge = &edges[id][index];
            use std::fmt::Write as _;
            write!(
                message,
                "\n  {} --{}--> {}",
                packages[id].identity, edge.label, packages[edge.target].identity
            )
            .expect("writing to a String cannot fail");
        }
        return Err(input(message));
    }
    for package in packages {
        for (alias, &target) in &package.dependencies {
            if packages[target].kind != Kind::Lib {
                return Err(input(format!(
                    "dependency '{alias}' in '{}' must identify a library package",
                    package.identity
                )));
            }
        }
    }
    Ok(())
}

fn valid_identity(identity: &str) -> bool {
    identity == "."
        || (identity.len() <= MAX_PATH_BYTES
            && identity.split('/').count() <= MAX_PATH_COMPONENTS
            && identity.split('/').all(portable_component))
}

impl CheckedProject {
    pub fn sources(&self) -> &[SourceFile] {
        &self.sources
    }

    pub fn source(&self, id: SourceId) -> Option<&SourceFile> {
        self.sources.get(id.index())
    }
}
