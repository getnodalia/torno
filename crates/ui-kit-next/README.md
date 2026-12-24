# torno-ui-kit-next

Torno's UI kit written anew from behaviour specifications, on Nodalia Design
(`nodalia-theme`). It will replace `crates/ui-kit` once every part of it is here; until then
nothing links it, and it has its own package name so that both can be in the workspace. When it
takes the old directory's place it takes the old package name too.

Licence: MIT OR Apache-2.0.

## Public API

- `type_face`: weight families (Nodalia Design's IBM Plex names), and when a CJK face is needed.
- `text`: `paint_text`. At the root: `dashed_line`, `ContentWidth`, row and header heights,
  `dimension`, `fits_steadily`.
- Keyboard: `install_keyboard_focus`, `select_all_text`, `cell_key`, cell landing,
  `value_fields` and the focus it reports.
- Small controls: `Icon`, catalog layout, comparison slider, disclosure, colour swatches,
  aspect tiles and frame guides, reorder helpers; `recent_colors`.
- `settings_search`: search of a settings window drawn page by page.
- `icons`: a host's SVG icons in role colours, Nodalia Design's line icons for interface symbols,
  and `icons::glyphs` for marks the host paints.
- `style`: every visual value the theme tokens do not give. Change looks there.
- `test_support` (feature `test-support`): test context, events and a CPU rasteriser.

The names widgets publish in `torno_ui_registry` are part of the interface.

## Data of its own

`settings_search` finds settings by other words for the same thing. That table
(`src/settings_search/words.rs`) is Torno's, written for this crate. The crate ships no artwork.

## Not here yet

Controls and forms, containers and menus, value fields and tables, panels and windows, theming
and preferences, and the shell surfaces. Tooltips are egui's until the containers arrive.
