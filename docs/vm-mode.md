# Experimental typed VM mode

CatLang 0.3.0 includes the Blackwall verifier and VM in its own executable.
Use run-vm or check-vm to select this mode; run/check retain the reference
interpreter. No Python or subprocess compiler is used.

The engine parses CatLang directly with byte spans. It supports meow, kitten
(mutable binding), mrrp/mrrrp/hiss, zoomies, purr, prrr/grrr, voidkitty,
mew/nya/nope, mraow, and # comments. Legacy Blackwall spellings are still
accepted in this experimental mode. Types paw, floof, ear and whisker are
aliases only in unqualified type positions; they can be ordinary variable
names. mraow is reserved as the print intrinsic in this mode, takes one
argument and produces Blackwall's canonical output (including true/false).
Hard keyword escapes are not yet supported in VM mode.

A zero-argument main function is required. Function parameters need explicit
types, local bindings may infer static types. The inherited language also
supports arrays, optionals, records, enums and interpolation in its original
syntax; these are not yet a finalized CatLang interface. Boolean operators
require booleans. There is no implicit declaration, dynamic boxing, prowl,
nap, scurry, exception handling, closure, module-loading or stable .catc
format in this mode. Diagnostics use original source line/column but only
the first engine diagnostic is exposed. Source size and VM limits are
inherited from Blackwall. See the vendored docs for the engine contracts.

This is a compiler integration milestone, not complete language parity.
No automatic fallback is performed on compiler errors.
