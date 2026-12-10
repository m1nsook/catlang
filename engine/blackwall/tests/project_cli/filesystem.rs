use super::super::*;

fn dependency(path: &str) -> String {
    format!("{APP}\n[dependencies]\nlibrary = {{ path = '{path}', version = '0.1.0' }}\n")
}

#[test]
fn rejected_paths_and_manifest_values() {
    let tree = Tree::project();
    for path in [
        "../escape",
        "/absolute",
        "c:/drive",
        "//server/share",
        "some\\backslash",
        "abc//def",
        "abc/",
        "con",
        "a/lpt1",
        "a.",
        "a ",
        "a/b:c",
        "Ä",
        "Mixed",
        "",
    ] {
        tree.write("Blackwall.toml", dependency(path));
        reject(tree.command("lock"), 2, &["dependency 'library'"]);
    }
    tree.write("Blackwall.toml", dependency("."));
    reject(tree.command("lock"), 2, &["self-dependency"]);
    for manifest in [
        format!("{APP}unknown = 1\n"),
        format!("{APP}version = \"0.1.0\"\n"),
        format!("{APP}\n[unknown]\na = \"b\"\n"),
        APP.replace("0.1.0", "00.1.0"),
        APP.replace("0.1.0", "4294967296.1.0"),
        APP.replace("0.1.0", "0.1.0-alpha"),
        APP.replace("\"0.1.0\"", "1"),
        APP.replace("\"app\"", "\"exe\""),
        APP.replace("example", "bad-"),
        format!("{APP}\n[dependencies]\nLibrary = {{ path = 'lib', version = '0.1.0' }}\n"),
        format!("{APP}\n[dependencies]\nl = {{path = 'lib', version = '0.1.0', extra = 0}}\n"),
        format!("{APP}\n[dependencies]\nl = '0.1.0'\n"),
    ] {
        tree.write("Blackwall.toml", &manifest);
        reject(tree.command("lock"), 2, &["Blackwall.toml"]);
    }
}

#[test]
fn exact_case_overlap_nonregular_paths_and_version_mismatch() {
    let tree = Tree::project();
    tree.write("Blackwall.toml", dependency("library"));
    tree.write("Library/Blackwall.toml", LIB);
    reject(tree.command("lock"), 2, &["case mismatch"]);
    fs::rename(tree.0.join("Library"), tree.0.join("temporary")).unwrap();
    fs::rename(tree.0.join("temporary"), tree.0.join("library")).unwrap();
    tree.write("library/Blackwall.toml", LIB.replace("0.1.0", "0.1.1"));
    reject(
        tree.command("lock"),
        2,
        &["requires version 0.1.0", "found 0.1.1"],
    );
    tree.write("library/Blackwall.toml", APP);
    reject(tree.command("lock"), 2, &["must identify a library"]);
    tree.write("Blackwall.toml", dependency("src/nested"));
    tree.write("src/nested/Blackwall.toml", LIB);
    reject(tree.command("lock"), 2, &["overlaps source directory"]);
    tree.write("Blackwall.toml", APP);
    tree.write("src/main.bw", "import self::module\nfn main() {}");
    tree.write("src/Module.bw", "");
    reject(tree.command("lock"), 2, &["case mismatch"]);
    fs::remove_file(tree.0.join("src/Module.bw")).unwrap();
    fs::create_dir(tree.0.join("src/module.bw")).unwrap();
    reject(tree.command("lock"), 2, &["expected a regular file"]);
    tree.write("src/main.bw", "fn main() {}");
    fs::create_dir(tree.0.join("Blackwall.lock")).unwrap();
    reject(
        tree.command("lock"),
        2,
        &["expected a regular file", "Blackwall.lock"],
    );
}

#[test]
fn dependency_cycle_chain_is_stable_and_unused_roots_are_checked() {
    let tree = Tree::project();
    tree.write("Blackwall.toml", dependency("a"));
    tree.write(
        "a/Blackwall.toml",
        format!("{LIB}\n[dependencies]\nb = {{ path = '../b', version = '0.1.0' }}"),
    );
    tree.write(
        "b/Blackwall.toml",
        format!("{LIB}\n[dependencies]\nback = {{ path = '../a', version = '0.1.0' }}"),
    );
    reject(
        tree.command("lock"),
        2,
        &["package dependency cycle", "a --b--> b", "b --back--> a"],
    );
    tree.write("a/src/lib.bw", "");
    tree.write("b/Blackwall.toml", LIB);
    tree.write("b/src/lib.bw", "fn broken() { bad() }");
    reject(
        tree.command("lock"),
        1,
        &["b/src/lib.bw", "unknown function"],
    );
}

#[cfg(any(unix, windows))]
#[test]
fn redirected_manifest_source_dependency_and_lock_are_rejected() {
    #[cfg(unix)]
    fn link(target: &Path, link: &Path, _: bool) -> std::io::Result<()> {
        std::os::unix::fs::symlink(target, link)
    }
    #[cfg(windows)]
    fn link(target: &Path, link: &Path, dir: bool) -> std::io::Result<()> {
        use std::os::windows::fs::{symlink_dir, symlink_file};
        if dir {
            symlink_dir(target, link)
        } else {
            symlink_file(target, link)
        }
    }

    let tree = Tree::project();
    let outside = Tree::project();
    for (relative, target, dir) in [
        ("src/main.bw", "src/main.bw", false),
        ("Blackwall.toml", "Blackwall.toml", false),
        ("library", ".", true),
        ("Blackwall.lock", "Blackwall.toml", false),
    ] {
        let path = tree.0.join(relative);
        if path.is_file() {
            fs::remove_file(&path).unwrap();
        }
        if let Err(error) = link(&outside.0.join(target), &path, dir) {
            #[cfg(windows)]
            if error.raw_os_error() == Some(1314) {
                eprintln!("SKIP Windows symlink cases: SeCreateSymbolicLinkPrivilege unavailable");
                if std::env::var_os("GITHUB_ACTIONS").is_some() {
                    eprintln!(
                        "::notice title=Filesystem coverage::Windows symbolic link cases skipped because the runner lacks SeCreateSymbolicLinkPrivilege"
                    );
                }
                return;
            }
            panic!("could not create test symlink: {error}");
        }
        if dir {
            tree.write("Blackwall.toml", dependency("library"));
        }
        reject(tree.command("lock"), 2, &["symlink or reparse point"]);
        #[cfg(windows)]
        if dir {
            fs::remove_dir(&path).unwrap();
        } else {
            fs::remove_file(&path).unwrap();
        }
        #[cfg(unix)]
        fs::remove_file(&path).unwrap();
        tree.write("Blackwall.toml", APP);
        tree.write("src/main.bw", "fn main() {}");
    }
    #[cfg(windows)]
    if std::env::var_os("GITHUB_ACTIONS").is_some() {
        println!("::notice title=Filesystem coverage::Windows symbolic link cases exercised");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn case_fold_collision_is_rejected_even_with_exact_spelling_available() {
    let tree = Tree::project();
    tree.write("src/Main.bw", "");
    reject(tree.command("lock"), 2, &["case mismatch or collision"]);
}

#[cfg(windows)]
#[test]
fn windows_junctions_are_rejected() {
    let tree = Tree::project();
    let outside = Tree::new();
    outside.write("Blackwall.toml", LIB);
    outside.write("src/lib.bw", "");
    tree.write("Blackwall.toml", dependency("library"));
    let link = tree.0.join("library");
    let output = Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(&link)
        .arg(&outside.0)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "junction creation failed: {output:?}"
    );
    let result = tree.command("lock");
    fs::remove_dir(&link).unwrap();
    reject(result, 2, &["symlink or reparse point"]);
}

#[test]
fn normalized_dependency_aliases_share_one_package_and_nominal_type() {
    let tree = Tree::project();
    tree.write(
        "Blackwall.toml",
        format!("{APP}[dependencies]\nfirst = {{ path = './packages/lib', version = '0.1.0' }}\nsecond = {{ path = 'packages/unused/../lib', version = '0.1.0' }}"),
    );
    tree.write("packages/lib/Blackwall.toml", LIB);
    tree.write(
        "packages/lib/src/lib.bw",
        "pub struct Item { let n: Int }\npub fn get(item: Item) -> Int { return item.n }",
    );
    tree.write(
        "src/main.bw",
        "import dep::first\nimport dep::second\nfn main() { print(second::get(new first::Item(n: 8))) }",
    );
    silent(tree.command("lock"));
    let lock = String::from_utf8(tree.lock()).unwrap();
    assert_eq!(lock.matches("[[package]]").count(), 2);
    assert_eq!(lock.matches("path = \"packages/lib\"").count(), 3);
    assert_eq!(lock.matches("package = \"packages/lib\"").count(), 1);
    let result = tree.command("run");
    assert!(result.status.success(), "{result:?}");
    assert_eq!(result.stdout, b"8\n");
}

#[cfg(unix)]
#[test]
fn socket_at_a_source_path_is_rejected_before_opening() {
    use std::os::unix::net::UnixListener;

    let root = Path::new("/tmp").join(format!("bwc-socket-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let tree = Tree(root);
    tree.write("Blackwall.toml", APP);
    fs::create_dir(tree.0.join("src")).unwrap();
    let socket = UnixListener::bind(tree.0.join("src/main.bw")).unwrap();
    reject(
        tree.command("lock"),
        2,
        &["src/main.bw", "expected a regular file"],
    );
    drop(socket);
}
