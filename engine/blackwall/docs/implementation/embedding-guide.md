# Embedding Blackwall

The M3 embedding API compiles a program once and creates independent runtime
sessions from its immutable image. Each session has its own heap, host
registry and execution limits. See the [language specification](../specification/embedding-m3.md)
and [runtime and ABI contract](native-abi-m3.md) for semantics.

## Rust

Run the [counter host](../../examples/embed.rs):

```sh
cargo run --locked --release --example embed
```

The example compiles a library, enumerates its extern declaration and export,
installs a typed callback, issues a foreign resource and invokes the export
twice. Output is `41` followed by `42` on separate lines. Use
`compile_diagnostics` for a single-file application or `project::load` with
`Action::Check` for a locked project. An application entry is accessible through
`Session::invoke_main`. The legacy single-file `pub fn main` spelling remains
accepted and main is still omitted from export metadata. A public function
named main in a library is an ordinary export.

Pass each returned `FunctionInfo` to `Binding` with the corresponding Rust
closure. Bindings are compared by package identity, module, name and canonical
types. The root package is `.`, the root module is an empty string, and nested
module components use `/`. The bundled standard library uses the separate
package identity `<std>`. Keep an optional `Write` destination for invocations
that use print. Embedded print produces a Host error when no output capability
is supplied.

A value token is an owned root. Use `retain` for an independent token and
`release` to remove one root. An inspected optional payload is a new root
and must be released separately. Strings returned from `read_scalar` borrow
the session or callback context. Record, array and enum values can be passed
back using their original handles. A foreign resource token is a separate
registration. Revoke it while Ready, then destroy the host object. Revocation
invalidates callback and cookie access for all aliases of that registration,
including aliases stored in aggregates. Equal cookies may correspond to
different registrations. Rust closures drop according to Rust ownership
rules. Capture a weak reference or host-owned state where destruction must
remain under the host's explicit control.

Safe Rust sessions are owner-thread-affine. The callback holds a scoped
mutable context for obtaining argument values and building a result. Any
temporary token saved by a callback fails lookup when that callback returns.
Callbacks may use an independently owned Rust session. The context cannot
execute guest functions or mutate the persistent root table. A host-defined
callback or output error returns the session to Ready. An unwinding Rust
callback or internal invariant failure faults the session and drops its
heap and resource registrations. Faulted sessions allow release of
outstanding invalidated value tokens and close. Close invokes no guest
code or native callbacks.

## C and C++

Build the release shared library and run the [C99 counter](../../examples/native/counter.c)
and [C++17 inventory host](../../examples/native/inventory.cpp):

```sh
cargo build --locked --release --package blackwall-c
python scripts/test-native.py
```

The script compiles each app against the checked-in [C header](../../include/blackwall.h),
links the shared library, compares stdout, requires empty stderr, loads the M2
locked project from C++, and checks the dynamic export table against the
header. For manual builds include the repository `include/` directory and
use the platform artifacts below. The script prints the actual compiler and
link commands. `--benchmark` runs the C call probe. `--sanitize` instruments
the C and C++ executables with AddressSanitizer and UndefinedBehaviorSanitizer
where the compiler supports both.

| Platform | Release library and linking |
| --- | --- |
| Linux x86-64 | `libblackwall_c.so`. Link with `-L target/release -lblackwall_c` and supply an appropriate runtime library search path. |
| macOS | `libblackwall_c.dylib`. Link with `-L target/release -lblackwall_c` and provide an rpath or set `DYLD_LIBRARY_PATH` for local testing. Match the host and Rust target architecture. |
| Windows x64 MSVC | `blackwall_c.dll` and Cargo's `blackwall_c.dll.lib` import library. Link with the import library and put the DLL beside the executable or on PATH. Use Visual Studio x64 C/C++ tools and the platform's VC runtime as required. The C99-compatible host uses MSVC's C11 mode. |

The executables need the shared library and the relevant operating system
and C/C++ runtime libraries. They need no separate installation of the
Blackwall CLI or language runtime. The API is experimental ABI 1.0, identified
by `bw_abi_version() == 0x00010000`. Use the header and library from the same
revision. Compile or explicitly load a locked project, obtain image-bound
function/type IDs from its metadata, and pass the complete typed registry to
`bw_runtime_create`. Program release invalidates the program token; sessions
already created from it retain the image and can still invoke their export
tokens. Releasing a value token removes a root. Revoking a resource token
invalidates the resource. Closing a runtime consumes its token and releases
its storage. Host resources and callback user data remain host-owned.
The library issues tokens monotonically from bounded integer domains and
reports exhaustion before a counter could wrap. Token values are valid
only within the loaded library instance.

Native callbacks are synchronous on the calling thread. While any native or
output callback runs, runtime operations on that thread return `BW_BUSY`
except runtime state queries. This includes cross-runtime invocation. Context
operations on the active token remain permitted inside the native callback.
Program metadata stays available independently. Registry and context tokens
used on the wrong thread are rejected. Owner-thread exit clears that thread's
registry, without calling native callbacks. `BW_INVALID_HANDLE` covers missing
or expired registry/scope tokens. Invalid value, resource, type or function
tokens supplied to an otherwise valid scope report `BW_INPUT`.

String values and diagnostic buffers are length-delimited UTF-8. A null
buffer with capacity zero queries the required length. An undersized buffer
gets `BW_SHORT_BUFFER` and the full required length, without copying bytes.
Diagnostic retrieval leaves the diagnostic unchanged. Other fallible ABI
calls publish their own diagnostic or clear it on success. During a callback,
`bw_context_error` preserves an explicit message separately from intermediate
operations and the enclosing invocation publishes it with its guest stack.
Diagnostics report UTF-8 byte spans and use `<source>` for in-memory source.
A native callback must publish one correctly typed result on success,
including Unit. Catch C++ exceptions within the callback, as shown in the
C++ reference host. A guest or collector never invokes a resource destructor.

## Bounds and safety

The defaults allow 4,096 retained values, 1,024 live resource registrations,
4,096 native callbacks per invocation, 256 host arguments and 1,024 temporary
tokens per callback including its arguments. Host string transfers admit up
to 1 MiB. Diagnostic output is capped at 4 KiB. The C ABI admits 128 active
program handles and 128 active runtime handles process-wide. A runtime can
retain an image after release of its program token. The VM defaults and the
live heap and arena slot accounting are shared with the legacy VM. Host
strings charge the same heap budget and receive a fresh per-operation
allocation and collector-work budget. Metadata tables are individually
bounded by entry count. Collector work includes persistent roots and
callback temporaries. The collector prepays one arena scan and spends it
either sweeping or clearing all marks and live worklist links. A collection
budget error preserves the unswept arena and returns the session to Ready.
An invariant failure faults the session and discards the arena. Live bytes are logical
accounting and do not include allocator metadata.

The supplied pointer regions must be valid for the declared length and
lifetime. Nonzero buffers must be accessible, initialized for input, writable
for output, aligned, and nonoverlapping where input/output are used together.
The adapter checks numerical size/address bounds, null, alignment and
detectable input/output overlap. Dangling or forged nonnull pointers cannot
be validated portably. No guest addresses cross the ABI. Callback argument
arrays and output byte regions are borrowed only until the callback returns.
Do not retain them, throw, unwind, longjmp, or unload the library while
callbacks or handles remain active. Rust unwinding is contained where
recoverable. Rust's process-wide panic hook can run before an unwind is
caught. Aborts, process termination and native exceptions crossing an ABI
boundary are outside the contract.
