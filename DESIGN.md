# The `cotl.dev` Design System — *Orthogonal Instrument*

`cotl.dev` is designed as a precision technical and mathematical instrument for developers. Every visual decision reflects the formal structure of the `cotl` language itself: **restraint, concision, technical honesty, mathematical rigor, quiet artistry, and effortless developer ergonomics**.

---

## 1. Six Governing Principles

1. **Restraint Over Decoration.** No marketing stock illustrations, no rainbow gradients, no gratuitous motion. Whitespace, hairline borders, and typographic contrast create hierarchy.
2. **Show Code, Not Prose Walls.** Landing cards lead with executable `.cotl` source, real CLI invocations, and compact capability chips—never multi-paragraph marketing essays.
3. **Semantic Color Is Algebra (`Value ∩ Step = ∅`).** Color is never arbitrary ornament; it encodes `cotl`'s core syntactic invariant across both Light and Dark themes:
   - **Cobalt (`--blue`)** denotes **Pure Values (`V`)**: `fn`, `let`, `example`, `E = ∅`, Level 1 predicates, and verified invariants.
   - **Signal Rose (`--rose`)** denotes **Named Effectful Steps (`S`)**: `action`, `on`, `cotl effects`, `starts`/`writes`, Level 2/3 execution, and diagnostic alerts.
4. **Mathematical Honesty in Every Figure.** Every diagram and visual motif computes something real:
   - The **8-track ECMA-10 Punched Paper Tape** (`tape.html`) encodes true 7-bit ASCII byte values plus an authentic Track-8 even-parity check bit along a golden-ratio sprocket rail.
   - The **Sub-Turing Lattice** (`lattice.html`) renders `L1 ⊂ L2 ⊂ L3` alongside Gentzen natural-deduction judgments (`Γ ⊢ e : Value` and `Γ ⊢ s : Step`).
5. **Single-Frame Hairline Grids (Zero Box-in-Box Nesting).** A section has at most **one** outer rounded frame (`--r-lg`); internal regions, level rails, editor panes, spec ledgers, and side-by-side diffs divide strictly along straight `1px solid var(--rule)` hairlines and typographic rhythm—never by nesting rounded cards inside rounded cards or piling up pill tag clouds.
6. **Zero-Friction Developer Experience (DX).**
   - Every fenced code block across the documentation offers 1-click **`Copy`** and—for runnable `cotl` examples—1-click **`▶ Try`**, sending that exact code directly into the browser's `cotl-core` + `cotl-lsp` WebAssembly IDE Playground.
   - Left documentation navigation collapses non-current sections while expanding the active document's H2 + H3 outline; mobile viewports collapse navigation into a compact top drawer so content starts immediately above the fold.
   - Every responsive grid track uses `minmax(0, 1fr)` (enforced statically by `tools/verify.cotl`) so wide `<pre>` signatures scroll cleanly without clipping on mobile screens.

---

## 2. Semantic Token Specification (`site/assets/css/site.css`)

### 2.1 Dual-Theme Surface & Algebra Palette (WCAG 2.1 AA Verified `>= 5.36:1`)

| Token | Light (*Warm Architectural Stone*) | Dark (*Obsidian Slate*) | Semantic Role |
|---|---|---|---|
| `--paper` | `#f2f2ee` | `#0b0d11` | Canvas mortar & inset code/well background |
| `--surface` | `#ffffff` | `#131720` | Primary elevated Bento tile & article card |
| `--surface-2` | `#e9e9e3` | `#1b202d` | Segmented controls & inactive badge wells |
| `--ink` | `#15181e` | `#eceef4` | Primary headlines, identifiers & active UI |
| `--ink-2` | `#3d4352` | `#b4bdd0` | Body prose & secondary descriptions |
| `--ink-3` | `#565e70` | `#8894ae` | Metadata, line numbers, kickers & captions |
| `--blue` | `#0047ff` | `#7aa5ff` | **Pure Values (`V`)**, `fn`, Level 1, links |
| `--rose` | `#c20a5b` | `#ff6ba6` | **Effectful Steps (`S`)**, `action`, `effects`, errors |

`tools/verify.cotl` computes exact sRGB relative luminance (`pow_2_4` Taylor/Halley series) on every build and rejects any foreground/background pair below `4.5:1`.

### 2.2 Modular Type Scale & Tabular Numerals

- **Sans (`--sans`):** `"Suisse Intl"`, `-apple-system`, `"Inter"`, `"PingFang SC"`, `"Noto Sans CJK SC"` — crisp editorial legibility with balanced CJK spacing.
- **Mono (`--mono`):** `"JetBrains Mono"`, `"SF Mono"`, `"Cascadia Mono"`, `"Noto Sans Mono CJK SC"` — zero-ambiguity glyphs for code, CLI flags, metrics, and Gentzen rules.
- **Scale Tokens:**
  - `--text-xs`: `0.72rem` (`11.5px`) — uppercase kickers, badges, statusbar & tape labels
  - `--text-sm`: `0.8125rem` (`13px`) — code blocks, navigation items, tables & compact chips
  - `--text-base`: `0.9375rem` (`15px`) — editorial documentation prose (`line-height: 1.65`)
  - `--text-lg`: `1.125rem` (`18px`) — card titles & `h3` subheadings
  - `--text-xl`: `1.3125rem` (`21px`) — `h2` section headings with `1.618rem` Cobalt baseline accent
  - `--text-2xl`: `clamp(1.6rem, 2.3vw, 2.15rem)` — document `h1` & Bento stage titles
  - `--text-display`: `clamp(2.1rem, 3.3vw, 3.45rem)` — sculptural two-tone masthead (`540` weight + `46%` muted continuation)
- **Tabular Metrics:** All line numbers, cursor coordinates, byte counts, ratios (`97.2%`, `40/40`), and latencies (`38 ns`) enforce `font-variant-numeric: tabular-nums`.

### 2.3 Concentric Geometry & Rhythm

- `--r-xs: 0.275rem` (`4.4px`) — inline `<code>` & diagnostic tags
- `--r-sm: 0.45rem` (`7.2px`) — buttons, inputs, autocomplete items & inner wells
- `--r-md: 0.72rem` (`11.5px`) — code windows, `<pre>` blocks & dropdown menus
- `--r-lg: 0.95rem` (`15.2px`) — outer Bento tiles, `.dark-stage`, and `.article` cards
- `--r-pill: 999px` — capsule CTAs, status pills & segmented tab bars
- `--pane-gap: 0.75rem` (`12px`) — structural mortar between Bento panes

---

## 3. Automated Enforcement

The Design System is enforced continuously in CI (`cotl run tasks.cotl verify` -> `tools/verify.cotl`):

1. **Design Token Presence:** Verifies that `:root` defines the complete modular typography (`--text-*`), concentric radius (`--r-*`), and dual-algebra color tokens.
2. **WCAG 2.1 AA Contrast Proof:** Verifies every `(--ink|--ink-2|--ink-3|--blue|--rose)` × `(--paper|--surface)` pair in both Light and Dark palettes.
3. **Mobile Grid Safety:** Rejects bare `grid-template-columns: 1fr` so wide code blocks never clip on mobile viewports.
4. **Compiler-Verified Snippets:** Runs `cotl fmt --check` and `cotl check` in parallel (`parallel 8`) across every `.cotl` script, documentation code block, and IDE Playground preset.
