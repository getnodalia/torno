# torno-look

Torno's look, ready to install into the UI kit (`torno-ui-kit`), which ships no artwork,
faces or themes of its own. Torno installs it from here, and so can any other host that wants
the same look: one copy of each piece.

| Item | What it is |
|---|---|
| `install(ctx)` | Everything: `install_tables()` and `fonts::install(ctx)`. Call it before the first frame and in every test context |
| `install_tables()` | The process-wide parts: the icon set, the glyphs and the built-in themes |
| `icons::DATA`, `icons::SET`, `icons::install()` | The icon masters (`icons/design/svg`), colour roles, accents, default accents and aliases (`palette.toml`, `aliases.toml`), compiled by `build.rs`; the set over them; installing it |
| `glyphs::GLYPHS`, `glyphs::install()` | The code-drawn glyphs (transport, caption, badges, pin, cross, breadcrumb, compass ends, agent pointer, brand mark), with `compass` and `pointer` |
| `fonts::definitions()`, `fonts::apply(ctx, defs)`, `fonts::install(ctx)`, `fonts::ARCO_TECNICA`, `fonts::ARCO_MONO` | Nodalia Arco Técnica (four weights) and Arco Mono bound to the kit's weight families, egui's faces after them and Hack last |
| `themes::BUILTIN`, `themes::install()` | The built-in theme files (`themes/*.json`) |

A host that draws Torno's icons plus a few masters of its own installs
`torno_ui_kit::icons::IconSet::extended(torno_look::icons::DATA, extension)` with
`torno_ui_kit::icons::install`, then the other parts (`glyphs::install`, `themes::install`,
`fonts::install`). The extension's masters, aliases and default accents win a name both have.

The workspace tab table is the app's, not the look's. The accent ramps are in `torno-theme`.

Licences: the code and artwork are MIT OR Apache-2.0; the Nodalia Arco faces are SIL OFL 1.1 and
come from the `nodalia-arco` crate, which carries their licence text. The IBM Plex files in `fonts/`
(SIL OFL 1.1, licence text beside each) are test samples and are not embedded. Every file has a row in the repository's
ATTRIBUTION.md. Read `icons/AGENTS.md` and `icons/STYLE_GUIDE.md` before icon work.

## Licence

This crate is part of Torno's brand and interface, under the Torno Brand and Interface
Licence ([LICENSE](LICENSE)). Use it as part of Torno; using it in another program or product
needs the maintainers' written permission first.
