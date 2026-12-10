use super::super::*;

fn pad_manifest(text: &str, len: usize) -> String {
    assert!(text.len() < len);
    format!("{text}#{}", "x".repeat(len - text.len() - 1))
}

#[test]
fn manifest_and_lock_read_byte_limits() {
    const MANIFEST: usize = 64 * 1024;
    const LOCK: usize = 4 * 1024 * 1024;
    let tree = Tree::project();
    tree.write("Blackwall.toml", pad_manifest(APP, MANIFEST));
    silent(tree.command("lock"));
    let original = tree.lock();
    tree.write("Blackwall.toml", pad_manifest(APP, MANIFEST + 1));
    reject(tree.command("lock"), 2, &["64 KiB"]);
    assert_eq!(tree.lock(), original);
    tree.write("Blackwall.toml", pad_manifest(APP, MANIFEST));

    tree.write("Blackwall.lock", vec![b' '; LOCK]);
    reject(tree.command("check"), 2, &["malformed", "bwc lock DIR"]);
    assert_eq!(tree.lock().len(), LOCK);
    tree.write("Blackwall.lock", vec![b' '; LOCK + 1]);
    reject(tree.command("check"), 2, &["exceeds 4 MiB"]);
    assert_eq!(tree.lock().len(), LOCK + 1);
    silent(tree.command("lock"));
    assert_eq!(tree.lock(), original);
}

#[test]
fn total_manifest_byte_limit_and_large_dependency_chain() {
    let tree = Tree::project();
    for i in 0..64 {
        let (manifest, base, prefix) = if i == 0 {
            ("Blackwall.toml".into(), APP, "")
        } else {
            tree.write(&format!("p{i}/src/lib.bw"), "");
            (format!("p{i}/Blackwall.toml"), LIB, "../")
        };
        let next = i + 1;
        let text = if i == 63 {
            base.into()
        } else {
            format!(
                "{base}[dependencies]\nnext = {{ path = '{prefix}p{next}', version = '0.1.0' }}\n"
            )
        };
        let limit = 64 * 1024 - usize::from(i == 63);
        tree.write(&manifest, pad_manifest(&text, limit));
    }
    // Under the total limit with every manifest individually bounded.
    silent(tree.command("lock"));
    tree.write("p63/Blackwall.toml", pad_manifest(LIB, 64 * 1024));
    silent(tree.command("lock"));
    let original = tree.lock();
    // One extra package byte above the aggregate limit, without exceeding a
    // single manifest limit.
    tree.write(
        "p63/Blackwall.toml",
        pad_manifest(
            &format!("{LIB}[dependencies]\ntail = {{ path = '../tail', version = '0.1.0' }}\n"),
            64 * 1024,
        ),
    );
    tree.write("tail/Blackwall.toml", LIB);
    tree.write("tail/src/lib.bw", "");
    reject(tree.command("lock"), 2, &["manifest data exceeds 4 MiB"]);
    assert_eq!(tree.lock(), original);
}

#[test]
fn filesystem_source_read_limit() {
    let tree = Tree::project();
    let limit = blackwall::MAX_SOURCE_BYTES;
    let start = "fn main() {}\n//";
    let mut source = format!("{start}{}", "x".repeat(limit - start.len()));
    tree.write("src/main.bw", &source);
    silent(tree.command("lock"));
    let prior = tree.lock();
    source.push('x');
    tree.write("src/main.bw", &source);
    reject(tree.command("lock"), 2, &["source exceeds 1 MiB"]);
    assert_eq!(tree.lock(), prior);
}
