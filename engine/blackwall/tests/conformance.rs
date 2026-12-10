use std::io::{self, Write};

use blackwall::{Category, Limits, Runtime, Span, State, compile};

fn output(source: &str) -> String {
    let mut stdout = Vec::new();
    compile(source.as_bytes())
        .unwrap()
        .run(&mut stdout)
        .unwrap();
    String::from_utf8(stdout).unwrap()
}

#[test]
fn canonical_example() {
    assert_eq!(
        output(include_str!("../examples/hello.bw")),
        "Blackwall\n3\n"
    );
}

#[test]
fn calls_scopes_and_left_to_right_evaluation() {
    assert_eq!(
        output(
            r#"
fn main() {
    let value = 2
    {
        let value = value + 3
        print(value)
    }
    print(value)
    print(sum(mark(1), mark(2)))
    print(fact(5))
    take_unit(print("unit"))
}
fn take_unit(u: Unit) -> Unit { return u }
fn mark(x: Int) -> Int { print(x); return x }
fn sum(x: Int, y: Int) -> Int { return x + y }
fn fact(n: Int) -> Int {
    if n <= 1 { return 1 }
    else { return n * fact(n - 1) }
}
"#
        ),
        "5\n2\n1\n2\n3\n120\nunit\n"
    );
}

#[test]
fn strings_precedence_and_short_circuit() {
    assert_eq!(
        output(
            r#"
fn main() {
    print("ą\n\t\r\"\\" + "界")
    print("é" != "é")
    print(false && (1 / 0 == 0))
    print(true || (1 / 0 == 0))
    print(true && !false)
    print(false || false)
    print((
        8 / 2 * 2 - 3 - 1 + 07
    ))
    print(-7 / 3)
    print(-0009223372036854775808)
    if false {} else if 1 < 2 && 3 > 2 && 4 >= 4 { print(true) }
}"#
        ),
        "ą\n\t\r\"\\界\ntrue\nfalse\ntrue\ntrue\nfalse\n11\n-2\n-9223372036854775808\ntrue\n"
    );
}

fn reject(source: &[u8], category: Category, message: &str) -> blackwall::Error {
    let error = compile(source).err().expect("expected rejection");
    assert_eq!(error.category, category, "{source:?}");
    assert!(error.message.contains(message), "{error}");
    assert!(error.span.end <= source.len());
    error
}

#[test]
fn lexical_and_syntax_errors() {
    for (source, message) in [
        ("fn main() { print(1) print(2) }", "expected a newline"),
        ("fn main() { print(1 +\n 2) }\n garbage", "expected 'fn'"),
        ("fn main() { let x = 1 +\n 2 }", "expected an expression"),
        ("fn main() { if true {}; else {} }", "expected a statement"),
        ("fn main() { print(1,) }", "expected an expression"),
        ("fn main() { x }", "expected '('"),
        ("fn main() { print(true & false) }", "doubled"),
        ("fn main() { print(\"\\x\") }", "unsupported string escape"),
        ("fn main() { print(\"x\n\") }", "unterminated"),
        ("fn main() { }\r", "isolated carriage"),
        ("// comment\rfn main() {}", "isolated carriage"),
        ("fn main() { å() }", "unexpected character"),
    ] {
        reject(source.as_bytes(), Category::Syntax, message);
    }
    let error = reject(b"fn main() {\r\n\xff}", Category::Input, "UTF-8");
    assert_eq!(error.span, Span { start: 13, end: 14 });
    assert_eq!(
        output("fn main() {\r\n // comment\r\n print(3)\r\n}"),
        "3\n"
    );
}

#[test]
fn semantic_errors_including_unreachable_code() {
    for (source, message) in [
        ("fn main() { unknown() }", "unknown function"),
        ("fn main() { print(x) }", "unknown binding"),
        ("fn main() {} fn main() {}", "duplicate declaration"),
        (
            "fn main() { let x = 1; let x = 2 }",
            "duplicate declaration",
        ),
        (
            "fn f(x: Int) { let x = 2 } fn main() {}",
            "duplicate declaration",
        ),
        ("fn main() { let x: Bool = 1 }", "expected Bool"),
        ("fn main() { let x = 1; x = 2 }", "immutable"),
        ("fn main() { var x = 1; x = true }", "expected Int"),
        ("fn main() { if 1 {} }", "expected Bool"),
        ("fn main() { while 1 {} }", "expected Bool"),
        ("fn f(x: Int) {} fn main() { f(true) }", "expected Int"),
        ("fn f(x: Int) {} fn main() { f() }", "expected 1 arguments"),
        ("fn f() -> Int { return true } fn main() {}", "expected Int"),
        ("fn f() -> Int { return } fn main() {}", "expected Int"),
        (
            "fn f() -> Int { while true { return 1 } } fn main() {}",
            "without returning",
        ),
        (
            "fn f() -> Int { if true { return 1 } } fn main() {}",
            "without returning",
        ),
        ("fn main() { return; unknown() }", "unknown function"),
        ("fn main() { let main = 1; main() }", "not callable"),
        ("fn main() { let print = 1 }", "reserved"),
        ("fn Int() {} fn main() {}", "reserved"),
        ("fn f(Unit: Int) {} fn main() {}", "reserved"),
        ("fn main(a: Int) {}", "main must"),
        ("fn main() -> Int { return 1 }", "main must"),
        ("fn other() {}", "missing main"),
        ("fn main() { print(print(1)) }", "expects Int"),
        ("fn main() { print(\"a\" < \"b\") }", "does not accept"),
        (
            "fn main() { print(print(1) == print(2)) }",
            "does not accept",
        ),
        (
            "fn main() { print(9223372036854775808) }",
            "outside Int range",
        ),
        (
            "fn main() { print(-(9223372036854775808)) }",
            "outside Int range",
        ),
        (
            "fn main() { print(-9223372036854775809) }",
            "outside Int range",
        ),
    ] {
        reject(source.as_bytes(), Category::Semantic, message);
    }
    let source = "fn main() {\n let x = 1\n let x = 2\n}";
    let error = reject(source.as_bytes(), Category::Semantic, "duplicate");
    assert_eq!(error.span.line_column(source), (3, 6));
    assert_eq!(error.related.unwrap().line_column(source), (2, 6));
}

#[test]
fn frontend_resource_limits() {
    reject(
        &vec![b' '; blackwall::MAX_SOURCE_BYTES + 1],
        Category::Input,
        "source exceeds",
    );
    reject(
        ";".repeat(100_001).as_bytes(),
        Category::Syntax,
        "token limit",
    );
    for expression in [
        "!".repeat(512) + "true",
        "1 + ".repeat(512) + "1",
        "(".repeat(512) + "1" + &")".repeat(512),
    ] {
        reject(
            format!("fn main() {{ let x = {expression} }}").as_bytes(),
            Category::Syntax,
            "nesting limit",
        );
    }
    let source = format!(
        "fn main() {{ let x = {}1{} }}",
        "(".repeat(120),
        ")".repeat(120)
    );
    compile(source.as_bytes()).unwrap();
    let source = format!("fn main() {{ {} {} }}", "{".repeat(120), "}".repeat(120));
    compile(source.as_bytes()).unwrap();
}

#[test]
fn checked_arithmetic_and_guest_frames() {
    for (expr, message) in [
        ("9223372036854775807 + 1", "overflow"),
        ("-9223372036854775808 - 1", "overflow"),
        ("-9223372036854775808 * -1", "overflow"),
        ("-9223372036854775808 / -1", "overflow"),
        ("--9223372036854775808", "overflow"),
        ("1 / 0", "division by zero"),
    ] {
        let source = format!("fn main() {{ calc() }}\nfn calc() {{ print({expr}) }}");
        let error = compile(source.as_bytes())
            .unwrap()
            .run(&mut Vec::new())
            .unwrap_err();
        assert_eq!(error.category, Category::Trap);
        assert!(error.message.contains(message));
        assert_eq!(&source[error.span.start..error.span.end], expr);
        assert_eq!(error.span.line_column(&source), (2, 19));
        assert_eq!(
            error
                .frames
                .iter()
                .map(|frame| frame.function.as_str())
                .collect::<Vec<_>>(),
            ["calc", "main"]
        );
        assert_eq!(error.frames[1].span.line_column(&source), (1, 13));
    }
}

#[test]
fn configurable_limits_reset_after_traps() {
    let defaults = Limits::default();
    for (source, limits, message) in [
        (
            "fn main() { while true {} }",
            Limits {
                instructions: 20,
                ..defaults
            },
            "instruction budget",
        ),
        (
            "fn main() { main() }",
            Limits {
                call_frames: 4,
                ..defaults
            },
            "call frame",
        ),
        (
            "fn main() { print(1 + 2) }",
            Limits {
                operands: 1,
                ..defaults
            },
            "operand stack",
        ),
        (
            "fn main() { let x = 1 }",
            Limits {
                allocation_bytes: 0,
                ..defaults
            },
            "allocation",
        ),
        (
            r#"fn main() { print("one" + "two") }"#,
            Limits {
                allocation_bytes: 0,
                ..defaults
            },
            "allocation",
        ),
    ] {
        let program = compile(source.as_bytes()).unwrap();
        let mut vm = Runtime::new(&program, limits);
        for _ in 0..2 {
            let error = vm.invoke(&mut Vec::new()).unwrap_err();
            assert_eq!(error.category, Category::Trap);
            assert!(error.message.contains(message));
            assert_eq!(vm.state(), State::Ready);
        }
    }
}

struct FailedOutput;

impl Write for FailedOutput {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::ErrorKind::BrokenPipe.into())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn host_failure_cleanup_independent_instances_and_close() {
    let program = compile(b"fn main() { show() } fn show() { print(true) }").unwrap();
    let mut first = Runtime::new(&program, Limits::default());
    let mut second = Runtime::new(&program, Limits::default());
    let error = first.invoke(&mut FailedOutput).unwrap_err();
    assert_eq!(error.category, Category::Host);
    assert_eq!(error.frames[0].function, "show");
    assert_eq!(first.state(), State::Ready);
    let mut bytes = Vec::new();
    first.invoke(&mut bytes).unwrap();
    first.close();
    first.close();
    assert_eq!(first.state(), State::Closed);
    assert_eq!(
        first.invoke(&mut bytes).unwrap_err().category,
        Category::Internal
    );
    second.invoke(&mut bytes).unwrap();
    assert_eq!(bytes, b"true\ntrue\n");
}

#[test]
fn host_unwind_faults_runtime() {
    struct PanickingOutput;
    impl Write for PanickingOutput {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            panic!("host panic");
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let program = compile(b"fn main() { print(1) }").unwrap();
    let mut vm = Runtime::new(&program, Limits::default());
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        vm.invoke(&mut PanickingOutput)
    }));
    assert!(result.is_err());
    assert_eq!(vm.state(), State::Faulted);
    assert_eq!(
        vm.invoke(&mut Vec::new()).unwrap_err().category,
        Category::Internal
    );
    vm.close();
    assert_eq!(vm.state(), State::Closed);
}
