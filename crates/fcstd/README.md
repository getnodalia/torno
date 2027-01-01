# nodalia-fcstd

Nodalia's reader of FreeCAD `.FCStd` files. It turns the shapes FreeCAD shows into exact bodies
of `nodalia-brep`: no tessellation, and no code from FreeCAD or Open CASCADE. The archive layout
is FreeCAD's; the shape format is the ASCII BREP of Open CASCADE's public documentation.

```rust
let document = nodalia_fcstd::read(&bytes)?;
for body in &document.bodies {
    println!("{} hidden={} faces={}", body.name, body.hidden, body.brep.face_count());
}
```

## What is read

- One body per solid, loose shell or group of loose faces, named with the object's label.
- Hidden objects stay, marked `hidden`; a hidden group or part hides what it holds.
- Placements of parts, `App::Link` objects and their arrays, and Draft link arrays.

## What is not

- Binary BREP (`.bin`) entries; each is reported in `Document::warnings`.
- Links into other files.
- Offsets of free surfaces, offsets of curves other than lines and circles, uneven scaling,
  faces without a boundary and edges without ends. A body that needs one is left out with a
  warning naming it.
- The design history: only the stored shapes are read.

## Tests

`cargo test -p nodalia-fcstd`. The fixtures are made by `tests/fixtures/make.py` with FreeCAD.
The corpus test is ignored: point `NODALIA_CAD_CORPUS` at a folder of `.FCStd` files and run
`cargo test --release -p nodalia-fcstd --test corpus -- --ignored --nocapture`.
