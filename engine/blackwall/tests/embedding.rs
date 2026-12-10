use std::{cell::Cell, rc::Rc};

use blackwall::{
    Category, State, compile, compile_library,
    embed::{Binding, FunctionInfo, Scalar, Session, SessionLimits, TypeId, TypeKind, ValueToken},
};

fn library(source: &str) -> blackwall::Program {
    compile_library(source.as_bytes()).unwrap()
}

fn foreign_type(program: &blackwall::Program, name: &str) -> TypeId {
    (0..program.type_count())
        .filter_map(|index| program.type_at(index))
        .find(|&id| {
            program
                .inspect_type(id)
                .unwrap()
                .identity
                .is_some_and(|identity| identity.name == name)
        })
        .unwrap()
}

fn export(program: &blackwall::Program, name: &str) -> FunctionInfo {
    program
        .exports()
        .find(|function| function.identity.name == name)
        .unwrap()
}

#[test]
fn links_exact_signatures_and_invokes_public_functions() {
    let source = "
        extern fn increment(value: Int64) -> Int
        extern fn unused()
        pub fn step(value: Int) -> Int { return increment(value) }
        fn private() {}
    ";
    let program = library(source);
    let other = library(source);
    let mut declarations = program.externs();
    let increment = declarations.next().unwrap();
    let unused = declarations.next().unwrap();
    let step = export(&program, "step");
    let calls = Rc::new(Cell::new(0));
    let link = |signature| {
        let calls = calls.clone();
        Binding {
            signature,
            callback: Box::new(move |context, arguments| {
                calls.set(calls.get() + 1);
                let Scalar::Int64(value) = context.read_scalar(arguments[0]).unwrap() else {
                    panic!("wrong argument")
                };
                Ok(context.create_scalar(Scalar::Int64(value + 1)).unwrap())
            }),
        }
    };
    let no_op = || Binding {
        signature: unused.clone(),
        callback: Box::new(|context, _| Ok(context.create_scalar(Scalar::Unit).unwrap())),
    };
    let limits = SessionLimits::default();
    assert!(Session::new(program.clone(), vec![link(increment.clone())], limits).is_err());
    assert!(
        Session::new(
            program.clone(),
            vec![link(increment.clone()), link(increment.clone())],
            limits
        )
        .is_err()
    );
    let mut surplus = increment.clone();
    surplus.identity.module = "other".into();
    assert!(Session::new(program.clone(), vec![link(surplus), no_op()], limits).is_err());
    assert!(
        Session::new(
            program.clone(),
            vec![link(other.externs().next().unwrap()), no_op()],
            limits
        )
        .is_err()
    );

    let mut session =
        Session::new(program.clone(), vec![no_op(), link(increment)], limits).unwrap();
    drop(declarations);
    drop(program);
    assert_eq!(calls.get(), 0);
    let arg = session.create_scalar(Scalar::Int64(41)).unwrap();
    let wrong = session.create_scalar(Scalar::Int32(41)).unwrap();
    assert!(session.invoke_export(&step.identity, &[], None).is_err());
    assert!(
        session
            .invoke_export(&step.identity, &[wrong], None)
            .is_err()
    );
    assert!(session.invoke_main(None).is_err());
    let mut private = step.identity.clone();
    private.name = "private".into();
    assert!(session.invoke_export(&private, &[], None).is_err());
    let answer = session.invoke_export(&step.identity, &[arg], None).unwrap();
    assert_eq!(session.read_scalar(answer).unwrap(), Scalar::Int64(42));
    assert_eq!(calls.get(), 1);
    session.close().unwrap();
    assert!(session.close().is_err());
    assert_eq!(session.state(), State::Closed);
}

#[test]
fn roots_preserve_cycles_and_mutations_across_traps() {
    let program = library(
        "
        pub struct Node { var next: Node?; var count: Int }
        pub fn create() -> Node? {
            let node = new Node(next: null, count: 1)
            node.next = some(node)
            return some(node)
        }
        pub fn mutate(value: Node?) {
            let node = unwrap(value)
            node.count = 33
            while true {}
        }
        pub fn observe(value: Node?) -> Int { return unwrap(unwrap(value).next).count }
    ",
    );
    let mut limits = SessionLimits::default();
    limits.vm.gc_interval = 1;
    limits.vm.instructions = 128;
    let mut session = Session::new(program.clone(), vec![], limits).unwrap();
    let first = session
        .invoke_export(&export(&program, "create").identity, &[], None)
        .unwrap();
    let value = session.retain(first).unwrap();
    session.release(first).unwrap();
    assert!(session.release(first).is_err());
    let node = session.optional_payload(value).unwrap().unwrap();
    session.release(node).unwrap();
    for _ in 0..10 {
        let scratch = session
            .create_scalar(Scalar::String("collect between invocations"))
            .unwrap();
        session.release(scratch).unwrap();
    }
    let error = session
        .invoke_export(&export(&program, "mutate").identity, &[value], None)
        .unwrap_err();
    assert_eq!(error.category, Category::Trap);
    assert!(error.message.contains("instruction budget"));
    assert_eq!(session.state(), State::Ready);
    let result = session
        .invoke_export(&export(&program, "observe").identity, &[value], None)
        .unwrap();
    assert_eq!(session.read_scalar(result).unwrap(), Scalar::Int64(33));
    let mut independent = Session::new(program.clone(), vec![], limits).unwrap();
    assert!(
        independent
            .invoke_export(&export(&program, "observe").identity, &[value], None)
            .is_err()
    );
    let live = session.live_heap_bytes();
    session.release(value).unwrap();
    session.create_scalar(Scalar::String("")).unwrap();
    assert!(session.live_heap_bytes() < live);
}

#[test]
fn resource_identity_revocation_and_scoped_callback_values() {
    let program = library(
        "
        pub extern type Counter
        extern type Other
        extern fn issue() -> Counter
        extern fn echo(value: Counter?) -> Counter?
        pub fn create() -> Counter { return issue() }
        pub fn roundtrip(value: Counter?) -> Counter? { return echo(value) }
    ",
    );
    let counter = foreign_type(&program, "Counter");
    let other = foreign_type(&program, "Other");
    assert_ne!(counter, other);
    let captured = Rc::new(Cell::new(None));
    let host_issued = captured.clone();
    let mut declarations = program.externs();
    let issue = Binding {
        signature: declarations.next().unwrap(),
        callback: Box::new(move |context, _| {
            let (resource, value) = context.issue_resource(counter, 7).unwrap();
            host_issued.set(Some((resource, value)));
            Ok(value)
        }),
    };
    let stale = Rc::new(Cell::new(None));
    let previous = stale.clone();
    let echo = Binding {
        signature: declarations.next().unwrap(),
        callback: Box::new(move |context, arguments| {
            if let Some(old) = previous.replace(Some(arguments[0])) {
                assert!(context.value_type(old).is_err());
            }
            let inner = context.optional_payload(arguments[0]).unwrap().unwrap();
            assert_eq!(context.resource_cookie(inner).unwrap(), 7);
            Ok(arguments[0])
        }),
    };
    let optional = echo.signature.parameters[0];
    let limits = SessionLimits {
        resources: 2,
        ..SessionLimits::default()
    };
    let mut session = Session::new(program.clone(), vec![echo, issue], limits).unwrap();
    let (first, first_value) = session.issue_resource(counter, 7).unwrap();
    let returned = session
        .invoke_export(&export(&program, "create").identity, &[], None)
        .unwrap();
    let (second, expired) = captured.get().unwrap();
    assert_ne!(first, second);
    assert!(session.value_type(expired).is_err());
    assert!(session.issue_resource(other, 1).is_err());
    let one = session
        .create_optional(optional, Some(first_value))
        .unwrap();
    let two = session.create_optional(optional, Some(returned)).unwrap();
    let roundtrip = export(&program, "roundtrip");
    for value in [one, two] {
        session
            .invoke_export(&roundtrip.identity, &[value], None)
            .unwrap();
    }
    session.revoke(first).unwrap();
    assert!(session.resource_cookie(first_value).is_err());
    assert_eq!(session.resource_cookie(returned).unwrap(), 7);
    let error = session
        .invoke_export(&roundtrip.identity, &[one], None)
        .unwrap_err();
    assert_eq!(error.category, Category::Host);
    assert_eq!(error.frames[0].function, "roundtrip");
    session.revoke(second).unwrap();
}

#[test]
fn scalar_widths_optional_ids_and_capacity_are_checked() {
    let program = library("pub fn maybe(x: String?) -> String? { return x }");
    let optional = export(&program, "maybe").result;
    let other = library("pub fn maybe(x: String?) -> String? { return x }");
    let mut session = Session::new(
        program,
        vec![],
        SessionLimits {
            values: 1,
            ..SessionLimits::default()
        },
    )
    .unwrap();
    for scalar in [
        Scalar::Unit,
        Scalar::Bool(false),
        Scalar::Int8(i8::MIN),
        Scalar::Int16(i16::MAX),
        Scalar::Int32(i32::MIN),
        Scalar::Int64(i64::MAX),
        Scalar::UInt8(u8::MAX),
        Scalar::UInt16(u16::MAX),
        Scalar::UInt32(u32::MAX),
        Scalar::UInt64(u64::MAX),
        Scalar::Float32(1.25),
        Scalar::Float64(-1.25),
        Scalar::String("Résumé\0☃"),
    ] {
        let value = session.create_scalar(scalar).unwrap();
        assert_eq!(session.read_scalar(value).unwrap(), scalar);
        assert!(session.retain(value).is_err());
        session.release(value).unwrap();
    }
    assert!(session.create_scalar(Scalar::Float64(f64::NAN)).is_err());
    assert!(
        session
            .create_scalar(Scalar::Float32(f32::INFINITY))
            .is_err()
    );
    assert!(
        session
            .create_optional(export(&other, "maybe").result, None)
            .is_err()
    );
    let TypeKind::Optional(inner) = session.program().inspect_type(optional).unwrap().kind else {
        panic!()
    };
    assert_eq!(
        session.program().inspect_type(inner).unwrap().kind,
        TypeKind::String
    );
    let null = session.create_optional(optional, None).unwrap();
    assert_eq!(session.optional_payload(null).unwrap(), None);
    let identity = export(session.program(), "maybe").identity;
    assert!(session.invoke_export(&identity, &[null], None).is_err());
}

#[test]
fn rejects_bad_declarations_and_unlinked_legacy_run() {
    for source in [
        "pub extern fn bad()",
        "extern struct Wrong { value: Int }",
        "extern type Same; extern fn Same()",
        "extern fn bad(value: Array<Int>)",
        "extern fn bad(x: Unit, x: Unit)",
        "extern type Hidden; pub fn expose(x: Hidden) {}",
        "extern type Thing; fn forge() -> Thing { return new Thing() }",
        "extern type Thing; fn compare(a: Thing, b: Thing) { let same = a == b }",
        "extern fn bad() fn separate() {}",
    ] {
        assert!(compile_library(source.as_bytes()).is_err(), "{source}");
    }
    assert!(compile(b"extern fn main()").is_err());
    let app = compile(b"extern fn missing(); fn main() { print(23) }").unwrap();
    let mut output = Vec::new();
    let error = app.run(&mut output).unwrap_err();
    assert_eq!(error.category, Category::Input);
    assert!(output.is_empty());
}

#[test]
fn handles_callback_failure_panics_and_interrupted_persistent_collection() {
    let program = library(
        "
        extern fn callback() -> Int
        pub fn run() -> Int { return callback() }
        pub fn twice() -> Int { return callback() + callback() }
    ",
    );
    let run = export(&program, "run").identity;
    let twice = export(&program, "twice").identity;
    let count = Cell::new(0);
    let binding = Binding {
        signature: program.externs().next().unwrap(),
        callback: Box::new(move |context, _| {
            let n = count.get();
            count.set(n + 1);
            match n {
                0 => Ok(ValueToken::from_raw(0)),
                1 => Ok(context.create_scalar(Scalar::Unit).unwrap()),
                2 => Err("failure from host".into()),
                3 => Ok(context.create_scalar(Scalar::Int64(2)).unwrap()),
                _ => panic!("Rust callback panic"),
            }
        }),
    };
    let limits = SessionLimits {
        callbacks: 1,
        ..SessionLimits::default()
    };
    let mut session = Session::new(program, vec![binding], limits).unwrap();
    let retained = session
        .create_scalar(Scalar::String("owned before panic"))
        .unwrap();
    for _ in 0..3 {
        let error = session.invoke_export(&run, &[], None).unwrap_err();
        assert_eq!(error.category, Category::Host);
        assert_eq!(session.state(), State::Ready);
    }
    assert_eq!(
        session
            .invoke_export(&twice, &[], None)
            .unwrap_err()
            .category,
        Category::Trap
    );
    assert_eq!(session.state(), State::Ready);
    assert_eq!(
        session.invoke_export(&run, &[], None).unwrap_err().category,
        Category::Internal
    );
    assert_eq!(session.state(), State::Faulted);
    assert_eq!(session.live_heap_bytes(), 0);
    assert!(session.read_scalar(retained).is_err());
    session.release(retained).unwrap();
    assert!(session.release(retained).is_err());
    session.close().unwrap();

    let program = library("pub fn run() {}");
    let mut limits = SessionLimits::default();
    limits.vm.gc_interval = 1;
    limits.vm.gc_work = 2;
    let mut session = Session::new(program, vec![], limits).unwrap();
    let string = session.create_scalar(Scalar::String("one")).unwrap();
    let two = session.create_scalar(Scalar::String("two")).unwrap();
    session.release(two).unwrap();
    let error = session.create_scalar(Scalar::String("three")).unwrap_err();
    assert_eq!(error.category, Category::Trap);
    assert_eq!(session.state(), State::Ready);
    assert_eq!(session.read_scalar(string).unwrap(), Scalar::String("one"));
    session.release(string).unwrap();
    let retry = session.create_scalar(Scalar::String("retry")).unwrap();
    assert_eq!(session.read_scalar(retry).unwrap(), Scalar::String("retry"));
    session.close().unwrap();
}

#[test]
fn callback_string_temporaries_survive_collection_before_result_is_installed() {
    let program = library(
        "
        extern fn echo(text: String) -> String
        pub fn run() -> String { return echo(\"arg\" + \"ument\") + \"!\" }
    ",
    );
    let run = export(&program, "run").identity;
    let binding = Binding {
        signature: program.externs().next().unwrap(),
        callback: Box::new(|context, args| {
            let result = context.create_scalar(Scalar::String("result\0")).unwrap();
            context
                .create_scalar(Scalar::String("collect again"))
                .unwrap();
            assert_eq!(
                context.read_scalar(args[0]).unwrap(),
                Scalar::String("argument")
            );
            assert_eq!(
                context.read_scalar(result).unwrap(),
                Scalar::String("result\0")
            );
            Ok(result)
        }),
    };
    let mut limits = SessionLimits::default();
    limits.vm.gc_interval = 1;
    let mut session = Session::new(program, vec![binding], limits).unwrap();
    let value = session.invoke_export(&run, &[], None).unwrap();
    assert_eq!(
        session.read_scalar(value).unwrap(),
        Scalar::String("result\0!")
    );
}

#[test]
fn explicit_main_output_is_recoverable() {
    let program = compile(b"fn main() { print(\"host output\") }").unwrap();
    let mut session = Session::new(program, vec![], SessionLimits::default()).unwrap();
    assert_eq!(
        session.invoke_main(None).unwrap_err().category,
        Category::Host
    );
    let mut output = Vec::new();
    session.invoke_main(Some(&mut output)).unwrap();
    assert_eq!(output, b"host output\n");
}

#[test]
fn safe_rust_callbacks_can_use_an_independent_session() {
    let inner = library("pub fn echo(v: Int) -> Int { return v }");
    let echo = export(&inner, "echo").identity;
    let mut inner = Session::new(inner, vec![], SessionLimits::default()).unwrap();
    let outer = library("extern fn native() -> Int; pub fn run() -> Int { return native() }");
    let run = export(&outer, "run").identity;
    let binding = Binding {
        signature: outer.externs().next().unwrap(),
        callback: Box::new(move |context, _| {
            let value = inner.create_scalar(Scalar::Int64(7)).unwrap();
            let result = inner.invoke_export(&echo, &[value], None).unwrap();
            assert!(context.value_type(result).is_err());
            assert_eq!(inner.read_scalar(result).unwrap(), Scalar::Int64(7));
            inner.release(value).unwrap();
            inner.release(result).unwrap();
            Ok(context.create_scalar(Scalar::Int64(7)).unwrap())
        }),
    };
    let mut outer = Session::new(outer, vec![binding], SessionLimits::default()).unwrap();
    let result = outer.invoke_export(&run, &[], None).unwrap();
    assert_eq!(outer.read_scalar(result).unwrap(), Scalar::Int64(7));
}

#[test]
fn host_copy_and_live_heap_limits_have_exact_boundaries() {
    let program = library("");
    let capacity = blackwall::embed::MAX_COPY_BYTES;
    let sample = "x".repeat(capacity + 1);
    let limits = SessionLimits {
        vm: blackwall::Limits {
            heap_bytes: capacity + size_of::<String>(),
            ..blackwall::Limits::default()
        },
        ..SessionLimits::default()
    };
    let mut session = Session::new(program, vec![], limits).unwrap();
    let value = session
        .create_scalar(Scalar::String(&sample[..capacity]))
        .unwrap();
    assert_eq!(session.live_heap_bytes(), capacity + size_of::<String>());
    assert!(session.create_scalar(Scalar::String(&sample)).is_err());
    assert_eq!(
        session
            .create_scalar(Scalar::String(""))
            .unwrap_err()
            .category,
        Category::Trap
    );
    assert_eq!(session.state(), State::Ready);
    session.release(value).unwrap();
    session.create_scalar(Scalar::String("")).unwrap();
}

#[test]
#[ignore = "exploratory persistent-heap measurement"]
fn persistent_heap_probe() {
    let program = library(
        "
        pub struct Inventory { var label: String }
        pub fn create() -> Inventory { return new Inventory(label: \"Bolt\" + \"s\") }
        extern fn copy(value: String) -> String
        pub fn update(value: Inventory) { value.label = copy(value.label) + \"!\" }
    ",
    );
    let create = export(&program, "create").identity;
    let update = export(&program, "update").identity;
    let binding = Binding {
        signature: program.externs().next().unwrap(),
        callback: Box::new(|context, args| {
            let Scalar::String(text) = context.read_scalar(args[0]).unwrap() else {
                panic!()
            };
            assert!(!text.is_empty());
            Ok(context.create_scalar(Scalar::String("Bolts")).unwrap())
        }),
    };
    let mut session = Session::new(program, vec![binding], SessionLimits::default()).unwrap();
    let root = session.invoke_export(&create, &[], None).unwrap();
    let start = std::time::Instant::now();
    let mut gc_work = 0;
    let mut collections = 0;
    let mut peak = 0;
    let count = 200_000;
    for _ in 0..count {
        let result = session.invoke_export(&update, &[root], None).unwrap();
        session.release(result).unwrap();
        let work = session.last_collection_work();
        collections += usize::from(work != 0);
        gc_work += work;
        peak = peak.max(session.live_heap_bytes());
    }
    println!(
        "{count} updates in {:.3} ms, peak accounted live bytes {peak}, final {}, {collections} collections, {gc_work} work units",
        start.elapsed().as_secs_f64() * 1000.0,
        session.live_heap_bytes()
    );
}

#[test]
fn generated_native_signature_and_callback_context_bounds() {
    use blackwall::embed::{MAX_ARGUMENTS, MAX_CALLBACK_VALUES};

    let source = |count| {
        let names: Vec<_> = (0..count).map(|index| format!("arg{index}")).collect();
        let params: Vec<_> = names.iter().map(|name| format!("{name}: Int")).collect();
        let params = params.join(", ");
        format!(
            "extern fn native({params}) -> Int; pub fn run({params}) -> Int {{ return native({}) }}",
            names.join(", ")
        )
    };
    assert!(compile_library(source(MAX_ARGUMENTS + 1).as_bytes()).is_err());
    let program = library(&source(MAX_ARGUMENTS));
    let run = export(&program, "run").identity;
    let binding = Binding {
        signature: program.externs().next().unwrap(),
        callback: Box::new(|context, args| {
            assert_eq!(args.len(), MAX_ARGUMENTS);
            for &arg in args {
                assert_eq!(context.read_scalar(arg).unwrap(), Scalar::Int64(33));
            }
            for _ in args.len()..MAX_CALLBACK_VALUES {
                context.create_scalar(Scalar::Unit).unwrap();
            }
            let error = context.create_scalar(Scalar::Unit).unwrap_err();
            assert_eq!(error.category, Category::Trap);
            Ok(args[args.len() - 1])
        }),
    };
    let mut session = Session::new(program, vec![binding], SessionLimits::default()).unwrap();
    let value = session.create_scalar(Scalar::Int64(33)).unwrap();
    assert!(
        session
            .invoke_export(&run, &vec![value; MAX_ARGUMENTS + 1], None)
            .is_err()
    );
    let result = session
        .invoke_export(&run, &vec![value; MAX_ARGUMENTS], None)
        .unwrap();
    assert_eq!(session.read_scalar(result).unwrap(), Scalar::Int64(33));
}
