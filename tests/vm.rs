
use catlang::{compile_vm, execute, execute_vm};

fn output(src: &str) -> String {
    let mut out = Vec::new();
    execute_vm(src, &mut out).unwrap();
    String::from_utf8(out).unwrap()
}

#[test]
fn recursion_matches_reference() {
    let mut reference = Vec::new();
    execute(include_str!("../examples/fibonacci.cat"), &mut reference).unwrap();
    assert_eq!(output(include_str!("../examples/typed.cat")).as_bytes(), reference.as_slice());
    assert_eq!(reference, b"55\n");
}

#[test]
fn branches_and_mutable_bindings() {
    assert_eq!(output(r#"
meow main() {
    kitten tail: paw = 0;
    zoomies tail < 3 { tail = tail + 1; }
    mrrp tail == 2 { mraow("wrong"); }
    mrrrp tail == 3 mew prrr { mraow("correct"); }
    hiss { mraow("wrong"); }
}
"#), "correct\n");
}

#[test]
fn type_errors_are_compile_errors_with_original_line() {
    let error = compile_vm("meow main() {\n kitten x: paw = \"bad\";\n}").err().unwrap();
    assert_eq!(error.span.unwrap().line, 2);
    assert!(error.message.contains("Semantic"));
}

#[test]
fn runtime_trap_has_original_line() {
    let err = execute_vm("meow main() {\n mraow(1 / 0);\n}", &mut Vec::new()).unwrap_err();
    assert_eq!(err.span.unwrap().line, 2);
    assert!(err.message.contains("Trap"));
}

#[test]
fn identifiers_are_not_type_aliases_outside_type_positions() {
    assert_eq!(output("meow main() { kitten paw: paw = 7; mraow(paw); }"), "7\n");
}

#[test]
fn strings_comments_and_interpolation_preserve_names() {
    assert_eq!(output(r#"meow main() {
        # meow mraow purr
        kitten name: whisker = "meow";
        mraow(f"purr {name}");
    }"#), "purr meow\n");
}

#[test]
fn native_float_execution() {
    assert_eq!(output("meow main() { kitten x: floof = 1.5; mraow(x + 0.5); }").trim().parse::<f64>().unwrap(), 2.0);
}

#[test]
fn dynamic_syntax_not_silently_reinterpreted() {
    assert!(compile_vm("x = 1; mraow(x);").is_err());
}
