use std::{collections::BTreeMap, io};

use blackwall::{
    Category, MAX_SOURCE_BYTES, Program, Runtime, SourceId,
    project::{CheckedProject, Kind, ProjectErrors, ProjectPackage, SourceProvider, compile},
};

#[derive(Default)]
struct Memory {
    files: BTreeMap<(String, String), Vec<u8>>,
    reads: Vec<(String, String)>,
}

impl Memory {
    fn put(&mut self, package: &str, file: &str, bytes: impl AsRef<[u8]>) {
        self.files.insert(
            (package.into(), format!("src/{file}.bw")),
            bytes.as_ref().to_vec(),
        );
    }
}

impl SourceProvider for Memory {
    fn read_source(
        &mut self,
        package: &ProjectPackage,
        file: &str,
        limit: usize,
    ) -> io::Result<Option<Vec<u8>>> {
        let key = (package.identity.clone(), file.to_owned());
        let bytes = self
            .files
            .get(&key)
            .map(|bytes| bytes[..bytes.len().min(limit + 1)].to_vec());
        self.reads.push(key);
        Ok(bytes)
    }
}

fn package(identity: &str, kind: Kind, dependencies: &[(&str, usize)]) -> ProjectPackage {
    ProjectPackage {
        identity: identity.into(),
        kind,
        dependencies: dependencies
            .iter()
            .map(|&(name, target)| (name.into(), target))
            .collect(),
    }
}

fn app() -> [ProjectPackage; 1] {
    [package(".", Kind::App, &[])]
}

fn checked(result: Result<CheckedProject, ProjectErrors>) -> CheckedProject {
    result.unwrap_or_else(|failure| panic!("{:?}", failure.errors))
}

fn rejected(
    result: Result<CheckedProject, ProjectErrors>,
    category: Category,
    fragment: &str,
) -> ProjectErrors {
    let failure = result.err().expect("unexpected successful compilation");
    assert!(
        failure
            .errors
            .iter()
            .any(|error| error.category == category && error.message.contains(fragment)),
        "{:?}",
        failure.errors
    );
    failure
}

fn run(program: &Program, expected: &[u8]) {
    let mut output = Vec::new();
    program.run(&mut output).unwrap();
    assert_eq!(output, expected);
}

#[test]
fn explicit_aliases_and_graph_diamond_preserve_nominal_identity_and_heap_roots() {
    let packages = [
        package(".", Kind::App, &[("left", 1), ("right", 2), ("alias", 3)]),
        package("pkgs/left", Kind::Lib, &[("shared", 3)]),
        package("pkgs/right", Kind::Lib, &[("core", 3)]),
        package("pkgs/core", Kind::Lib, &[]),
    ];
    let mut files = Memory::default();
    files.put(".", "ermain", "invalid unreachable");
    files.put(
        ".",
        "main",
        r#"
import dep::left
import dep::right as r
import self::format as report

fn main() {
    let item = left::create()
    let items = [some(item), some(item)]
    var i = 0
    while i < 60 {
        let fresh = left::create()
        r::increment([some(fresh)], 8)
        i = i + 1
    }
    r::increment(items, 7)
    report::show(unwrap(items[1]).number)
}
"#,
    );
    files.put(".", "format", "pub fn show(n: Int) { print(n) }");
    files.put(
        "pkgs/left",
        "lib",
        r#"
import dep::shared::nested::data as data
pub fn create() -> data::Item { return new data::Item(number: 5) }
"#,
    );
    files.put(
        "pkgs/right",
        "lib",
        r#"
import dep::core::nested::data
pub fn increment(items: Array<data::Item?>, times: Int) {
    if times > 0 {
        let target = unwrap(items[0])
        target.number = target.number + 1
        increment(items, times - 1)
    }
}
"#,
    );
    files.put("pkgs/core", "lib", "pub fn main() {}");
    files.put(
        "pkgs/core",
        "nested/data",
        "pub struct Item { var number: Int }",
    );

    let result = checked(compile(&packages, &mut files));
    assert_eq!(result.sources().len(), 6);
    assert_eq!(files.reads.len(), 6);
    assert_eq!(
        files
            .reads
            .iter()
            .filter(|(_, file)| file == "src/nested/data.bw")
            .count(),
        1
    );
    run(&result.program, b"12\n");
    let mut output = Vec::new();
    let defaults = blackwall::Limits::default();
    let mut runtime = Runtime::new(
        &result.program,
        blackwall::Limits {
            gc_interval: 1,
            ..defaults
        },
    );
    runtime.invoke(&mut output).unwrap();
    assert_eq!(output, b"12\n");
}

#[test]
fn import_syntax_resolution_and_alias_namespace_errors() {
    let mut files = Memory::default();
    files.put(".", "module", "pub fn f() {}");
    let cases = [
        (
            "import self::missing\nfn main() {}",
            Category::Semantic,
            "does not exist",
        ),
        (
            "import self::module\nimport self::module\nfn main() {}",
            Category::Semantic,
            "duplicate import alias",
        ),
        (
            "import self::module as print\nfn main() {}",
            Category::Semantic,
            "reserved",
        ),
        (
            "fn main() {}\nimport self::module",
            Category::Syntax,
            "precede declarations",
        ),
        (
            "import paths::module\nfn main() {}",
            Category::Syntax,
            "expected import root",
        ),
        (
            "import self::\nfn main() {}",
            Category::Syntax,
            "expected an identifier",
        ),
        (
            "import std\nfn main() {}",
            Category::Syntax,
            "expected an import path",
        ),
        (
            "import self::module fn main() {}",
            Category::Syntax,
            "after import",
        ),
        (
            "import self::main\nfn main() {}",
            Category::Semantic,
            "reserved at the first",
        ),
        (
            "import self::Temp\nfn main() {}",
            Category::Semantic,
            "nonportable module",
        ),
        (
            "import self::module\nfn module() {}\nfn main() {}",
            Category::Semantic,
            "duplicate declaration",
        ),
        (
            "import self::module\nstruct module { let n: Int }\nfn main() {}",
            Category::Semantic,
            "duplicate declaration",
        ),
        (
            "import self::module\nfn main() { let module = 1 }",
            Category::Semantic,
            "duplicate declaration",
        ),
        (
            "import self::module\nfn f(module: Int) {}\nfn main() {}",
            Category::Semantic,
            "duplicate declaration",
        ),
        (
            "import self::module\nfn main() { f() }",
            Category::Semantic,
            "unknown function",
        ),
        (
            "fn main() { module::f() }",
            Category::Semantic,
            "unknown import alias",
        ),
        (
            "import self::module\nfn main() { module::module::f() }",
            Category::Syntax,
            "expected assignment or call",
        ),
        (
            "import dep::missing\nfn main() {}",
            Category::Semantic,
            "unknown direct dependency",
        ),
        (
            "pub fn main() {}",
            Category::Semantic,
            "main must be private",
        ),
    ];
    for (source, category, message) in cases {
        files.put(".", "main", source);
        rejected(compile(&app(), &mut files), category, message);
    }

    files.put(
        ".",
        "main",
        "import self::module as M; fn main() { M::f() }",
    );
    checked(compile(&app(), &mut files));
    files.put(".", "new", "pub fn f() {}");
    files.put(".", "main", "import self::new as M; fn main() { M::f() }");
    checked(compile(&app(), &mut files));
    files.put(".", "main", "import self::new; fn main() {}");
    rejected(
        compile(&app(), &mut files),
        Category::Syntax,
        "reserved import alias",
    );
    assert!(blackwall::compile(b"pub fn main() {}").is_ok());
    assert!(
        blackwall::compile(b"import self::module\nfn main() {}")
            .err()
            .unwrap()
            .message
            .contains("require a project directory")
    );
}

#[test]
fn private_exports_and_same_named_types_in_distinct_modules() {
    let mut files = Memory::default();
    files.put(".", "a", "pub struct Item { let n: Int }\nstruct Hidden { let n: Int }\nfn internal() {}\npub fn make() -> Item { return new Item(n: 1) }");
    files.put(
        ".",
        "b",
        "pub struct Item { let n: Int }\npub fn take(x: Item) {}",
    );
    for (body, fragment) in [
        ("a::internal()", "is private"),
        ("let item: a::Hidden? = null", "is private"),
        ("let item = new a::Hidden(n: 1)", "is private"),
        ("b::take(a::make())", "expected .::b::Item"),
        (
            "let items = [a::make(), new b::Item(n: 2)]",
            "expected .::a::Item",
        ),
        ("let x = a::Item.Ready", "requires a call or enum variant"),
    ] {
        files.put(
            ".",
            "main",
            format!("import self::a\nimport self::b\nfn main() {{ {body} }}"),
        );
        rejected(compile(&app(), &mut files), Category::Semantic, fragment);
    }
    files.put(".", "main", "import self::a; fn main() {}");
    for source in [
        "struct Hidden { let n: Int }\npub fn leak(x: Array<Hidden?>) {}",
        "struct Hidden { let n: Int }\npub fn leak() -> Hidden? { return null }",
        "struct Hidden { let n: Int }\npub struct Public { let leak: Array<Hidden?> }",
    ] {
        files.put(".", "a", source);
        let error = rejected(
            compile(&app(), &mut files),
            Category::Semantic,
            "exposes private type",
        );
        assert_eq!(error.errors[0].source.map(SourceId::index), Some(1));
        assert!(error.errors[0].related.is_some());
    }
}

#[test]
fn cycle_locations_transitive_import_rejection_and_origin_of_body_errors() {
    let mut files = Memory::default();
    files.put(".", "main", "import self\nfn main() {}");
    let direct = rejected(
        compile(&app(), &mut files),
        Category::Semantic,
        "module import cycle",
    );
    assert_eq!(
        *direct.errors[0].notes,
        ["src/main.bw:1:1 imports src/main.bw as self"]
    );
    files.put(".", "main", "import self::a\nfn main() {}");
    files.put(".", "a", "import self::b\n");
    files.put(".", "b", "import self\n");
    let indirect = rejected(
        compile(&app(), &mut files),
        Category::Semantic,
        "module import cycle",
    );
    assert_eq!(
        *indirect.errors[0].notes,
        [
            "src/main.bw:1:1 imports src/a.bw as a",
            "src/a.bw:1:1 imports src/b.bw as b",
            "src/b.bw:1:1 imports src/main.bw as self",
        ]
    );
    files.put(".", "a", "fn bad() { nope() }");
    files.put(".", "main", "import self::a\nfn main() { nope() }");
    let independent = rejected(
        compile(&app(), &mut files),
        Category::Semantic,
        "unknown function",
    );
    assert_eq!(
        independent
            .errors
            .iter()
            .map(|e| e.source.unwrap().index())
            .collect::<Vec<_>>(),
        [0, 1]
    );

    let packages = [
        package(".", Kind::App, &[("c", 1)]),
        package("c", Kind::Lib, &[("d", 2)]),
        package("d", Kind::Lib, &[]),
    ];
    files.put("c", "lib", "import dep::d\npub fn f() {}");
    files.put("d", "lib", "pub fn f() {}");
    files.put(".", "main", "import dep::c as d\nfn main() { d::d() }");
    rejected(
        compile(&packages, &mut files),
        Category::Semantic,
        "unknown function",
    );
    files.put(".", "main", "import dep::d\nfn main() {}");
    rejected(
        compile(&packages, &mut files),
        Category::Semantic,
        "unknown direct dependency",
    );
}

#[test]
fn std_seed_and_entryless_library() {
    let mut files = Memory::default();
    files.put(
        ".",
        "main",
        r#"
import std::math
import std::logic
fn main() {
    print(math::min(1, -2))
    print(math::max(1, -2))
    print(math::abs(-2))
    print(logic::xor(true, true))
    print(logic::xor(true, false))
    print(logic::implies(true, false))
    print(logic::implies(false, false))
}
"#,
    );
    let result = checked(compile(&app(), &mut files));
    run(&result.program, b"-2\n1\n2\nfalse\ntrue\nfalse\ntrue\n");
    assert_eq!(files.reads, [(".".into(), "src/main.bw".into())]);
    let library = [package(".", Kind::Lib, &[])];
    files.put(".", "lib", "pub fn answer() -> Int { return 42 }");
    let lib = checked(compile(&library, &mut files));
    let error = lib.program.run(&mut Vec::new()).unwrap_err();
    assert_eq!(error.category, Category::Input);
    files.put(".", "lib", "pub fn answer() -> Int { return false }");
    rejected(
        compile(&library, &mut files),
        Category::Semantic,
        "expected Int",
    );
}

#[path = "project/project_limits.rs"]
mod project_limits;

#[test]
fn dependency_nested_module_can_import_its_own_root_and_share_a_namespace() {
    let packages = [
        package(".", Kind::App, &[("dep_alias", 1)]),
        package("library", Kind::Lib, &[]),
    ];
    let mut files = Memory::default();
    files.put("library", "lib", "pub fn value() -> Int { return 5 }");
    files.put("library", "tools", "pub fn value() -> Int { return 2 }");
    files.put(
        "library",
        "tools/child",
        "import self as root\npub fn value() -> Int { return root::value() }",
    );
    files.put(
        ".",
        "main",
        "import dep::dep_alias::tools\nimport dep::dep_alias::tools::child\nfn main() { print(tools::value() + child::value()) }",
    );
    run(&checked(compile(&packages, &mut files)).program, b"7\n");
}

#[test]
fn native_bindings_distinguish_identical_spelling_across_resolved_packages() {
    use blackwall::embed::{Binding, Scalar, Session, SessionLimits, TypeKind};

    let packages = [
        package(".", Kind::Lib, &[("one", 1), ("two", 2)]),
        package("pkgs/one", Kind::Lib, &[]),
        package("pkgs/two", Kind::Lib, &[]),
    ];
    let mut files = Memory::default();
    files.put(".", "lib", "import dep::one\nimport dep::two\n");
    for identity in ["pkgs/one", "pkgs/two"] {
        files.put(
            identity, "lib",
            "pub extern type Item\nextern fn read(item: Item) -> Int\npub fn get(item: Item) -> Int { return read(item) }",
        );
    }
    let program = checked(compile(&packages, &mut files)).program;
    let declarations: Vec<_> = program.externs().collect();
    assert_eq!(declarations.len(), 2);
    assert_ne!(declarations[0].parameters[0], declarations[1].parameters[0]);
    let bindings = declarations
        .iter()
        .enumerate()
        .rev()
        .map(|(index, signature)| {
            let type_id = signature.parameters[0];
            let info = program.inspect_type(type_id).unwrap();
            assert_eq!(info.kind, TypeKind::Foreign);
            assert_eq!(info.identity.unwrap().package, signature.identity.package);
            Binding {
                signature: signature.clone(),
                callback: Box::new(move |context, args| {
                    assert_eq!(context.resource_cookie(args[0]).unwrap(), 1);
                    Ok(context
                        .create_scalar(Scalar::Int64(index as i64 + 1))
                        .unwrap())
                }),
            }
        })
        .collect();
    let mut session = Session::new(program.clone(), bindings, SessionLimits::default()).unwrap();
    let (_, value) = session
        .issue_resource(declarations[0].parameters[0], 1)
        .unwrap();
    let exports: Vec<_> = program.exports().collect();
    let first = exports
        .iter()
        .find(|function| function.identity.package == declarations[0].identity.package)
        .unwrap();
    let second = exports
        .iter()
        .find(|function| function.identity.package == declarations[1].identity.package)
        .unwrap();
    assert!(
        session
            .invoke_export(&second.identity, &[value], None)
            .is_err()
    );
    let returned = session
        .invoke_export(&first.identity, &[value], None)
        .unwrap();
    assert_eq!(session.read_scalar(returned).unwrap(), Scalar::Int64(1));
}
