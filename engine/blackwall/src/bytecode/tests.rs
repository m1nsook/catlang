use super::*;

fn module(code: Vec<Code>) -> Module {
    Module {
        natives: Vec::new(),
        entry: Some(0),
        source_count: 0,
        layouts: Layouts::default(),
        constants: vec![
            Constant::Unit,
            Constant::Bool(true),
            Constant::Numeric(crate::numeric::Number::Integer(Type::Int, 42)),
        ],
        functions: vec![Function {
            signature: Signature {
                identity: Default::default(),
                public: false,
                source: None,
                name: "main".into(),
                span: Span::default(),
                params: vec![],
                result: Type::Unit,
            },
            locals: vec![Type::Int],
            code: code
                .into_iter()
                .enumerate()
                .map(|(start, code)| {
                    Instruction(
                        code,
                        Span {
                            start,
                            end: start + 1,
                        },
                    )
                })
                .collect(),
        }],
    }
}

fn rejects(code: Vec<Code>, message: &str) -> Error {
    let error = verify(&module(code)).unwrap_err();
    assert_eq!(error.category, Category::Internal);
    assert!(error.message.contains(message), "{error}");
    error
}

#[test]
fn structural_operands_are_checked_even_after_return() {
    for invalid in [
        Code::Constant(3),
        Code::Load(1),
        Code::Store(1),
        Code::Jump(100),
        Code::Branch {
            when: true,
            target: 100,
        },
        Code::Call(1),
        Code::Apply(Operator(Op::Add, Type::Bool)),
        Code::Apply(Operator(Op::And, Type::Bool)),
    ] {
        let error = rejects(
            vec![Code::Constant(0), Code::Return, invalid],
            "invalid bytecode operand",
        );
        assert_eq!(error.span, Span { start: 2, end: 3 });
    }
}

#[test]
fn validates_entry_signatures_and_locals() {
    let mut test = module(vec![Code::Constant(0), Code::Return]);
    test.entry = Some(1);
    assert!(verify(&test).unwrap_err().message.contains("entry"));
    test.entry = Some(0);
    test.functions[0].signature.params.push(Type::Int);
    assert!(verify(&test).unwrap_err().message.contains("entry"));
    test.entry = Some(1);
    test.functions.push(
        module(vec![Code::Constant(0), Code::Return])
            .functions
            .remove(0),
    );
    assert!(verify(&test).is_ok());
    test.functions[0].signature.params[0] = Type::Bool;
    assert!(verify(&test).unwrap_err().message.contains("layout"));
}

#[test]
fn validates_stack_effects_and_termination() {
    rejects(vec![Code::Drop], "underflow");
    rejects(
        vec![Code::Constant(0), Code::Print],
        "invalid bytecode print",
    );
    rejects(vec![Code::Constant(2), Code::Return], "type or height");
    rejects(
        vec![Code::Constant(0), Code::Constant(0), Code::Return],
        "extra bytecode return operands",
    );
    rejects(
        vec![Code::Constant(2), Code::Apply(Operator(Op::Add, Type::Int))],
        "type or height",
    );
    rejects(vec![Code::Constant(1), Code::Store(0)], "type or height");
    rejects(
        vec![
            Code::Constant(2),
            Code::Branch {
                when: true,
                target: 0,
            },
        ],
        "branch falls off",
    );
    rejects(
        vec![
            Code::Constant(2),
            Code::Branch {
                when: true,
                target: 0,
            },
            Code::Jump(0),
        ],
        "type or height",
    );
    rejects(vec![Code::Constant(0)], "falls off");
    assert!(verify(&module(vec![Code::Jump(0)])).is_ok());
}

#[test]
fn calls_check_parameter_order() {
    let mut test = module(vec![
        Code::Constant(1),
        Code::Constant(2),
        Code::Call(1),
        Code::Return,
    ]);
    let mut other = module(vec![
        Code::Load(0),
        Code::Drop,
        Code::Constant(0),
        Code::Return,
    ])
    .functions
    .remove(0);
    other.signature.params = vec![Type::Bool, Type::Int];
    other.locals = other.signature.params.clone();
    test.functions.push(other);
    assert!(verify(&test).is_ok());
    test.functions[0].code.swap(0, 1);
    assert!(
        verify(&test)
            .unwrap_err()
            .message
            .contains("type or height")
    );
}

#[test]
fn joins_check_stack_shape_and_type() {
    use Code::*;
    for different in [Constant(2), Jump(5)] {
        rejects(
            vec![
                Constant(1),
                Branch {
                    when: true,
                    target: 4,
                },
                Constant(1),
                Jump(5),
                different,
                Drop,
                Constant(0),
                Return,
            ],
            "incompatible bytecode stacks",
        );
    }
}

#[test]
fn revisits_join_when_definite_initialization_weakens() {
    use Code::*;
    // The first path initializes slot zero and reaches the join before the
    // second path. The second path must invalidate the earlier load proof.
    rejects(
        vec![
            Constant(1),
            Branch {
                when: true,
                target: 5,
            },
            Constant(2),
            Store(0),
            Jump(8),
            Jump(6),
            Jump(7),
            Jump(8),
            Load(0),
            Drop,
            Constant(0),
            Return,
        ],
        "uninitialized local",
    );
}

#[test]
fn verifier_work_is_bounded() {
    let test = module(vec![Code::Jump(0)]);
    let error = verify_function(&test, &test.functions[0], &mut 1).unwrap_err();
    assert_eq!(error.category, Category::Semantic);
    assert!(error.message.contains("verification limit"));
}

#[test]
fn numeric_constants_and_conversions_are_verified() {
    use crate::numeric::Number;

    for value in [
        Number::Integer(Type::Int8, 128),
        Number::Double(f64::INFINITY),
    ] {
        let mut test = module(vec![Code::Constant(0), Code::Return]);
        test.constants.push(Constant::Numeric(value));
        assert!(
            verify(&test)
                .unwrap_err()
                .message
                .contains("numeric bytecode constant")
        );
    }

    rejects(
        vec![
            Code::Constant(0),
            Code::Return,
            Code::Convert(Type::Bool, Type::Int),
        ],
        "invalid bytecode operand",
    );
    rejects(
        vec![Code::Constant(2), Code::Convert(Type::Int8, Type::Float)],
        "type or height",
    );
}

#[test]
fn aggregate_verifier_rejects_bad_layouts_and_structural_operands() {
    let base = || {
        let mut test = module(vec![Code::Constant(0), Code::Return]);
        test.layouts.shapes = vec![Shape::Array(Type::Int), Shape::Optional(Type::Int)];
        test.layouts.enums = vec![vec!["Only".into()]];
        test.layouts.records = vec![vec![crate::types::Field {
            source: None,
            name: "field".into(),
            span: Span::default(),
            ty: Type::Int,
            mutable: false,
        }]];
        test.layouts.constructors = vec![(0, vec![0])];
        test
    };
    for op in [
        Aggregate::Field(0, 1),
        Aggregate::FieldStore(0, 0),
        Aggregate::Variant(0, 1),
        Aggregate::Variant(1, 0),
        Aggregate::Index(Type::Structural(19)),
        Aggregate::Wrap(Type::Structural(0)),
        Aggregate::Len(Type::Structural(1)),
        Aggregate::Record(1),
        Aggregate::Pop(Type::Structural(0), Type::Int),
    ] {
        let mut test = base();
        test.functions[0]
            .code
            .push(Instruction(Code::Aggregate(op), Span::default()));
        assert!(
            verify(&test)
                .unwrap_err()
                .message
                .contains("invalid bytecode operand"),
            "{op:?}"
        );
    }
    for shape in [
        Shape::Array(Type::Structural(2)),
        Shape::Optional(Type::Structural(1)),
        Shape::Array(Type::Record(1)),
        Shape::Array(Type::Int),
    ] {
        let mut test = base();
        test.layouts.shapes.push(shape);
        assert!(
            verify(&test).unwrap_err().message.contains("layout table"),
            "{shape:?}"
        );
    }
    let mut test = base();
    test.layouts.constructors[0].1[0] = 1;
    assert!(verify(&test).unwrap_err().message.contains("layout table"));

    let mut test = base();
    test.functions[0].code.splice(
        ..0,
        [
            Instruction(Code::Constant(1), Span::default()),
            Instruction(
                Code::Aggregate(Aggregate::Array(Type::Structural(0), 1)),
                Span::default(),
            ),
        ],
    );
    assert!(verify(&test).unwrap_err().message.contains("stack type"));
}

#[test]
fn generated_aggregate_branches_require_canonical_join_types() {
    let mut seed = 71u32;
    for _ in 0..96 {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let mismatched = seed & 16 != 0;
        let left = Type::Structural(0);
        let right = if mismatched {
            Type::Structural(1)
        } else {
            left
        };
        let depth = 1 + (seed as usize % 12);
        let mut code = vec![
            Code::Constant(1),
            Code::Branch {
                when: true,
                target: depth + 3,
            },
        ];
        code.extend(std::iter::repeat_n(
            Code::Aggregate(Aggregate::Null(left)),
            depth,
        ));
        code.push(Code::Jump(2 * depth + 3));
        code.extend(std::iter::repeat_n(
            Code::Aggregate(Aggregate::Null(right)),
            depth,
        ));
        code.extend(std::iter::repeat_n(Code::Drop, depth));
        code.extend([Code::Constant(0), Code::Return]);
        let mut test = module(code);
        test.layouts.shapes = vec![Shape::Optional(Type::Int), Shape::Optional(Type::Bool)];
        let result = verify(&test);
        assert_eq!(result.is_err(), mismatched);
        if let Err(error) = result {
            assert!(error.message.contains("incompatible bytecode stacks"));
        }
    }
}

#[test]
fn entryless_bytecode_and_source_metadata_are_verified() {
    let mut test = module(vec![Code::Constant(0), Code::Return]);
    test.entry = None;
    test.source_count = 2;
    test.functions[0].signature.source = Some(crate::SourceId(1));
    verify(&test).unwrap();

    test.functions[0].signature.source = Some(crate::SourceId(2));
    assert!(
        verify(&test)
            .unwrap_err()
            .message
            .contains("function source")
    );
    test.functions[0].signature.source = None;
    assert!(
        verify(&test)
            .unwrap_err()
            .message
            .contains("function source")
    );

    test.functions[0].signature.source = Some(crate::SourceId(1));
    test.functions[0].code[0].0 = Code::Constant(usize::MAX);
    assert_eq!(verify(&test).unwrap_err().source, Some(crate::SourceId(1)));
}

#[test]
fn verifier_work_at_the_exact_boundary() {
    let mut work = MAX_VERIFIER_WORK;
    charge(&mut work, MAX_VERIFIER_WORK, Span::default()).unwrap();
    assert_eq!(work, 0);
    assert!(charge(&mut work, 1, Span::default()).is_err());
}

#[test]
fn native_calls_verify_unreachable_indices_and_typed_arguments() {
    let mut image = module(vec![Code::Constant(0), Code::Return, Code::Native(0)]);
    assert!(verify(&image).is_err());
    image.natives.push(Signature {
        identity: Default::default(),
        public: false,
        name: "extern".into(),
        source: None,
        span: Span::default(),
        params: vec![Type::Bool],
        result: Type::Unit,
    });
    assert!(verify(&image).is_ok());
    image.functions[0].code[1].0 = Code::Native(0);
    assert!(verify(&image).is_err());
    image.natives[0].params[0] = Type::Unit;
    image.functions[0].code[2].0 = Code::Return;
    assert!(verify(&image).is_ok());
    image.natives[0].result = Type::Record(0);
    assert!(verify(&image).is_err());
}
