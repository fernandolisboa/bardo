# Motion guide (C++): the reference engine as a sidecar (issue #623)

`engine/` is the reference engine of the open repository
`cth9191/cpp-motion-guide`, copied unchanged (MIT, `engine/LICENSE`; the
commit is in `engine/README.md`). `film_json.cpp` is Bardo's one fixed film
for it: it reads a guide in the format `bardo.motion-guide/1` from the file
named by `MOTION_GUIDE_SCENE` and draws it with the engine's own shapes,
step for step as `crates/domain/src/motion_guide/sample.rs` samples it.

`cargo xtask build-motion-guide` builds it with MSVC, on Windows only, into
`.motion-guide/`: `d3d11/` (the Direct3D 11 `Guide.dll`, `film.exe`,
`preview.hlsl`) and `cpu/` (the processor's `Guide.dll`, `film.exe`), with
the Microsoft C++ runtime beside each `film.exe`. `cargo xtask package`
ships that folder as `motion-guide\` beside `bardo.exe`. It is built in CI,
never on the user's computer.

`film.exe` must start with its own folder as the working directory: the
Direct3D 11 engine opens `preview.hlsl` by a relative path.
