use std::{cell::Cell, rc::Rc};

use blackwall::{
    compile_library,
    embed::{Binding, Scalar, Session, SessionLimits, TypeKind},
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let program = compile_library(
        b"pub extern type Counter
          extern fn increment(counter: Counter) -> Int
          pub fn step(counter: Counter) -> Int { return increment(counter) }",
    )
    .map_err(|errors| {
        errors
            .into_iter()
            .next()
            .expect("compiler returns a diagnostic")
    })?;
    let signature = program.externs().next().expect("increment declaration");
    let counter_type = signature.parameters[0];
    assert_eq!(program.inspect_type(counter_type)?.kind, TypeKind::Foreign);
    let step = program.exports().next().expect("step export");
    let counter = Rc::new(Cell::new(40_i64));
    let callback_counter = Rc::downgrade(&counter);
    let binding = Binding {
        signature,
        callback: Box::new(move |context, arguments| {
            let cookie = context
                .resource_cookie(arguments[0])
                .map_err(|error| error.to_string())?;
            if cookie != 1 {
                return Err("unknown counter".into());
            }
            let counter = callback_counter
                .upgrade()
                .ok_or("counter owner was dropped")?;
            let next = counter.get().checked_add(1).ok_or("counter overflow")?;
            let result = context
                .create_scalar(Scalar::Int64(next))
                .map_err(|error| error.to_string())?;
            counter.set(next);
            Ok(result)
        }),
    };
    let mut session = Session::new(program, vec![binding], SessionLimits::default())?;
    let (resource, value) = session.issue_resource(counter_type, 1)?;
    for _ in 0..2 {
        let result = session.invoke_export(&step.identity, &[value], None)?;
        if let Scalar::Int64(count) = session.read_scalar(result)? {
            println!("{count}");
        }
        session.release(result)?;
    }
    session.revoke(resource)?;
    session.release(value)?;
    session.close()?;
    drop(counter);
    Ok(())
}
