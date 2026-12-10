# M0 implementation contract and acceptance gates

Status: implemented for M0. See [PLANS.md](../../PLANS.md) for verification status.

## Deliverable

From a clean checkout with the documented Rust toolchain, build bwc and execute a .bw source file using a statically checked stack bytecode VM. Deliver meaningful source errors and controlled execution failures. Keep public UX limited to bwc check FILE and bwc run FILE; no binary artifact format, package manager or native API yet.

## Repository layout

Start with one Cargo package containing a reusable library and a thin bwc binary. Use modules for source/diagnostics, lexer, parser, AST, semantic analysis, HIR, bytecode, verification, runtime and host output. Keep tests and examples separate. Split crates only when dependency boundaries or reuse justify it. No empty toolchain packages. The workspace uses a single package, Rust edition 2024, a pinned Rust 1.100.1 toolchain and a lockfile with zero third-party dependencies.

## Bytecode contract

An internal module holds typed functions, constants, instruction sequences and source spans; verified module construction is the only entry to the VM. Function signatures specify argument/result types and local slot types. Typed instructions use checked operands and absolute instruction indices for branches. Candidate instructions: push constant, load local, store local, pop, checked integer add/sub/mul/div/neg, concatenate strings, typed equality/compare, boolean not, jump, conditional jump (consumes Bool), call, print and return. Every call consumes arguments left-to-right in declared order and produces one value including Unit. Return consumes exactly one result, discards frame state and resumes the caller; root return ends the invocation. Each frame has isolated locals and an operand-stack base. No reads of uninitialized locals. Scope exit must clear or make inaccessible slots according to a documented strategy; for M0 owned values may be retained until frame return if accounting reflects it. No public opcode numeric encoding.

Verifier: validate function IDs, constant indices, local slots, target indices, signature/type compatibility, stack effects, initialized locals and equal stack shapes/types at control flow joins. Track definite initialization via intersection at joins; require reachable instructions to terminate by explicit return, trap or branch, not fall off. Bound worklist/state size and reject malformed instructions, even structurally invalid unreachable operands. Compiler emits short-circuit branches and explicit Unit return. Tests construct malformed internal modules separately from valid source.

## Boundaries and budgets

Provisional engineering defaults (not performance claims): 1 MiB source, 100k tokens, 128 syntax nesting, 100 diagnostic records, 1 million guest instructions per invocation, 128 guest call frames, 65,536 total operand values and 64 MiB documented guest allocation budget. Treat these as configurable internal defaults; account for locals, constant storage and string buffers within documented scope or explicitly cap them separately. Avoid native recursion for VM calls. Check arithmetic, indices, counters and sizes; use checked allocation where practical. A process may still fail from OOM and these limits are not OS isolation. Verify budget exhaustion and cleanup deterministically.

## Implementation details

- The lexer and parser stop at the first diagnostic. The semantic checker still
  checks unreachable statements in otherwise valid programs, then omits them
  during lowering. Syntax depth also bounds the height of expression trees so
  flat operator chains cannot move an unbounded recursion into later phases.
- Each declaration has a unique local slot. Lexical lookup makes a slot
  inaccessible after scope exit. Its value can remain live until the next store
  to that slot or until the frame unwinds.
- The verifier checks structural operands in all instructions. It propagates
  stack types and definite local initialization through reachable basic blocks.
  It bounds visits and copied or merged abstract state with a combined work
  allowance of 16,777,216 units per module. Exhaustion is a source rejection.
- A runtime instance borrows an immutable verified program. Each invocation
  starts with fresh frames, operands and budgets. A trap or output I/O error
  releases invocation state and returns the runtime to Ready. An invariant
  error or unwinding host panic leaves it Faulted. Closing an instance is
  terminal. Exclusive Rust borrowing prevents safe reentrancy on an instance.
- The allocation budget charges cumulative local slot storage and concatenated
  string payloads plus their Rust String values. Charges are applied before
  allocation and reset at the next invocation. Literal payloads borrow from the
  compiled module and are bounded in aggregate by the source size. Frames and
  operand values have separate limits. Allocator metadata, spare vector
  capacity, compiler data, diagnostic rendering and host buffers are outside
  the allocation budget. Output may be partially written before an error.
- CLI errors are written to stderr with the source path, one-based line and
  Unicode scalar column where available. Traps and output errors during
  execution include guest frames from innermost to outermost. Exit codes are
  0 for success, 1 for source rejection, 2 for usage or I/O, 3 for guest traps
  and 4 for internal failures.

## Required examples and tests

Run the add/while example from initial-language.md and compare exact stdout (Blackwall newline 3 newline). Add recursion, nested shadowing, forward calls, string escapes/concatenation, left-to-right call evaluation using output, and short-circuit tests. Compile rejection fixtures cover syntax, invalid UTF-8, unknown names, duplicate functions, type mismatches, immutable assignments, invalid main, range errors and missing returns. Runtime rejection fixtures cover divide by zero, all signed overflow edge cases, infinite loops, call-depth exhaustion and host output failure. Verify invalid bytecode rejection independently. Check error category, source span, guest frames and CLI exit code. Test repeated independent VM invocations and failure cleanup.

## Validation commands

Run the [local checks](../../CONTRIBUTING.md#local-checks) and distinguish local results from hosted CI results.

## Exit gate

Source-to-execution and all specified semantic negative cases work, diagnostics are usable, guest resource limits are exercised, and applicable checks pass. Explain deviations or missing validation in the PR. Publish no stable API or 1.0 promise. Follow with collections/heap, modules and host integration only once this slice is correct.


## M1 scalar diagnostic extension

The Rust `compile` entry point still returns the first error. The CLI and
`compile_diagnostics` report up to 100 independent errors. Lexing and parsing
report one fatal error. Semantic diagnostics report declaration errors first;
if the declaration pass succeeds, analysis reports up to one error per function
body. The CLI retains the existing exit codes and prints category codes BW001
(input), BW002 (syntax), BW003 (semantic), BW004 (trap), BW005 (host) and BW006
(internal) for structured diagnostics.

Excerpts use UTF-8 byte offsets from spans and count Unicode scalar values for
columns and carets. They preserve tabs, clip long lines around the primary span
and replace non-tab control characters. Terminal display width can differ for
combining characters or wide glyphs. Invalid UTF-8 spans get a location when
available.

Interpolation evaluates identifier loads in source order. The VM measures the
output and charges its full size before a single exact reservation. Generated
text uses the [M1 managed heap](managed-heap-m1.md). Immutable program string
constants remain in verified bytecode.
