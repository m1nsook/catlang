use catlang::{execute, parse};

fn output(source: &str) -> String {
    let mut out = Vec::new();
    execute(source, &mut out).unwrap();
    String::from_utf8(out).unwrap()
}

#[test]
fn hello() { assert_eq!(output(include_str!("../examples/hello.cat")), "Meow, world!\n"); }
#[test]
fn fibonacci() { assert_eq!(output(include_str!("../examples/fibonacci.cat")), "55\n"); }
#[test]
fn fizzbuzz() {
    let out = output(include_str!("../examples/fizzbuzz.cat"));
    let lines: Vec<_> = out.lines().collect();
    assert_eq!(lines.len(), 20);
    assert_eq!(lines[14], "FizzBuzz");
    assert_eq!(lines[19], "Buzz");
}
#[test]
fn precedence() { assert_eq!(output("mraow(2+3*4, (2+3)*4, -7//3, -7%3, 7/-3);"), "14 20 -3 2 -2\n"); }
#[test]
fn flow_and_names() {
    assert_eq!(output("nap=2; loaf=4; n=0; prowl i inside wander(8) { mrrp i==3 { scurry; } mrrp i==5 { nap; } n+=i; } mraow(n,nap,loaf);"), "7 2 4\n");
}
#[test]
fn quoting() {
    assert_eq!(output("\x60meow\x60 = 5; meow \x60purr\x60(n) { purr n + \x60meow\x60; } mraow(\x60purr\x60(3));"), "8\n");
}
#[test]
fn lists_unicode_and_short_circuit() {
    assert_eq!(output("a=[]; mraow(nope a nya a[0], tail('猫🐈'), [1,2][-1], '猫'[0]);"), "prrr 2 2 猫\n");
}
#[test]
fn scope() {
    assert_eq!(output("n=5; meow f(n) { n+=1; purr n; } mraow(f(2), n);"), "3 5\n");
}
#[test]
fn loops() {
    assert_eq!(output("n=0; zoomies n<3 { n+=1; } mraow(n);"), "3\n");
}
#[test]
fn syntax_error_has_location() {
    let err = parse("x=1;\nx=;").unwrap_err();
    assert_eq!(err.span.unwrap().line, 2);
}
#[test]
fn invalid_flow() {
    for s in ["nap;", "scurry;", "purr 1;", "meow f(x,x) {}"] { assert!(parse(s).is_err(), "{s}"); }
}
#[test]
fn runtime_error_has_location() {
    let err = execute("x=1;\nmraow(1/0);", &mut Vec::new()).unwrap_err();
    assert_eq!(err.span.unwrap().line, 2);
    assert!(err.message.contains("division by zero"));
}
#[test]
fn overflow() {
    assert!(execute("mraow(9223372036854775807+1);", &mut Vec::new()).is_err());
}
#[test]
fn malformed_sources() {
    for s in ["", "x", "mrrp prrr {", "x=[1,;", "x='hi", "x=\x60bad name\x60;", "meow f("] {
        let result = parse(s);
        if !s.is_empty() { assert!(result.is_err(), "{s}"); } else { assert!(result.is_ok()); }
    }
}
#[test]
fn builtin_shadowing() {
    assert_eq!(output("meow tail(x) { purr x + 1; } mraow(tail(4));"), "5\n");
}
#[test]
fn identity() { assert_eq!(output("mraow(voidkitty be voidkitty, prrr be nope grrr);"), "prrr prrr\n"); }
