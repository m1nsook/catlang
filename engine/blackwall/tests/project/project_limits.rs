use super::*;

#[test]
fn package_count_at_and_over_limit_with_iterative_chain() {
    let mut files = Memory::default();
    files.put(".", "main", "fn main() {}");
    let mut packages = vec![package(".", Kind::App, &[("next", 1)])];
    for i in 1..256 {
        let identity = format!("p{i}");
        files.put(&identity, "lib", "");
        let edges = if i == 255 {
            vec![]
        } else {
            vec![("next", i + 1)]
        };
        packages.push(package(&identity, Kind::Lib, &edges));
    }
    assert_eq!(checked(compile(&packages, &mut files)).sources().len(), 256);
    packages[255].dependencies.insert("extra".into(), 256);
    packages.push(package("p256", Kind::Lib, &[]));
    rejected(
        compile(&packages, &mut files),
        Category::Input,
        "exceeds 256 packages",
    );
}

#[test]
fn module_count_at_and_over_limit_with_iterative_chain() {
    let mut files = Memory::default();
    files.put(".", "main", "import self::m1\nfn main() {}");
    for i in 1..511 {
        files.put(".", &format!("m{i}"), format!("import self::m{}\n", i + 1));
    }
    files.put(".", "m511", "");
    assert_eq!(checked(compile(&app(), &mut files)).sources().len(), 512);
    files.put(".", "m511", "import std::math");
    rejected(
        compile(&app(), &mut files),
        Category::Input,
        "exceeds 512 source modules",
    );
}

#[test]
fn shared_edges_count_even_when_targets_are_deduplicated() {
    let mut files = Memory::default();
    files.put("library", "lib", "");
    let packages = [
        package(".", Kind::App, &[("shared", 1)]),
        package("library", Kind::Lib, &[]),
    ];
    let mut imports = String::new();
    for i in 0..4095 {
        imports.push_str(&format!("import dep::shared as alias{i}\n"));
    }
    files.put(".", "main", format!("{imports}fn main() {{}}"));
    assert_eq!(checked(compile(&packages, &mut files)).sources().len(), 2);
    files.put(
        ".",
        "main",
        format!("{imports}import dep::shared as extra\nfn main() {{}}"),
    );
    rejected(
        compile(&packages, &mut files),
        Category::Input,
        "exceeds 4096 dependency and import edges",
    );
}

#[test]
fn single_and_total_source_limits_at_boundary() {
    let mut files = Memory::default();
    let mut root = String::from("fn main() {}\n//");
    root.extend(std::iter::repeat_n('a', MAX_SOURCE_BYTES - root.len()));
    files.put(".", "main", &root);
    checked(compile(&app(), &mut files));
    files.put(".", "main", format!("{root}a"));
    rejected(
        compile(&app(), &mut files),
        Category::Input,
        "exceeds 1 MiB",
    );

    let mut root = String::new();
    for i in 0..8 {
        root.push_str(&format!("import self::m{i}\n"));
    }
    root.push_str("fn main() {}\n");
    files.put(".", "main", &root);
    let full = format!("//{}", "a".repeat(MAX_SOURCE_BYTES - 2));
    for i in 0..7 {
        files.put(".", &format!("m{i}"), &full);
    }
    let last = &full[..MAX_SOURCE_BYTES - root.len()];
    files.put(".", "m7", last);
    checked(compile(&app(), &mut files));
    files.put(".", "m7", format!("{last}a"));
    rejected(
        compile(&app(), &mut files),
        Category::Input,
        "source exceeds 8 MiB",
    );
}

#[test]
fn single_and_total_tokens_at_boundary() {
    let mut files = Memory::default();
    let main = "fn main() {}";
    let root = format!("{}{main}", ";".repeat(100_000 - 6));
    files.put(".", "main", &root);
    checked(compile(&app(), &mut files));
    files.put(".", "main", format!(";{root}"));
    rejected(
        compile(&app(), &mut files),
        Category::Syntax,
        "token limit exceeded",
    );

    let mut imports = String::new();
    for i in 0..5 {
        imports.push_str(&format!("import self::m{i}\n"));
        files.put(".", &format!("m{i}"), ";".repeat(99_999));
    }
    let root = format!("{imports}{main}");
    files.put(".", "main", &root);
    files.put(".", "m4", "");
    // Four imported files at 99,999 plus the root's 31 tokens and this tail.
    let tail = ";".repeat(500_000 - 4 * 99_999 - 31);
    files.put(".", "m4", &tail);
    checked(compile(&app(), &mut files));
    files.put(".", "m4", format!("{tail};"));
    rejected(
        compile(&app(), &mut files),
        Category::Input,
        "exceeds 500000 tokens",
    );
}

#[test]
fn path_component_and_byte_limits() {
    let mut files = Memory::default();
    let path = vec!["a"; 64];
    let joined = path.join("::");
    files.put(
        ".",
        "main",
        format!("import self::{joined}\nfn main() {{}}"),
    );
    files.put(".", &path.join("/"), "");
    checked(compile(&app(), &mut files));
    files.put(
        ".",
        "main",
        format!("import self::{joined}::a\nfn main() {{}}"),
    );
    rejected(
        compile(&app(), &mut files),
        Category::Syntax,
        "too many components",
    );

    let name = "a".repeat(255);
    let path = [name.as_str(), &name, &name, &name, "a"];
    files.put(
        ".",
        "main",
        format!("import self::{}\nfn main() {{}}", path.join("::")),
    );
    assert_eq!(path.join("/").len(), 1025);
    rejected(
        compile(&app(), &mut files),
        Category::Semantic,
        "exceeds 1024 bytes",
    );
    let path = [name.as_str(), &name, &name, &name[..254], "a"];
    assert_eq!(path.join("/").len(), 1024);
    files.put(
        ".",
        "main",
        format!("import self::{}\nfn main() {{}}", path.join("::")),
    );
    files.put(".", &path.join("/"), "");
    checked(compile(&app(), &mut files));
}

#[test]
fn project_diagnostics_use_one_global_limit() {
    let mut files = Memory::default();
    files.put(
        ".",
        "main",
        format!("import self::m\nfn main() {{ nope() }}\n{}", broken(49)),
    );
    files.put(".", "m", broken(50));
    let result = rejected(
        compile(&app(), &mut files),
        Category::Semantic,
        "unknown function",
    );
    assert_eq!(result.errors.len(), 100);
    assert_eq!(result.errors[99].source.map(SourceId::index), Some(1));
    files.put(".", "m", broken(51));
    let over = rejected(
        compile(&app(), &mut files),
        Category::Semantic,
        "unknown function",
    );
    assert_eq!(over.errors.len(), 100);
    assert_eq!(result.errors[99].span, over.errors[99].span);
}

fn broken(n: usize) -> String {
    (0..n)
        .map(|i| format!("fn f{i}() {{ nope() }}\n"))
        .collect()
}
