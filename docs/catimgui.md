# CatImGui — first flagship library

Goal: build and distribute a real desktop application written in CatLang,
using native Dear ImGui without requiring Python.

Reference implementations (not dependencies by default):
- [Dear ImGui](https://github.com/ocornut/imgui): underlying C++ GUI engine.
- [PyImGui](https://github.com/pyimgui/pyimgui): ergonomic high-level binding reference.
- [NimGL](https://github.com/nimgl/nimgl): generated native binding reference.
- [ImThemes](https://github.com/Patitotective/ImThemes): real-world Nim desktop theme editor.
- [cimgui](https://github.com/cimgui/cimgui) and [dear_bindings](https://github.com/dearimgui/dear_bindings):
  candidate generated C interfaces; select a pinned version after evaluation.

Start with a narrow safe host module, not arbitrary foreign pointers.
Explicitly model resource ownership, callbacks, thread affinity, frame
lifetimes, strings, mutable widget values and error cleanup. Keep C ABI
layout and raw pointers outside ordinary CatLang code.

Proposed first platform backend: GLFW + OpenGL 3. Evaluate distribution
requirements and platform compatibility before committing to it.

## Acceptance gates

- Native module registration/loading and verified ABI version.
- Floats, records, enums, mutable values, first-class functions and closures.
- Window creation, event polling, frame begin/end and deterministic teardown.
- Interactive demo: text, button, checkbox, slider, editable color, table.
- Automated headless binding tests plus actual desktop smoke tests.
- Theme serialization and live preview as an ImThemes-style second milestone.
- Build/package/run without Python or Rust installed on the user's machine.

This is a product target, not an implementation claim. CatImGui will live
outside the core compiler, with generated low-level bindings and a CatLang
high-level API. No new library repository is created by this decision.
