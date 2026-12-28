# torno-ui-kit-next

Torno's UI kit written anew from behaviour specifications, on Nodalia Design
(`nodalia-theme`). It replaces `crates/ui-kit` package by package, and has its own package name
so that both can be in the workspace while migration is in progress (`torno-ui-kit` already
re-exports `dash`, `grid_tsv`, `recent_colors`, `drag`, `compare`, `framing`, `type_face`,
`keyboard_focus`, `icons`, `theme_files`, `blur`, `disclosure`, `frame`, `name_list`, `picture`,
`settings_search`, `wheel`, `reports`, `text`, and `fits_steadily` from here). When every remaining part is
ready, this directory takes the old package's place and name.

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
- Controls and forms: buttons and icon buttons, card footers and keyboard answers, checkboxes and
  choices, form rows, segmented values, folding sections, settings page layout and marks, text
  styles, progress and check results, completion popup, report lists, name lists, shortcuts and the
  search box, and the text context menu.
- Containers: `container` (`Container`, the one place that opens a host of its own over the
  window: surfaces, panels, modals, popups, feature windows, tooltips and the window ledger),
  `frame` (dialog widths and docking), `menu` (menus, rows, flyouts, the workspace menu),
  `radial_menu`.
- `blur`: the backing behind translucent surfaces, its wgpu compositor and what it reports. It
  draws nothing on the web or without a host GPU.
- Value fields (`fields`): text and number fields, sliders, dropdowns and searched pickers, drag
  on a row label, and the `Expressions` a host installs for its expression language.
- `table` (scrolling tables, sorting, resizable columns), `grid` (an editable grid over data the
  host owns) and `grid_tsv` (its clipboard form).
- `color`: colour fields and the picker.
- `test_support` (feature `test-support`): test context, events and a CPU rasteriser.

The names widgets publish in `torno_ui_registry` are part of the interface.

## Data of its own

`settings_search` finds settings by other words for the same thing. That table
(`src/settings_search/words.rs`) is Torno's, written for this crate. The crate ships no artwork.

## Not here yet

Panels and windows, theming and preferences, and the shell surfaces.

A stand-in for what a later package owns: `StageAction` is a minimal shape of the stage action.
