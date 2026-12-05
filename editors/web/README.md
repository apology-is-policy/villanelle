# Villanelle v2 Rails Web Workbench

A 100% client-side, static browser IDE and interactive host test-bench for **Villanelle v2 Rails** (`docs/v2/surface.md`), powered by `villanelle-v2` compiled to `wasm32-unknown-unknown` inside a cancellable Web Worker.

## Features

- **Smart Rails Structural Editing (`src/rails/smartRails.ts`)**:
  - Pressing `Enter` always preserves rail continuity (`│`, `║`, `┆`, clean `[Y9]` blank rail lines), opens `│ ... ╵` bodies after `control` signatures, promotes `└` to `├` when adding decision arms, and auto-expands `[U7]` contract arms on vertical `Δ call(...)` decisions (with single `Ctrl+Z` reverting to a plain `│ └ ` arm).
  - Pressing `Shift+Tab` or `Shift+Backspace` explicitly outdents one rail level (`│ ║ ┆ ` → `│ ║ ` → `│ `, restores prior `├` → `└` when stepping out of an empty `└ `, or closes an unclosed body with `╵`).
  - Pressing `[` on an empty `│ ` or `│ ║ ` rail morphs it into a `╞═ ` or `│ ╠═ ` path junction (`[Y5]`).
  - Plain `Backspace` reverts the last auto-glyph to literal ASCII or deletes/joins an empty rail line cleanly without changing rail depth.
- **Three-Tier Glyph Authoring (`src/rails/transliterate.ts`)**:
  - Context-aware live `[G8]` ASCII auto-substitution (`delta `, `exit `, `where `, `move `, `=>`, `!=`, `<=`, `&&`, `// `, …) with single-`Backspace` revert to ASCII (never triggers inside strings, comments, `//!` directives, member accesses, or declaration names).
  - Backslash `\abbr` completions (`\fa`, `\in`, `\map`, `\0`, `\div`, …).
  - Clickable **Glyph & Scaffold Assist Bar** above the editor.
- **Two-Stage Live Proof Checking & Certificates**:
  - Fast syntax/elaboration diagnostics (~120 ms) + Phase 3 `ROBDD + Th_ℤ` proof checking (~340 ms idle, tick-bounded with automatic `<1 ms` WASM recovery and Worker cancellation), surfacing `✓`/`✗` gutter badges, concrete counterexamples, deterministic solver counts, and `[V5]` proof certificates re-verifiable in the independent kernel.
- **Dual Execution Modes (`Run & Host` Inspector)**:
  - **Batch `//! run` Scenarios**: Differential execution across both the **Oracle** and **Erased** interpreters.
  - **Interactive Host Stepper**: Step through `extern control` and `await` calls interactively, inspect/choose outcomes and payloads, rewind & branch from any earlier step in the timeline, and save any interactive run as a repeatable `//! run` test with one click.
- **Multi-Tab Workspace, Halcyon Instrument Themes, & Zero-CDN Packaging**:
  - Defaults to **Carbon Optics** (`#050607` / `#121516` / `#C7B98B` pale champagne) with a 15-theme **Halcyon Display Theme** switcher (`Carbon Optics`, `Signal Amber`, `Abyssal Sonar`, `Oxidized Archive`, `Combine Relay`, `Deus Ex Access`, `System Shock Node`, `SiN Network`, `Black Mesa Lab`, `Strogg Process`, `Genera Ivory`, `Mineral Sage`, `Warm Logic`, `Daylight`, and `Nightjar`) updating all UI surfaces and Monaco syntax tokens together.
  - Bundled `DejaVu Sans Mono` (default) and `JuliaMono` WOFF2 fonts guaranteeing uniform cell-width rail alignment on every OS, `localStorage` tab persistence, compressed `#vn2=` Share URLs, and a searchable slide-over `Library` drawer with preview-on-click and multi-file corpus examples.

## Local Development

```sh
cd editors/web
npm install
npm run build:wasm   # Compiles villanelle_v2_wasm.wasm from ../../v2
npm test             # Runs Smart Rails, transliteration, and end-to-end WASM tests
npm run dev          # Starts Vite dev server
npm run build        # Produces self-contained static bundle in editors/web/dist/
```
