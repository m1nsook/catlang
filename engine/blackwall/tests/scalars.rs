use blackwall::{Category, compile};

fn run(source: &str) -> Result<String, blackwall::Error> {
    let mut output = Vec::new();
    compile(source.as_bytes())?.run(&mut output)?;
    Ok(String::from_utf8(output).unwrap())
}

#[test]
fn canonical_aliases_literal_context_and_float_precision() {
    let source = r#"
fn narrow(x: Int8) -> Int8 { return x }
fn wide(x: Int64) -> Int { return x }
fn float(x: Float64) -> Float { return x }
fn main() {
    var i: Int8 = -128
    i = narrow(126 + 1)
    print(i)
    print(wide(-9223372036854775808))
    let unsigned: UInt64 = 18446744073709551615
    print(unsigned)
    let a: Float32 = 16777216.0 + 1.0
    print(a == Float32(16777216))
    print(float(16777216.0 + 1.0))
    print(-0.0)
    print(-0.0 == 0e0)
    print(UInt8(-0.9))
    print(Int8(-1.9))
}
"#;
    assert_eq!(
        run(source).unwrap(),
        "127\n-9223372036854775808\n18446744073709551615\ntrue\n16777217\n-0\ntrue\n0\n-1\n"
    );
}

#[test]
fn every_integer_type_enforces_its_bounds() {
    for (ty, min, max) in [
        ("Int8", -128, 127),
        ("Int16", -32768, 32767),
        ("Int32", -2147483648, 2147483647),
        ("Int", i64::MIN as i128, i64::MAX as i128),
        ("UInt8", 0, 255),
        ("UInt16", 0, 65535),
        ("UInt32", 0, u32::MAX as i128),
        ("UInt64", 0, u64::MAX as i128),
    ] {
        let source =
            format!("fn main() {{ let a: {ty} = {min}; let b: {ty} = {max}; print(a); print(b) }}");
        assert_eq!(run(&source).unwrap(), format!("{min}\n{max}\n"));

        for expression in [format!("{max} + 1"), format!("{min} - 1"), "1 / 0".into()] {
            let source = format!("fn main() {{ let x: {ty} = {expression} }}");
            assert_eq!(
                run(&source).unwrap_err().category,
                Category::Trap,
                "{source}"
            );
        }

        let outside = [format!("{}", max + 1), format!("{}", min - 1)];
        for expression in outside {
            let source = format!("fn main() {{ let x: {ty} = {expression} }}");
            assert_eq!(
                run(&source).unwrap_err().category,
                Category::Semantic,
                "{source}"
            );
        }
        if min < 0 {
            let source = format!("fn main() {{ let x: {ty} = {min} / -1 }}");
            assert_eq!(
                run(&source).unwrap_err().category,
                Category::Trap,
                "{source}"
            );
        }
    }
}

#[test]
fn rejects_mixed_types_and_malformed_literals() {
    for (statement, category) in [
        ("let x: UInt64 = -0", Category::Semantic),
        ("let x: Int8 = -(128)", Category::Semantic),
        ("let x: Float32 = 1", Category::Semantic),
        ("let x: Int = 1e0", Category::Semantic),
        ("let x: Float32 = 1e39", Category::Semantic),
        ("let x = 1e309", Category::Semantic),
        ("let x = 1e+", Category::Syntax),
        ("let x = Float(true)", Category::Semantic),
        ("let x = Int8(1, 2)", Category::Semantic),
        ("let x = Int8(1) == 1", Category::Semantic),
        ("let x = Int8(1) + 1", Category::Semantic),
        ("let x: Int8 = Int8(1 + Int8(1))", Category::Semantic),
    ] {
        let source = format!("fn main() {{ {statement} }}");
        assert_eq!(run(&source).unwrap_err().category, category, "{source}");
    }
}

#[test]
fn checked_conversions_and_finite_only_arithmetic() {
    for statement in [
        "print(Int(9223372036854775808.0))",
        "print(UInt64(18446744073709551616.0))",
        "print(UInt8(-1.0))",
        "print(Int8(128))",
        "print(Float32(1e39))",
        "print(1e308 * 2.0)",
        "let x: Float32 = 3e38 * 2.0",
        "print(1.0 / -0.0)",
    ] {
        let source = format!("fn main() {{ {statement} }}");
        assert_eq!(
            run(&source).unwrap_err().category,
            Category::Trap,
            "{source}"
        );
    }
    assert_eq!(
        run("fn main() { print(Int(-9223372036854775808.0)); print(UInt64(18446744073709549568.0)) }")
            .unwrap(),
        "-9223372036854775808\n18446744073709549568\n"
    );
}

#[test]
fn compile_diagnostics_bounds_independent_body_errors() {
    let mut source = String::from("fn main() {}\n");
    for id in 0..105 {
        source.push_str(&format!("fn f{id}() {{ print(missing) }}\n"));
    }
    let Err(errors) = blackwall::compile_diagnostics(source.as_bytes()) else {
        panic!("invalid program compiled");
    };
    assert_eq!(errors.len(), 100);
    for (line, error) in errors.iter().enumerate() {
        assert_eq!(error.category.code(), "BW003");
        assert_eq!(error.span.line_column(&source).0, line + 2);
        assert_eq!(&source[error.span.start..error.span.end], "missing");
    }
}

#[test]
fn interpolation_formats_scalars_and_preserves_legacy_strings() {
    let source = r#"
fn main() {
    let x: Float32 = -0.0
    let ok = true
    let name = "世界"
    print("{x}")
    print(f"{{{name}}} {ok} {x}\t\"end\"")
    print(f"")
}
"#;
    assert_eq!(run(source).unwrap(), "{x}\n{世界} true -0\t\"end\"\n\n");
}

#[test]
fn interpolation_rejects_bad_placeholders_and_charges_generated_text() {
    for (text, category) in [
        ("{missing}", Category::Semantic),
        ("{unit}", Category::Semantic),
        ("{ x }", Category::Syntax),
        ("{x+1}", Category::Syntax),
        ("{x", Category::Syntax),
        ("x}", Category::Syntax),
    ] {
        let source = format!("fn f() {{}} fn main() {{ let unit = f(); print(f\"{text}\") }}");
        assert_eq!(run(&source).unwrap_err().category, category, "{source}");
    }

    let program = compile(b"fn main() { print(f\"generated\") }").unwrap();
    let limits = blackwall::Limits {
        allocation_bytes: 0,
        ..blackwall::Limits::default()
    };
    let mut runtime = blackwall::Runtime::new(&program, limits);
    for _ in 0..2 {
        let error = runtime.invoke(&mut Vec::new()).unwrap_err();
        assert_eq!(error.category, Category::Trap);
        assert_eq!(runtime.state(), blackwall::State::Ready);
    }
}

#[test]
fn generated_numeric_and_interpolation_inputs_are_bounded() {
    let alphabet = ["0", "9", "e", ".", "+", "-", "{", "}", "x", "é", "[", "]"];
    let mut state = 0x3a67_9b24_u32;
    for size in (1..=32).cycle().take(512) {
        let mut fragment = String::new();
        for _ in 0..size {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            fragment.push_str(alphabet[(state >> 16) as usize % alphabet.len()]);
        }
        for argument in [fragment.clone(), format!("f\"{fragment}\"")] {
            let input = format!("fn main() {{ let x = 1; print({argument}) }}");
            match compile(input.as_bytes()) {
                Ok(program) => {
                    if let Err(error) = program.run(&mut Vec::new()) {
                        assert_eq!(error.category, Category::Trap, "{input}: {error}");
                    }
                }
                Err(error) => assert!(
                    matches!(error.category, Category::Syntax | Category::Semantic),
                    "{input}: {error}"
                ),
            }
        }
    }
}
