use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
};

mod project_cli {
    mod filesystem;
    mod limits;
}

const APP: &str = "[package]\nname = \"example\"\nversion = \"0.1.0\"\nkind = \"app\"\n";
const LIB: &str = "[package]\nname = \"library\"\nversion = \"0.1.0\"\nkind = \"lib\"\n";
const EXAMPLE: &str = "examples/m2-project";

struct Tree(PathBuf);

impl Tree {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("blackwall project {} {id}", std::process::id()));
        fs::create_dir(&root).unwrap();
        Self(root)
    }

    fn project() -> Self {
        let tree = Self::new();
        tree.write("Blackwall.toml", APP);
        tree.write("src/main.bw", "fn main() {}\n");
        tree
    }

    fn example() -> Self {
        fn copy(from: &Path, to: &Path) {
            fs::create_dir_all(to).unwrap();
            for entry in fs::read_dir(from).unwrap() {
                let entry = entry.unwrap();
                let target = to.join(entry.file_name());
                if entry.file_type().unwrap().is_dir() {
                    copy(&entry.path(), &target);
                } else {
                    fs::copy(entry.path(), target).unwrap();
                }
            }
        }
        let tree = Self::new();
        copy(Path::new(EXAMPLE), &tree.0);
        tree
    }

    fn write(&self, relative: &str, bytes: impl AsRef<[u8]>) {
        let path = self.0.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    fn lock(&self) -> Vec<u8> {
        fs::read(self.0.join("Blackwall.lock")).unwrap()
    }

    fn command(&self, action: &str) -> Output {
        execute(action, &self.0)
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn execute(action: &str, path: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_bwc"))
        .arg(action)
        .arg(path)
        .output()
        .unwrap()
}

fn reject(result: Output, code: i32, fragments: &[&str]) -> String {
    let stderr = String::from_utf8(result.stderr).unwrap();
    assert_eq!(result.status.code(), Some(code), "{stderr}");
    assert!(result.stdout.is_empty(), "{:?}", result.stdout);
    for fragment in fragments {
        assert!(
            stderr.contains(fragment),
            "expected {fragment:?} in {stderr}"
        );
    }
    stderr
}

fn silent(result: Output) {
    assert!(result.status.success(), "{:?}", result);
    assert!(
        result.stdout.is_empty() && result.stderr.is_empty(),
        "{:?}",
        result
    );
}

#[test]
fn checked_in_example_lock_is_reproducible_and_relocatable() {
    let checked = Path::new(EXAMPLE);
    silent(execute("check", checked));
    let run = execute("run", checked);
    assert!(run.status.success(), "{run:?}");
    assert_eq!(run.stdout, b"Bolts: 10\n");
    assert!(run.stderr.is_empty());

    let a = Tree::example();
    let b = Tree::example();
    let original = a.lock();
    let path = a.0.join("Blackwall.lock");
    let time = fs::metadata(&path).unwrap().modified().unwrap();
    silent(a.command("lock"));
    assert_eq!(fs::metadata(path).unwrap().modified().unwrap(), time);
    fs::remove_file(b.0.join("Blackwall.lock")).unwrap();
    silent(b.command("lock"));
    assert_eq!(original, b.lock());
    b.write("src/unreachable.bw", b"invalid source \xff");
    silent(b.command("check"));
    silent(b.command("lock"));
    assert_eq!(original, b.lock());
}

#[test]
fn refresh_is_explicit_and_failed_validation_preserves_lock() {
    let tree = Tree::example();
    let previous = tree.lock();
    let source = fs::read_to_string(tree.0.join("src/report.bw")).unwrap();
    tree.write("src/report.bw", format!("{source}// changed raw bytes\n"));
    for action in ["check", "run"] {
        reject(tree.command(action), 2, &["Blackwall.lock", "bwc lock DIR"]);
        assert_eq!(previous, tree.lock());
    }
    silent(tree.command("lock"));
    let updated = tree.lock();
    assert_ne!(updated, previous);
    silent(tree.command("check"));
    tree.write("src/report.bw", "pub fn show() { missing() }");
    reject(
        tree.command("lock"),
        1,
        &["BW003", "unknown function", "src/report.bw"],
    );
    assert_eq!(tree.lock(), updated);
    assert!(!fs::read_dir(&tree.0).unwrap().any(|entry| {
        entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .ends_with(".tmp")
    }));
}

#[test]
fn lock_rejects_missing_malformed_unsupported_and_tampered_entries() {
    let tree = Tree::example();
    let original = String::from_utf8(tree.lock()).unwrap();
    let path = tree.0.join("Blackwall.lock");
    fs::remove_file(&path).unwrap();
    reject(tree.command("check"), 2, &["missing", "bwc lock DIR"]);
    assert!(!path.exists());
    let std_hash = original.rsplit_once("sha256 = \"").unwrap().1;
    let invalid = [
        original.replace("format = 1", "format = 2"),
        "invalid TOML".into(),
        format!(
            "{original}\n[[std]]\nmodule = \"math\"\nsha256 = \"{}\"\n",
            "0".repeat(64)
        ),
        original.replace(std_hash, &format!("{}\"\n", "0".repeat(64))),
        format!("{original}unknown = true\n"),
    ];
    for invalid in invalid {
        tree.write("Blackwall.lock", &invalid);
        reject(tree.command("run"), 2, &["Blackwall.lock", "bwc lock DIR"]);
        assert_eq!(tree.lock(), invalid.as_bytes());
        silent(tree.command("lock"));
        assert_eq!(tree.lock(), original.as_bytes());
    }
}

#[test]
fn library_check_and_no_guest_execution_during_check_or_lock() {
    let lib = Tree::new();
    lib.write("Blackwall.toml", LIB);
    lib.write("src/lib.bw", "pub fn main(n: Int) -> Int { return n }");
    silent(lib.command("lock"));
    silent(lib.command("check"));
    reject(lib.command("run"), 2, &["cannot run a library"]);

    let app = Tree::project();
    app.write("src/main.bw", "fn main() { print(7); let n = 1 / 0 }");
    silent(app.command("lock"));
    silent(app.command("check"));
    let output = app.command("run");
    assert_eq!(output.status.code(), Some(3));
    assert_eq!(output.stdout, b"7\n");
}

#[test]
fn trap_frames_and_related_declarations_have_their_own_source() {
    let tree = Tree::project();
    tree.write("src/main.bw", "import self::s\nfn main() { s::boom() }\n");
    tree.write(
        "src/s.bw",
        "import std::math\npub fn boom() { math::abs(-9223372036854775808) }\n",
    );
    silent(tree.command("lock"));
    reject(
        tree.command("run"),
        3,
        &[
            "std::math:12:",
            "std::math::abs",
            ".::s::boom at src/s.bw:2:",
            ".::main at src/main.bw:2:",
        ],
    );

    tree.write(
        "src/main.bw",
        "import self::s\nfn main() { let text = \"é\"; s::secret() }\n",
    );
    tree.write("src/s.bw", "fn secret() {}\n");
    reject(
        tree.command("lock"),
        1,
        &[
            "src/main.bw:2:32",
            "private",
            "previous declaration at src/s.bw:1:4",
        ],
    );
    tree.write("src/s.bw", b"// \xc3\xa9\n\xff");
    reject(
        tree.command("lock"),
        2,
        &["src/s.bw:2:1", "not valid UTF-8"],
    );
}

#[test]
fn edits_to_dependencies_manifests_and_aliases_stale_the_lock() {
    let tree = Tree::example();
    let root = fs::read_to_string(tree.0.join("Blackwall.toml")).unwrap();
    let dep_manifest = "packages/inventory/Blackwall.toml";
    let dep_source = "packages/inventory/src/lib.bw";
    for file in [dep_manifest, dep_source] {
        let previous = fs::read_to_string(tree.0.join(file)).unwrap();
        let comment = if file.ends_with(".bw") { "//" } else { "#" };
        tree.write(file, format!("{previous}{comment} bumped\n"));
        reject(tree.command("check"), 2, &["stale"]);
        silent(tree.command("lock"));
    }
    let main = fs::read_to_string(tree.0.join("src/main.bw")).unwrap();
    tree.write("Blackwall.toml", root.replace("inventory = {", "stock = {"));
    tree.write(
        "src/main.bw",
        main.replace("dep::inventory", "dep::stock as inventory"),
    );
    reject(tree.command("check"), 2, &["stale"]);
    silent(tree.command("lock"));
    silent(tree.command("check"));
}

#[test]
fn extern_declarations_are_checked_and_locked_before_cli_run_rejects_them() {
    let tree = Tree::project();
    tree.write(
        "src/main.bw",
        "extern fn unused()\nfn main() { print(27) }\n",
    );
    silent(tree.command("lock"));
    let lock = tree.lock();
    silent(tree.command("check"));
    reject(tree.command("run"), 2, &["unlinked extern declarations"]);
    assert_eq!(tree.lock(), lock);
    silent(execute("check", &tree.0.join("src/main.bw")));
    reject(
        execute("run", &tree.0.join("src/main.bw")),
        2,
        &["unlinked extern declarations"],
    );
}
