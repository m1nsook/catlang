use std::collections::{BTreeMap, HashMap};

use crate::{
    Category, Error, MAX_SOURCE_BYTES, Program, SourceId, Span, compile_units, hir,
    project::{Kind, ProjectErrors, ProjectPackage, SourceFile, SourceProvider},
    syntax::{self, Ast},
    utf8,
};

pub(crate) const MAX_PACKAGES: usize = 256;
pub(crate) const MAX_MODULES: usize = 512;
pub(crate) const MAX_EDGES: usize = 4096;
pub(crate) const MAX_PATH_COMPONENTS: usize = 64;
pub(crate) const MAX_PATH_BYTES: usize = 1024;
const MAX_TOTAL_SOURCE: usize = 8 * 1024 * 1024;
const MAX_TOTAL_TOKENS: usize = 500_000;

pub(crate) fn portable_component(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-'))
        && !matches!(name, "con" | "prn" | "aux" | "nul" | "com0" | "lpt0")
        && !(name.len() == 4
            && (name.starts_with("com") || name.starts_with("lpt"))
            && name.as_bytes()[3].is_ascii_digit())
}

pub(crate) fn identifier(name: &str) -> bool {
    portable_component(name) && !name.contains('-') && !name.as_bytes()[0].is_ascii_digit()
}

pub(crate) struct Unit<'a> {
    pub ast: Ast<'a>,
    pub aliases: HashMap<String, (usize, Span)>,
    pub prefix: String,
    pub package: &'a str,
    pub module: &'a str,
}

impl Unit<'_> {
    pub fn qualify(&self, name: &str) -> String {
        format!("{}{name}", self.prefix)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Key {
    pub package: usize,
    pub path: String,
}

pub(crate) struct Edge {
    pub target: usize,
    pub label: String,
    pub span: Span,
}

// Return the ordered (node, outgoing edge index) pairs of the first cycle.
pub(crate) fn cycle(graph: &[Vec<Edge>]) -> Option<Vec<(usize, usize)>> {
    let mut state = vec![0u8; graph.len()];
    let mut stack = Vec::new();
    for start in 0..graph.len() {
        if state[start] != 0 {
            continue;
        }
        state[start] = 1;
        stack.push((start, 0));
        while let Some((node, next)) = stack.last_mut() {
            let Some(edge) = graph[*node].get(*next) else {
                state[*node] = 2;
                stack.pop();
                continue;
            };
            *next += 1;
            match state[edge.target] {
                0 => {
                    state[edge.target] = 1;
                    stack.push((edge.target, 0));
                }
                1 => {
                    return Some(
                        stack
                            .iter()
                            .skip_while(|(node, _)| *node != edge.target)
                            .map(|&(node, next)| (node, next - 1))
                            .collect(),
                    );
                }
                _ => {}
            }
        }
    }
    None
}

pub(crate) fn input(message: impl Into<String>) -> Error {
    Error::new(Category::Input, Span::default(), message)
}

pub(crate) struct Graph {
    pub keys: Vec<Key>,
    pub files: Vec<SourceFile>,
    edges: Vec<Vec<Edge>>,
}

impl Graph {
    pub fn load(
        packages: &[ProjectPackage],
        provider: &mut impl SourceProvider,
    ) -> Result<Self, ProjectErrors> {
        let mut graph = Self {
            keys: Vec::new(),
            files: Vec::new(),
            edges: Vec::new(),
        };
        graph
            .discover(packages, provider)
            .map_err(|error| ProjectErrors {
                errors: vec![error],
                sources: std::mem::take(&mut graph.files),
            })?;
        Ok(graph)
    }

    fn discover(
        &mut self,
        packages: &[ProjectPackage],
        provider: &mut impl SourceProvider,
    ) -> Result<(), Error> {
        let std = packages.len();
        let mut ids = BTreeMap::new();
        let mut incoming = Vec::new();
        for package in 0..packages.len() {
            let key = Key {
                package,
                path: String::new(),
            };
            ids.insert(key.clone(), self.keys.len());
            self.keys.push(key);
            incoming.push(None);
        }
        let mut bytes_total = 0;
        let mut tokens = 0;
        let mut edges: usize = packages.iter().map(|pkg| pkg.dependencies.len()).sum();
        let mut id = 0;
        while id < self.keys.len() {
            let key = self.keys[id].clone();
            let (display, content) = if key.package == std {
                let source = match key.path.as_str() {
                    "math" => Some(include_bytes!("../stdlib/math.bw").as_slice()),
                    "logic" => Some(include_bytes!("../stdlib/logic.bw").as_slice()),
                    _ => None,
                };
                (format!("std::{}", key.path), source.map(<[u8]>::to_vec))
            } else {
                let pkg = &packages[key.package];
                let relative = key.filename(pkg.kind);
                let display = if pkg.identity == "." {
                    relative.clone()
                } else {
                    format!("{}/{relative}", pkg.identity)
                };
                let content = provider
                    .read_source(
                        pkg,
                        &relative,
                        MAX_SOURCE_BYTES.min(MAX_TOTAL_SOURCE - bytes_total),
                    )
                    .map_err(|error| input(format!("{display}: {error}")))?;
                (display, content)
            };
            let Some(content) = content else {
                if let Some((source, span)) = incoming[id] {
                    return Err(Error::new(
                        Category::Semantic,
                        span,
                        format!("imported module '{display}' does not exist"),
                    )
                    .in_source(Some(SourceId::from_index(source))));
                }
                return Err(input(format!("required source '{display}' does not exist")));
            };
            if content.len() > MAX_SOURCE_BYTES {
                return Err(input(format!("{display}: source exceeds 1 MiB")));
            }
            bytes_total += content.len();
            if bytes_total > MAX_TOTAL_SOURCE {
                return Err(input("project source exceeds 8 MiB"));
            }
            self.files.push(SourceFile {
                path: display,
                bytes: content,
            });
            let source = Some(SourceId::from_index(id));
            let parse = || {
                let text = utf8(&self.files[id].bytes)?;
                syntax::parse(text)
            };
            let ast = parse().map_err(|error| error.in_source(source))?;
            tokens += ast.token_count;
            if tokens > MAX_TOTAL_TOKENS {
                return Err(input("project exceeds 500000 tokens").in_source(source));
            }
            let mut outgoing = Vec::new();
            let mut aliases = HashMap::new();
            for import in &ast.imports {
                let mut target = || {
                    hir::unreserved(import.alias)?;
                    if let Some(previous) = aliases.insert(import.alias.0, import.alias.1) {
                        let mut error = Error::new(
                            Category::Semantic,
                            import.alias.1,
                            format!("duplicate import alias '{}'", import.alias.0),
                        );
                        error.related = Some(previous);
                        return Err(error);
                    }
                    resolve_import(&key, packages, import)
                };
                let target = target().map_err(|error| error.in_source(source))?;
                edges += 1;
                if edges > MAX_EDGES {
                    return Err(
                        input("project exceeds 4096 dependency and import edges").in_source(source)
                    );
                }
                let index = if let Some(&index) = ids.get(&target) {
                    index
                } else {
                    let index = self.keys.len();
                    if index == MAX_MODULES {
                        return Err(input("project exceeds 512 source modules").in_source(source));
                    }
                    ids.insert(target.clone(), index);
                    self.keys.push(target);
                    incoming.push(Some((id, import.span)));
                    index
                };
                outgoing.push(Edge {
                    target: index,
                    label: import.alias.0.into(),
                    span: import.span,
                });
            }
            self.edges.push(outgoing);
            id += 1;
        }
        if let Some(chain) = cycle(&self.edges) {
            let &(first, edge) = chain.first().expect("cycles have edges");
            let mut error = Error::new(
                Category::Semantic,
                self.edges[first][edge].span,
                "module import cycle",
            )
            .in_source(Some(SourceId::from_index(first)));
            error.notes = chain
                .into_iter()
                .map(|(node, edge)| {
                    let edge = &self.edges[node][edge];
                    let file = &self.files[node];
                    let (line, column) = edge
                        .span
                        .line_column(utf8(&file.bytes).expect("validated source"));
                    format!(
                        "{}:{line}:{column} imports {} as {}",
                        file.path, self.files[edge.target].path, edge.label
                    )
                })
                .collect();
            return Err(error);
        }
        Ok(())
    }

    pub fn compile(&self, packages: &[ProjectPackage]) -> Result<Program, Vec<Error>> {
        let units = self
            .files
            .iter()
            .enumerate()
            .map(|(id, file)| {
                let key = &self.keys[id];
                let prefix = match packages.get(key.package) {
                    None => format!("std::{}::", key.path),
                    Some(pkg) if key.path.is_empty() => format!("{}::", pkg.identity),
                    Some(pkg) => format!("{}::{}::", pkg.identity, key.path.replace('/', "::")),
                };
                let parse = || syntax::parse(utf8(&file.bytes)?);
                let ast =
                    parse().map_err(|error| error.in_source(Some(SourceId::from_index(id))))?;
                let aliases = self.edges[id]
                    .iter()
                    .zip(&ast.imports)
                    .map(|(edge, import)| (edge.label.clone(), (edge.target, import.alias.1)))
                    .collect();
                Ok(Unit {
                    ast,
                    aliases,
                    prefix,
                    package: packages
                        .get(key.package)
                        .map_or("<std>", |pkg| &pkg.identity),
                    module: &key.path,
                })
            })
            .collect::<Result<Vec<_>, Error>>()
            .map_err(|error| vec![error])?;
        compile_units(&units, (packages[0].kind == Kind::App).then_some(0), true)
    }
}

impl Key {
    pub fn filename(&self, kind: Kind) -> String {
        if self.path.is_empty() {
            match kind {
                Kind::App => "src/main.bw".into(),
                Kind::Lib => "src/lib.bw".into(),
            }
        } else {
            format!("src/{}.bw", self.path)
        }
    }
}

fn resolve_import(
    key: &Key,
    packages: &[ProjectPackage],
    import: &syntax::Import<'_>,
) -> Result<Key, Error> {
    let err = |span, message: String| Error::new(Category::Semantic, span, message);
    let std = packages.len();
    let path = import.path.as_slice();
    let (package, path) = match import.root.0 {
        "self" => (key.package, path),
        "std" if key.package != std => (std, path),
        "dep" if key.package != std => {
            let (alias, span) = path[0];
            let package = packages[key.package]
                .dependencies
                .get(alias)
                .ok_or_else(|| err(span, format!("unknown direct dependency alias '{alias}'")))?;
            (*package, &path[1..])
        }
        _ => {
            return Err(err(
                import.root.1,
                "bundled modules may only import their own modules".into(),
            ));
        }
    };
    if package == std && path.len() != 1 {
        return Err(err(import.span, "expected one bundled module name".into()));
    }
    for &(name, span) in path {
        if !identifier(name) {
            return Err(err(span, format!("nonportable module name '{name}'")));
        }
    }
    if let Some(&(name, span)) = path.last()
        && name.len() > 252
    {
        return Err(err(
            span,
            "source filename exceeds 255 bytes including .bw".into(),
        ));
    }
    if let Some(&(name @ ("main" | "lib"), span)) = path.first() {
        return Err(err(
            span,
            format!("'{name}' is reserved at the first module path component"),
        ));
    }
    if path
        .iter()
        .map(|(name, _)| name.len() + 1)
        .sum::<usize>()
        .saturating_sub(1)
        > MAX_PATH_BYTES
    {
        return Err(err(import.span, "module path exceeds 1024 bytes".into()));
    }
    Ok(Key {
        package,
        path: path.iter().map(|part| part.0).collect::<Vec<_>>().join("/"),
    })
}
