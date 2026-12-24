# torno-theme

The colours and sizes Torno's interface draws with, and the theme state a host sets.

- `Tokens`: every colour and metric. `Tokens::get()` is the palette to paint with.
- `ColorVision`: modes that move state colours apart for protan, deutan and tritan vision.
- `Borders`, `Bevel`: what a theme file may override.
- `TabTable`, `TabAccent`: the accent of each ribbon tab.
- `apply`: installs the tokens into egui.
- `ndl`: Nodalia Design's engineering palette with Torno's accent.

Appearance values come from Nodalia Design (`nodalia-theme`). The exceptions are the axis and
sketch colours shared with `torno-engine`, `icon_strokes`, which belong to the icon set, the
blueprint paper, which is the blue of the built-in Blueprint theme file, and the width of a form's
label column, for which Nodalia Design has no value narrow enough.

State is per UI thread, except the tab table (set once per process) and the current tab accent
(kept in each `egui::Context`).

```bash
cargo test -p torno-theme
```

Licensed under MIT OR Apache-2.0.
