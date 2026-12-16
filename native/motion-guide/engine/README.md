# Reference engine (vendored for spike #606, shipped since #623)

These files are copied unchanged from the open repository
`cth9191/cpp-motion-guide` at commit
`59217c675c8528a8ebcd5c2c71b4d9f5f5cad00d`, under its MIT licence
(`LICENSE` here). `renderer.cpp` and `preview.hlsl` are the Direct3D 11
path, `cpu.cpp` the CPU fallback, `scene.hpp` the shapes, `film.hpp` the
frame loop a film plugs into, `compile.cmd` the MSVC build. The only film
built against them is `../film_json.cpp`, which reads a JSON scene.
Moved here from `spikes/motion-guide-probe/cpp/engine` for issue #623.
