use std::{
    path::{Path, PathBuf},
    process::{Command, Output},
};

fn bwc(action: &str, path: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_bwc"))
        .arg(action)
        .arg(path)
        .output()
        .unwrap()
}

#[test]
fn check_and_run_example() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/hello.bw");
    let checked = bwc("check", &path);
    assert!(checked.status.success());
    assert!(checked.stdout.is_empty() && checked.stderr.is_empty());
    let run = bwc("run", &path);
    assert!(run.status.success());
    assert_eq!(run.stdout, b"Blackwall\n3\n");
    assert!(run.stderr.is_empty());
}

struct Fixture(PathBuf);

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn exit_codes_and_diagnostics() {
    let usage = Command::new(env!("CARGO_BIN_EXE_bwc")).output().unwrap();
    assert_eq!(usage.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&usage.stderr).contains("usage: bwc <check|run> FILE"));
    let folder =
        Fixture(std::env::temp_dir().join(format!("blackwall-cli-{}", std::process::id())));
    std::fs::create_dir(&folder.0).unwrap();
    let path = folder.0.join("fixture with spaces.bw");
    assert_eq!(bwc("run", &path).status.code(), Some(2));
    for (source, action, status, detail) in [
        (
            b"fn main() {\n \xff\n}".as_slice(),
            "run",
            2,
            ":2:2: Input:",
        ),
        (
            b"fn main() {\n let x = true; x = 2\n}",
            "check",
            1,
            ":2:16: Semantic:",
        ),
        (b"fn main() {\n print(1 / 0)\n}", "check", 0, ""),
        (b"fn main() {\n print(1 / 0)\n}", "run", 3, ":2:8: Trap:"),
    ] {
        std::fs::write(&path, source).unwrap();
        let result = bwc(action, &path);
        assert_eq!(result.status.code(), Some(status));
        assert!(result.stdout.is_empty());
        let diagnostic = String::from_utf8(result.stderr).unwrap();
        assert!(diagnostic.contains(detail), "{diagnostic}");
        if status == 3 {
            assert!(diagnostic.contains("in main at"));
        }
    }
}

#[test]
fn diagnostics_include_multiple_errors_and_unicode_excerpt() {
    let folder =
        Fixture(std::env::temp_dir().join(format!("blackwall-diags-{}", std::process::id())));
    std::fs::create_dir(&folder.0).unwrap();
    let path = folder.0.join("diagnostics.bw");
    std::fs::write(
        &path,
        "fn main() {\n\tprint(f\"é {missing}\")\n}\nfn f() { print(unknown) }",
    )
    .unwrap();
    let output = bwc("check", &path);
    assert_eq!(output.status.code(), Some(1));
    let diagnostic = String::from_utf8(output.stderr).unwrap();
    assert_eq!(diagnostic.matches("[BW003]").count(), 2, "{diagnostic}");
    assert!(
        diagnostic.contains("  | \tprint(f\"é {missing}\")"),
        "{diagnostic}"
    );
    assert!(
        diagnostic.contains("  | \t           ^^^^^^^"),
        "{diagnostic}"
    );
}

#[test]
fn run_m1_scalar_example() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/m1-scalars.bw");
    let run = bwc("run", &path);
    assert!(run.status.success());
    assert_eq!(run.stdout, b"Count: 4\n1.6\n");
    assert!(run.stderr.is_empty());
}

#[test]
fn run_full_m1_example() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/m1.bw");
    let run = bwc("run", &path);
    assert!(run.status.success());
    assert_eq!(run.stdout, b"Count: 4\n1\n4\n1.5\nfalse\n");
    assert!(run.stderr.is_empty());
}

#[test]
fn hostile_nesting_exits_with_a_diagnostic_within_the_timeout() {
    use std::{
        process::Stdio,
        thread,
        time::{Duration, Instant},
    };

    let folder =
        Fixture(std::env::temp_dir().join(format!("blackwall-depth-{}", std::process::id())));
    std::fs::create_dir(&folder.0).unwrap();
    let path = folder.0.join("hostile.bw");
    for source in [
        format!(
            "fn main() {{ let x: {}Int{} = [] }}",
            "Array<".repeat(2500),
            ">".repeat(2500)
        ),
        format!(
            "fn main() {{ let x = {}1{} }}",
            "[".repeat(2500),
            "]".repeat(2500)
        ),
        format!("fn main() {{ let x = {}0 }}", "some(1) ?? ".repeat(2500)),
    ] {
        std::fs::write(&path, source).unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_bwc"))
            .arg("check")
            .arg(&path)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let start = Instant::now();
        loop {
            if let Some(status) = child.try_wait().unwrap() {
                assert_eq!(status.code(), Some(1));
                break;
            }
            if start.elapsed() > Duration::from_secs(10) {
                let _ = child.kill();
                let _ = child.wait();
                panic!("compiler did not reject adversarial depth within ten seconds");
            }
            thread::sleep(Duration::from_millis(10));
        }
    }
}
