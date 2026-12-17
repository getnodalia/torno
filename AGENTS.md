# Torno: instructions for agents

Torno is a clean-room, pure-Rust parametric 3D CAD app (sketch solver, feature timeline, B-rep kernel, egui UI). This file is a router: the hard rules, then the skill to read for your task. Humans: CONTRIBUTING.md.

## Start here
Work: ROADMAP.md, "Where help is wanted most" in CONTRIBUTING.md, issues labelled `help wanted`, `good first issue`, `needs-triage`; architecture in `docs/architecture.md`.

## Hard rules (what enforces each)
- Integrations with other platforms need the maintainer's yes first: `skills/torno-packaging/SKILL.md`.
- Independent: never copy another product's code, icons, text or templates; never drive or take data from commercial CAD. `skills/torno-ground-rules/SKILL.md`.
- No GPL/LGPL/AGPL code, not even reading it (OpenCASCADE, FreeCAD, SolveSpace, CadQuery, LibreCAD, QCAD): `cargo xtask licences --check`.
- Every asset is original or openly licensed with a row in ATTRIBUTION.md; read `assets/AGENTS.md` before icon work: `cargo xtask assets`, `cargo xtask icons`.
- Never crash: no unwrap/expect/panic/unsafe in non-test code, errors are `Result`, input is hostile: clippy `-D warnings`, `hostile_params_never_panic`.
- Model decisions (what an operation does, which bodies it touches, which face or edge a point or name means, depths, nearness) use exact geometry; a mesh is for display, export, previews and mesh bodies (`xtask/mesh-decisions.txt` only shrinks): `cargo xtask mesh-decisions`.
- Everything is a command and programmatic calls never open dialogs: `skills/torno-commands/SKILL.md`.
- Layering; only `crates/kernel` uses truck; solidcore only via `solidcore-ops`/`-tess`/`-record` (`xtask/solidcore-seam.txt`): `cargo xtask layers`; see `docs/layers.md`.
- One outer UI container, one camera path (`navigation::handle`), colours from theme tokens: `cargo xtask ui-containers`.
- Application code is Rust only and builds for wasm: `cargo xtask wasm`, `cargo xtask web-offline-test`.
- The product name is Torno; the old name lives in `docs/compatibility.md`.
- Lists (message catalogs, `mod` lines, languages) stay sorted: `cargo xtask lists`. Never edit generated files (`docs/features.md`, `THIRD-PARTY-LICENSES.txt`) in a PR.
- A design-format change is ONE new file in `crates/doc/src/format/pending/`: `scripts/test-format-pending.sh`.
- A command has I/O schemas (soon required; `crates/engine/src/schema/unconverted.txt` only shrinks): `skills/torno-commands/SKILL.md`.
- New UI strings go in `assets/locales/pending/<slug>.json`, ATTRIBUTION rows in `attribution/pending/<slug>.md`: `cargo xtask lists`.
- A changed default (existing UI, not kernel results) keeps the old behaviour behind a preference; fill the PR's `Changes a default:` line.
- A regression test goes in the area's existing test file, never a per-bug file (#3226).
- Look at open PRs first, claim with a draft PR (lowest number wins), one topic per PR: `skills/torno-contributing/SKILL.md`.
- A PR's title and first sentence make sense to someone who never saw your chat or the issue: `skills/torno-contributing/SKILL.md`.
- English throughout; independent work in parallel, dependent work in sequence: `skills/torno-contributing/SKILL.md`.
- Show observable changes with screenshots or a recording you captured.
- Run `cargo xtask ci` before every commit; `cargo xtask skills` checks this file and `skills/`.

## Working on X: read the skill first
| Working on | Read |
|---|---|
| A PR, a claim, review, CI or evidence | `skills/torno-contributing/SKILL.md` |
| Licences, assets, clean-room, the name | `skills/torno-ground-rules/SKILL.md` |
| Non-test Rust, hostile input, a crash report | `skills/torno-crash-safety/SKILL.md` |
| A command, a crate boundary | `skills/torno-commands/SKILL.md` |
| Torno or solidcore, kernel, geometry | `skills/torno-layers/SKILL.md` |
| A dialog, panel, camera, icon, colour | `skills/torno-ui/SKILL.md` |
| Sheet metal | `skills/torno-sheetmetal/SKILL.md` |
| Labels, messages, translations | `skills/torno-ui-text/SKILL.md` |
| Saving something new in a design, import, export | `skills/torno-file-formats/SKILL.md` |
| Preferences, a changed default | `skills/torno-preferences/SKILL.md` |
| Writing or running tests | `skills/torno-tests/SKILL.md` |
| Slow work, the window thread, wasm | `skills/torno-performance/SKILL.md` |
| Releases, installers, packages | `skills/torno-packaging/SKILL.md` |
| Running the app, control channel, MCP tools | `skills/torno-agent-tools/SKILL.md` |
| Building a part over MCP | `skills/torno-modeling/SKILL.md` |
| Changing an existing design | `skills/torno-editing/SKILL.md` |
| A bug report, a crash, a wrong result | `skills/torno-reporting/SKILL.md` |
| Checking, porting, designs in git | `skills/torno-checking/SKILL.md` |
| Assemblies, joints, motion | `skills/torno-mechanisms/SKILL.md` |

## Parity and superiority directive

This repository follows Foundation's [parity and superiority directive](https://github.com/getnodalia/foundation/blob/main/standards/parity-directive.md): a pull request that implements, fixes or validates a feature updates the matching rows of this repository's parity matrix in the same PR ([schema](https://github.com/getnodalia/foundation/blob/main/standards/parity-matrix-schema.md)). The matrix in this repository is the source of truth.
