# nodalia-3dm

Nodalia's reader of Rhino `.3dm` files. It turns the solids and surfaces of a model into exact
bodies of `nodalia-brep`, in millimetres: B-reps, extrusions and free surfaces are not
tessellated. No code from openNURBS or any other reader; the format is read from a description of
the one McNeel publishes. Experimental.

```rust
let document = nodalia_3dm::read(&bytes)?;
for body in &document.bodies {
    println!("{} hidden={} faces={}", body.name, body.hidden, body.brep.face_count());
}
```

## What is read

- Files written by Rhino 2 and later.
- One body per solid (a B-rep of several separate closed parts gives several) or per sheet,
  named with the object's name, else its layer's name.
- Hidden objects, and objects on hidden layers or under them, stay and are marked `hidden`.
- Blocks, also inside other blocks, moved, mirrored and scaled where they are used.
- A B-rep that fails the kernel's check is kept, with a warning naming it and the first fault.

## What is not

- Meshes and SubD objects; `Document::warnings` says how many were left out.
- Models saved by Rhino 1, B-reps of the layout Rhino 2 used before 3.x, and blocks whose
  content is in another file. Each is reported.
- Curves, points, annotations, materials, colours and the history.

## Speed

Reading the file is fast; most of the time goes into the kernel's check of every body, which runs
on several threads. It is slow on large trimmed NURBS faces, and a damaged or crafted file can
keep it busy for minutes.

## Tests

`cargo test -p nodalia-3dm`. The fixtures are made by `tests/fixtures/make.py` with rhino3dm.
The corpus test is ignored: point `NODALIA_CAD_CORPUS` at a folder of `.3dm` files and run
`cargo test --release -p nodalia-3dm --test corpus -- --ignored --nocapture`.
