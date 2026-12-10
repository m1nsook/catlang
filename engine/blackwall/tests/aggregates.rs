use blackwall::{Category, Limits, Runtime, State, compile};

fn run(source: &str, limits: Limits) -> Result<String, blackwall::Error> {
    let program = compile(source.as_bytes())?;
    let mut out = Vec::new();
    Runtime::new(&program, limits).invoke(&mut out)?;
    Ok(String::from_utf8(out).unwrap())
}

fn stress() -> Limits {
    Limits {
        gc_interval: 1,
        ..Limits::default()
    }
}

#[test]
fn optional_arrays_and_recursive_nominal_values_under_stress() {
    let source = r#"
struct Graph {
    var neighbours: Array<Link?>
}
struct Link {
    let target: Graph
}
fn make(link: Graph) -> Link { return new Link(target: link) }
fn set(items: Array<Int64>, index: Int) { items[index] = 7 }
fn identity(x: Array<Array<Int>>) -> Array<Array<Int64>> { return x }
fn fallback() -> Int { print("fallback"); return 3 }
fn main() {
    let graph = new Graph(neighbours: [null])
    graph.neighbours[0] = some(make(graph))
    let link = unwrap(graph.neighbours[0])
    let alias = link.target.neighbours
    push(alias, null)
    print(len(graph.neighbours))
    print(is_null(alias[1]))
    let numbers: Array<Int>=[]
    let matrix = identity([numbers])
    push(numbers, 4)
    set(matrix[0], 0)
    let a: Int? = null
    let b = pop(numbers)
    print(a ?? b ?? fallback())
    print(pop(numbers) ?? fallback())
    let unit: Unit? = some(print("unit"))
    print(is_null(unit))
}
"#;
    assert_eq!(
        run(source, stress()).unwrap(),
        "2\ntrue\n7\nfallback\n3\nunit\nfalse\n"
    );
}

#[test]
fn evaluates_receivers_indices_and_fields_once_in_written_order() {
    let source = r#"
struct Pair { let first: Int; var second: Int }
fn mark(n: Int) -> Int { print(n); return n }
fn obtain(a: Array<Int>) -> Array<Int> { print("receiver"); return a }
fn marker() -> Status { return Status.Ready }
enum Status { Ready; Busy }
fn main() {
    let pair = new Pair(second: mark(2), first: mark(1))
    let alias = pair
    alias.second = 3
    print(pair.second)
    let a = [0]
    obtain(a)[mark(0)] = mark(4)
    print(a[0])
    print(marker() == Status.Ready)
    print(marker() != Status.Busy)
}
"#;
    assert_eq!(
        run(source, stress()).unwrap(),
        "2\n1\n3\nreceiver\n0\n4\n4\ntrue\ntrue\n"
    );
    let program = compile(
        b"fn rhs() -> Int { print(42); return 0 } fn main() { let a = [1]; a[-1] = rhs() }",
    )
    .unwrap();
    let mut out = Vec::new();
    let error = program.run(&mut out).unwrap_err();
    assert_eq!(error.category, Category::Trap);
    assert!(error.message.contains("index out of bounds"));
    assert_eq!(out, b"42\n");
}

#[test]
fn rejects_ill_typed_aggregate_operations() {
    for (declarations, code, message) in [
        ("", "let x = null", "expected optional"),
        ("", "let x: Int? = 1", "expected Int?"),
        ("", "let x = some(some(1))", "structural type"),
        ("", "let x = some(1) ?? false", "expected Int"),
        ("", "let x = is_null(1)", "optional value"),
        ("", "let x = []", "expected array type"),
        ("", "let x = [null]", "expected optional"),
        ("", "let x = [1, true]", "expected Int"),
        ("", "let x = [1]; print(x[true])", "expected Int"),
        ("", "let x = [1]; x[0] = true", "expected Int"),
        ("", "let x: Array<Int?> = []; pop(x)", "structural type"),
        (
            "",
            "let x: Array<Int8> = [1]; let y: Array<Int> = x",
            "expected Array<Int>",
        ),
        ("struct A {}", "", "at least one field"),
        ("enum A {}", "", "at least one variant"),
        ("struct A { let x: Int; var x: Int }", "", "duplicate"),
        ("enum A { X; X }", "", "duplicate"),
        ("enum A { X } struct A { let x: Int }", "", "duplicate"),
        ("enum A { X } fn A() {}", "", "duplicate"),
        (
            "struct A { let x: Int }",
            "let x = new A()",
            "missing field",
        ),
        (
            "struct A { let x: Int }",
            "let x = new A(y: 1)",
            "unknown field",
        ),
        (
            "struct A { let x: Int }",
            "let x = new A(x: 1, x: 2)",
            "duplicate",
        ),
        (
            "struct A { let x: Int }",
            "let x = new A(x: true)",
            "expected Int",
        ),
        (
            "struct A { let x: Int }",
            "let x = new A(x: 1); x.x = 2",
            "immutable field",
        ),
        (
            "struct A { let x: Int }",
            "let A = 1; let x = new A(x: 1)",
            "shadowed",
        ),
        (
            "enum A { X } enum B { X }",
            "print(A.X == B.X)",
            "expected A",
        ),
        ("enum A { X }", "print(A.X < A.X)", "does not accept"),
        ("enum A { X }", "let x = A.Y", "unknown enum variant"),
        ("enum A { X }", "let A = 1; let x = A.X", "field receiver"),
        ("", "let x = [1]; print(f\"{x}\")", "printable scalar"),
        ("", "let x = some(1); print(f\"{x}\")", "printable scalar"),
    ] {
        let source = format!("{declarations}\nfn main() {{ {code} }}");
        let error = run(&source, stress()).unwrap_err();
        assert_eq!(error.category, Category::Semantic, "{source}: {error}");
        assert!(error.message.contains(message), "{source}: {error}");
    }
    for source in [
        "fn main() { let x: Int?? = null }",
        "enum A { X(Int) } fn main() {}",
        "fn main() { [1,] }",
    ] {
        assert_eq!(
            run(source, stress()).unwrap_err().category,
            Category::Syntax,
            "{source}"
        );
    }
}

#[test]
fn tiny_heap_limits_reclaim_cycles_but_cumulative_limits_still_trap() {
    let source = r#"
struct Node { var peers: Array<Node?> }
fn make() -> Node { return new Node(peers: [null]) }
fn main() {
    var n = 0
    while n < 40 {
        let node = make()
        node.peers[0] = some(node)
        n = n + 1
    }
    print(n)
}
"#;
    let limits = Limits {
        heap_slots: 2,
        ..stress()
    };
    assert_eq!(run(source, limits).unwrap(), "40\n");
    for (limits, message) in [
        (
            Limits {
                heap_slots: 1,
                ..limits
            },
            "heap",
        ),
        (
            Limits {
                heap_bytes: 0,
                ..limits
            },
            "heap",
        ),
        (
            Limits {
                gc_work: 0,
                ..limits
            },
            "collection work",
        ),
        (
            Limits {
                allocation_bytes: 1024,
                ..limits
            },
            "allocation",
        ),
    ] {
        let program = compile(source.as_bytes()).unwrap();
        let mut runtime = Runtime::new(&program, limits);
        for _ in 0..2 {
            let error = runtime.invoke(&mut Vec::new()).unwrap_err();
            assert_eq!(error.category, Category::Trap);
            assert!(error.message.contains(message), "{error}");
            assert_eq!(runtime.state(), State::Ready);
        }
    }
}

#[test]
fn pending_operands_caller_locals_and_aggregate_results_are_roots() {
    let source = r#"
struct Pair { let first: Array<Int>; let second: Array<Int> }
fn make(n: Int) -> Array<Int> {
    let t = [0]
    push(t, n)
    return t
}
fn main() {
    let held = [9]
    let pair = new Pair(first: make(1), second: make(2))
    let outer = [pair]
    print(outer[0].first[1])
    print(pair.second[1])
    print(held[0])
}
"#;
    // Exercise allocations during the two initializers while the first
    // argument is on the caller's operand stack and held is in caller locals.
    assert_eq!(run(source, stress()).unwrap(), "1\n2\n9\n");
}

#[test]
fn unwrap_and_bounds_traps_remain_structured() {
    for (source, message) in [
        (
            "fn main() { let x: Int? = null; print(unwrap(x)) }",
            "unwrap null",
        ),
        (
            "fn main() { let x: Array<Int> = []; print(x[0]) }",
            "out of bounds",
        ),
        (
            "fn main() { print([1][9223372036854775807]) }",
            "out of bounds",
        ),
    ] {
        let error = run(source, stress()).unwrap_err();
        assert_eq!(error.category, Category::Trap);
        assert!(error.message.contains(message));
        assert_eq!(error.frames[0].function, "main");
    }
}

#[test]
fn generated_type_and_postfix_depth_limits() {
    let mut seed = 1729u32;
    for _ in 0..36 {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let count = 129 + (seed as usize % 100);
        for source in [
            format!(
                "fn main() {{ let x: {}Int{} = [] }}",
                "Array<".repeat(count),
                ">".repeat(count)
            ),
            format!("fn main() {{ let x = a{} }}", "[0]".repeat(count)),
            format!(
                "fn main() {{ let x = {}1{} }}",
                "[".repeat(count),
                "]".repeat(count)
            ),
            format!("fn main() {{ let x = {}0 }}", "some(1) ?? ".repeat(count)),
        ] {
            let error = run(&source, stress()).unwrap_err();
            assert_eq!(error.category, Category::Syntax, "{error}");
            assert!(error.message.contains("nesting limit"));
        }
    }
    let count = 120;
    let source = format!(
        "fn main() {{ let x: {}Int{} = [] }}",
        "Array<".repeat(count),
        ">".repeat(count)
    );
    compile(source.as_bytes()).unwrap();
    let source = format!(
        "fn main() {{ let x = {}1{} }}",
        "[".repeat(count),
        "]".repeat(count)
    );
    assert!(run(&source, stress()).is_ok());
}

#[test]
fn exact_dispatch_frame_operand_and_collection_boundaries() {
    let defaults = Limits::default();
    for (source, exact, below, diagnostic) in [
        (
            "fn main() { print(1) }",
            Limits {
                instructions: 5,
                ..defaults
            },
            Limits {
                instructions: 4,
                ..defaults
            },
            "instruction budget",
        ),
        (
            "fn f() {} fn main() { f() }",
            Limits {
                call_frames: 2,
                ..defaults
            },
            Limits {
                call_frames: 1,
                ..defaults
            },
            "call frame",
        ),
        (
            "fn main() { print(1 + 2) }",
            Limits {
                operands: 2,
                ..defaults
            },
            Limits {
                operands: 1,
                ..defaults
            },
            "operand stack",
        ),
        (
            "fn main() { { let x: Array<Int> = [] } { let y: Array<Int> = [] } }",
            Limits {
                gc_work: 5,
                ..stress()
            },
            Limits {
                gc_work: 4,
                ..stress()
            },
            "collection work",
        ),
    ] {
        run(source, exact).unwrap();
        let error = run(source, below).unwrap_err();
        assert_eq!(error.category, Category::Trap);
        assert!(error.message.contains(diagnostic));
    }
}

#[test]
fn failed_host_output_releases_cyclic_invocations() {
    struct Reject(usize);
    impl std::io::Write for Reject {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            if bytes.len() > self.0 {
                Err(std::io::Error::other("closed"))
            } else {
                self.0 -= bytes.len();
                Ok(bytes.len())
            }
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let program = compile(include_bytes!("../examples/m1.bw")).unwrap();
    let mut runtime = Runtime::new(&program, stress());
    let error = runtime
        .invoke(&mut Reject(b"Count: 4\n".len()))
        .unwrap_err();
    assert_eq!(error.category, Category::Host);
    assert_eq!(runtime.state(), State::Ready);
    let mut out = Vec::new();
    runtime.invoke(&mut out).unwrap();
    let mut other_out = Vec::new();
    Runtime::new(&program, stress())
        .invoke(&mut other_out)
        .unwrap();
    assert_eq!(out, other_out);
}
