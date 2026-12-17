# Ghostbook UI Audit & Redesign Options

**Date:** 2026-12-17 · **Scope:** `crates/ghostbook-app/src/lib.rs` (the entire UI surface) · **Toolkit:** egui/eframe 0.28
**Method:** line-by-line code audit against current values + egui 0.28 defaults verified from source. Companion visual preview: [`ui-preview.html`](ui-preview.html).

---

## TL;DR

The UI is functional but reads as a prototype: **no type scale, no spacing rhythm, two unlinked accent blues, content flush against the window edge, fixed-width fields that overflow at the minimum window size, and errors displayed in the faintest text style.** None of this is structural — it's all solvable with a design-token layer plus targeted component rewrites.

Three directions are proposed (Section 4). **Recommendation: Option B — "Modern Card"**, which fixes every P0/P1 issue while staying native to egui's immediate-mode strengths and working equally well at 360 px (Android) and on the desktop.

---

## 1. Audit findings

Findings are prioritized: **P0** = broken or actively hurts usability · **P1** = hierarchy/legibility · **P2** = cohesion & polish · **P3** = details.

### P0 — Layout bugs

| # | Finding | Location | Problem | Fix (applies to every option) |
|---|---------|----------|---------|-------------------------------|
| P0-1 | **Settings token field overflows the window** | `show_settings`, `desired_width(420.0)` | Window min width is **360 px** (line 512) but the field alone is 420 px + a Show button → horizontal overflow/clipping on small windows and phones | Responsive width: `f32::INFINITY` capped at `ui.available_width() - button` |
| P0-2 | **Import row overflows** | `show_follows`, `desired_width(320.0)` | 320 px field + Import button + count label ≈ 550 px ≫ 360 px min | Stack into two rows on narrow widths, or fluid widths |
| P0-3 | **Feed content is flush to the window edge** | `show_feed` ScrollArea | Card Frame only has *inner* margin; the scroll area itself has zero horizontal padding → cards touch the left/right window borders, the single biggest "amateur" tell | Wrap scroll content in an outer margin (16 px horizontal, per option) |
| P0-4 | **Errors render in the faintest style** | status bar: `.small().weak()` | The status line carries failures ("Refresh failed…", "Token invalid…") but is styled at 9 px + ~50 % opacity — the least legible text in the app | Severity styling: error = `error_fg_color`, success = `success_fg_color`, neutral = secondary color; never `.weak()` for status |
| P0-5 | **Destructive actions look identical to primary actions** | Settings: Save/Clear · Follows: Add/Remove | "Clear" and "Remove" are visually equal to "Save"/"Add" → mis-clicks, especially on touch | Destructive = red fg, no fill; Primary = accent fill; Secondary = default |

### P1 — Typography

| # | Finding | Detail |
|---|---------|--------|
| P1-1 | **No type scale is configured** | `style.text_styles` is never touched, so egui defaults apply: **Small 9.0 px, Body 12.5 px, Button 12.5 px, Heading 18.0 px** (verified in egui 0.28 `style.rs`). 12.5 px body and 9 px captions are below modern app norms and too small for Android at arm's length. |
| P1-2 | **Arbitrary one-off sizes** | Day headers hardcode `.size(16.0)` — sits awkwardly between Body (12.5) and Heading (18): three competing "levels" that don't form a scale. |
| P1-3 | **Heading overuse** | Top title, "Follows", "Settings", "Add manually", "No posts found" are all the same 18 px heading → no page hierarchy. |
| P1-4 | **`.weak()` used as a general-purpose secondary style** | Meta rows, status, reports, hints — all at 9 px/50 % opacity. Fails contrast on the dark card fill (#1e1e24). |
| P1-5 | **Two timestamps per post** | Every card shows `time_ago()` ("5m ago") *and* absolute "%b %d, %H:%M" — redundant. Relative belongs inline; absolute belongs in a hover tooltip (`on_hover_text`). |

### P1 — Spacing rhythm

| # | Finding | Detail |
|---|---------|--------|
| P1-6 | **No spacing scale** | Ad-hoc `add_space` calls of **4, 6, 8, 12, 60** px + `item_spacing (10, 8)`. No 4/8/12/16/24 rhythm → inconsistent breathing room between same-class elements (e.g. 4 px between cards but 8 px between day groups; 6 px inside card before message). |
| P1-7 | **Card gap too tight** | 4 px between stacked cards makes them read as one blob. |
| P1-8 | **Day header double-rule** | Bold blue label + `ui.separator()` directly beneath every header → visual noise competing with cards; the follows list also puts a separator after *every* row (zebra noise). |

### P2 — Color & elevation

| # | Finding | Detail |
|---|---------|--------|
| P2-1 | **Two unlinked blues** | Day headers `#78b4ff`, avatar `#466eb4` — neither is tied to `visuals.selection`, `hyperlink_color`, or widget active states. Links use egui's default hyperlink color (a third blue). |
| P2-2 | **Card ≈ background** | Card fill `#1e1e24` vs panel fill default `gray(27) #1b1b1b` — ~1.1:1 contrast, so cards have no presence/elevation. |
| P2-3 | **No hover/press feedback on cards or rows** | Cards use `Sense::hover()` for the avatar only; nothing responds to the pointer → feels static. |
| P2-4 | **Widget palette is hand-rolled** | `#18181c / #26262c / #34343c / #42424e` set only on `bg_fill`; strokes, rounding, and extremes (`extreme_bg_color` for text fields) still use egui defaults → inputs and buttons don't match the custom grays. |
| P2-5 | **`dark_mode = true` flag set but `Visuals::dark()` never applied** | `Style::default()` already resolves to dark visuals today, but the code *intends* a dark theme and expresses it via a flag rather than configuring `Visuals` deliberately — fragile if egui defaults ever change. |

### P2 — Components

| # | Finding | Detail |
|---|---------|--------|
| P2-6 | **Top bar has no hierarchy** | Title + tagline left; Refresh, a separator, and three flat `selectable_label` tabs right. Refresh (primary action) has the same weight as navigation; the active tab's state is subtle. |
| P2-7 | **Search field is ad-hoc** | Emoji "🔍" as a bare label, then a text field, then a `small_button("✕")` that **appears only when text exists** → row reflows on first keystroke. |
| P2-8 | **Mixed icon languages** | 👻 ⟳ 📦 🔍 📎 + text arrows ↗ ✕ in one UI. (egui bundles `emoji-icon-font`, so they *do* render — but as uneven monochrome glyphs of varying weight.) |
| P2-9 | **Tiny touch targets** | `small_button` rows in Follows ("Remove" / "View posts") ≈ 16 px text + small padding — well under the 44 px Android guideline. |

### P3 — Details

| # | Finding | Detail |
|---|---------|--------|
| P3-1 | Empty state is a hardcoded `add_space(60.0)` + plain heading — no icon, no action button ("Refresh" / "Clear search"). |
| P3-2 | Follows rows: name + id on one line, actions right-aligned, separator per row → dense and noisy. |
| P3-3 | Settings is a flat stack of labels; no grouping into "Token" / "About" cards. |
| P3-4 | Import report / validation messages appear as raw lines, not styled inline feedback. |
| P3-5 | The tagline "read-only feed" uses `.small().weak()` next to an 18 px heading — baseline misalignment risk and near-invisible. |

---

## 2. Current de-facto tokens (what the code actually specifies today)

| Token | Current value | Issue |
|-------|--------------|-------|
| Body text | egui default **12.5 px** | Too small |
| Caption | egui default **9.0 px** (`.small()`) | Too small; used for most meta |
| Heading | egui default **18.0 px** | Used everywhere → no hierarchy |
| Day header | **16 px**, `#78b4ff` | Off-scale; third blue |
| item_spacing | **10 × 8** | Fine base, but overridden ad-hoc everywhere |
| add_space calls | 4 / 6 / 8 / 12 / 60 | No rhythm |
| Card fill / radius / pad | `#1e1e24` / 10 / 12 | No elevation, no hover |
| Card gap | 4 | Too tight |
| Widget fills | `#18181c #26262c #34343c #42424e` | Only bg_fill set; strokes/extremes default |
| Panel fill | egui default `#1b1b1b` | Unlinked to widget grays |
| Accents | `#78b4ff` (headers), `#466eb4` (avatar), default hyperlink | Three blues, unlinked |
| Content margin | **0** | Cards flush to edge |
| Field widths | 420 / 320 px fixed | Overflow at 360 px min width |
| Window | 420 × 760, min 360 × 600 | OK — fixes must target ≤ 360 |

---

## 3. Foundation — shared by all options

Every option is built on the same token layer (this part is not a choice; it fixes P0/P1):

**Type scale** (installed via `style.text_styles`):

| Role | A: Compact | B: Modern | C: Editorial |
|------|-----------|-----------|--------------|
| Heading (page title) | 16 | 17 | 20 |
| Section / day header | 13 strong | 14 strong | 20 strong |
| Body | 13 | 14 | 15 |
| Button | 12.5 | 13 | 14 |
| Caption | 11 | 12 | 12.5 |

**Spacing scale (4-px base):** `4 · 8 · 12 · 16 · 24` — all raw `add_space` numbers snap to it.
**Radius scale:** card `10` (A: 6) · input/button `6` · avatar full.
**Palette roles:** `bg-panel`, `bg-card`, `bg-elevated(hover)`, `stroke-subtle`, `text-primary #e8e8ee`, `text-secondary #9aa0ad` (replaces `.weak()` for meta), `accent` (your Section-5 choice), `error`, `success`.

**Cross-option code fixes (in the spec of every option):**
1. Fluid field widths (fixes P0-1/2), outer content margin (P0-3), severity-styled status bar (P0-4), destructive/primary button roles (P0-5).
2. Relative time inline + absolute time as `on_hover_text` (P1-5).
3. Unified accent: headers, links, selection, primary button all read from one constant (P2-1).
4. One icon language (Section 5, choice).
5. Card hover feedback via allocate-then-paint pattern; minimum `interact_size` bumped toward 36–40 px height for touch (P2-3/9).

---

## 4. The three options

> Visual side-by-side: open **[`ui-preview.html`](ui-preview.html)** in a browser.

### Option A — "Compact Native" · desktop-first, dense

*Feels like a native GTK/Qt feed reader. Maximum information per screen, minimal chrome.*

- **Density:** body 13 / caption 11 · card padding 10 · radius 6 · content margin 10 · card gap 6 · item_spacing (8, 6)
- **≈ 5–6 posts visible** at the default 760 px window height
- **Cards:** flat — fill only 4 % lighter than panel, hairline stroke, no shadow, hover = stroke brightens only
- **Top bar:** 32 px-tall single row; tabs stay right but become text with an underline for active; Refresh becomes a small text button
- **Day header:** 13 px strong, accent-tinted, *no separator line* (spacing does the grouping)
- **Follows:** 26 px rows, separators removed, actions on hover only (desktop)
- **Icons:** text-only (choice can override)
- **Best for:** desktop/BSD users who want maximum signal; least "designed" look
- **Code touch:** smallest — mostly numbers in `new()` + `show_*` spacing

### Option B — "Modern Card" ⭐ *recommended* · balanced, mobile-safe

*Feels like a modern reader (Threads/Reeder-class): clear hierarchy, real cards, calm accent.*

- **Density:** body 14 / caption 12 / button 13 · card padding 14 · radius 10 · content margin 16 · card gap 8 · item_spacing (10, 8)
- **≈ 3–4 posts visible** at default height — comfortable touch spacing
- **Cards:** fill `bg-card`, 1 px `stroke-subtle`, **hover → elevates** (fill lightens + stroke takes accent at 30 %); author row and message get clear size contrast (14 strong vs 14 regular vs 12 meta)
- **Top bar:** active tab = pill with `bg-elevated` fill; **Refresh = accent-filled primary button**; title drops the tagline to a caption or removes it
- **Day header:** 14 px strong in accent + 8 px breathing room, *no separator*
- **Search:** field with leading monochrome glyph **pinned inside the frame**; clear "✕" always present (dimmed when empty) → no reflow
- **Status bar:** severity colors (error red / success green / neutral secondary), 12 px, not weak
- **Buttons:** primary (accent fill) / secondary (default) / destructive (red text) roles
- **Follows:** rows ≥ 40 px tall, no per-row separators (spacing only), actions as labeled buttons
- **Settings:** groups become cards ("Token", "About") with 16 px padding
- **Best for:** the actual product goal — polished, smooth, works on Android *and* desktop
- **Code touch:** medium — one `style` overhaul + rewrite of card/top-bar/status components

### Option C — "Editorial Reader" · reading comfort, distinctive

*Feels like a long-form reader (Matter/Reader-class): type-led, almost no boxes.*

- **Density:** body **15** / caption 12.5 / day header **20** · content margin **24** · **max content width 640 centered** · cards replaced by **hairline dividers** (no fills)
- **≈ 2–3 posts visible** — slowest, most readable
- **Type does the work:** author 15 strong, message 15, meta 12.5 secondary; day headers become full section titles with a 2 px accent rule beneath
- **Top bar:** minimal — title left, tabs as underlined text, Refresh as text+glyph
- **Color:** near-monochrome; accent appears only in day rules, links, and selection
- **Hover:** row background tint instead of cards
- **Best for:** making the feed feel premium/unique; costs information density
- **Code touch:** largest — new centered-width layout wrapper + list-row component replacing cards

### Comparison

| Criterion | A Compact | **B Modern** | C Editorial |
|---|---|---|---|
| Fixes all P0 issues | ✅ | ✅ | ✅ |
| Android touch-friendliness | ⚠️ tight targets | ✅ best | ✅ but sparse |
| Posts per screen | ✅ 5–6 | 3–4 | ⚠️ 2–3 |
| Distinctiveness | ⚠️ plain | ✅ polished | ✅✅ most |
| Reading comfort | 3 | 4 | ✅ 5 |
| Implementation risk/effort | ✅ low | medium | ⚠️ high |
| Fits egui's strengths | ✅ | ✅ | ⚠️ fights the toolkit |

---

## 5. Cross-cutting choices (independent of direction)

**Accent** (one constant drives headers, links, selection, primary buttons):

| Choice | Value | Character |
|---|---|---|
| **Soft Blue** ⭐ | `#6ea8fe` | Modern, calm, distinct from Facebook; high contrast on dark |
| Facebook Blue | `#4d94ff` (dark-tuned `#1877F2`) | Familiar/on-brand for a Facebook client |
| Emerald | `#34d399` | FOSS/distinctive; strong contrast, zero FB association |
| Monochrome | `#e8e8ee` | Zero-chroma; accent appears only via weight/underline |

**Icons:**

| Choice | Detail |
|---|---|
| **Monochrome glyphs** ⭐ | One curated set (↻ search magnifier ✕ ⧉ …) at uniform stroke weight; replaces the emoji/arrow mix |
| Keep emoji | 👻 ⟳ 📦 🔍 📎 as-is (they render via egui's bundled icon font) — fastest, least consistent |
| Text-only | No glyphs at all — "Refresh", "Search", "Import backup" — cleanest, slightly more verbose |

---

## 6. Recommendation

**Option B (Modern Card) + Soft Blue + monochrome glyphs.**
It is the only option that maximizes polish *and* mobile safety at medium effort, and every P0 fix lands regardless. Option A is the fallback if you prefer density over presence; Option C if you want the feed to feel like a reading product and accept fewer posts per screen.

---

## 7. Implementation plan (once an option is chosen)

1. **Foundation commit** — token layer in `GhostbookApp::new()` (type scale, palette roles, spacing, `interact_size`), shared P0 fixes (fluid widths, content margin, status severity, button roles), helper constructors (`card_frame()`, `section_header()`, `status_bar()`).
2. **Component pass** — top bar/tabs, post card (+ hover, tooltip time), search field, follows rows, settings groups, empty state — per chosen direction.
3. **Verify** — `cargo fmt --check`, `cargo check` (CI), then visual check: desktop run + Android APK from a `v*` tag. All values live in one `mod theme` block so a later re-skin is a constants change.

**Files touched:** `crates/ghostbook-app/src/lib.rs` only (optionally split into `theme.rs` + `views/`), `README.md` screenshots.
**Constraints respected:** egui 0.28 APIs only (`Frame::none()`, `Rounding`, `Margin`), no new dependencies, MIT/FOSS, read-only behavior unchanged.

---

## 8. Risks

- **egui is immediate-mode:** hover elevation and sticky headers need explicit patterns (allocate-then-paint; no real sticky) — specced within toolkit limits.
- **Emoji glyphs** vary by bundled font coverage; the monochrome-glyph choice removes this risk entirely.
- **Contrast:** `text-secondary #9aa0ad` on `#1e1e24` ≈ 5.6:1 (WCAG AA for normal text) — chosen deliberately to replace `.weak()`.
- **No automated visual regression** in this repo — verification stays manual (screenshot per option) unless you later opt into snapshot testing (out of scope here).

---

## 9. Implementation record (v0.1.6 — Option A · Emerald · Monochrome glyphs)

**Selection made by the user (this session):** Direction **A — Compact Native**,
accent **Emerald `#34d399`**, icons **monochrome glyphs**. `docs/ui-preview.html`
was updated to render the mocks in the selected accent.

### Files

- **NEW** `crates/ghostbook-app/src/theme.rs` — the entire token layer:
  palette roles (`ACCENT`, `TEXT_PRIMARY/SECONDARY`, `PANEL/CARD/CARD_STROKE`,
  `FIELD_BG/BTN_BG/STROKE/SELECTION_BG`), verified glyph constants, type scale,
  spacing rhythm, `apply(&mut Style)`, plus component helpers
  (`card_frame`, `field`, `primary_button`, `destructive_button`, `caption`).
- **REWRITTEN** `crates/ghostbook-app/src/lib.rs` — all three views per spec A.
- `docs/ui-preview.html` — accent + selection markers updated.

### Spec → code checklist

| Audit item | Status |
|---|---|
| P0-1 fluid fields (search / token / import / follows) | ✅ `TextEdit::desired_width(INFINITY)` inside `theme::field`; Show button always beside token field |
| P0-2 narrow-window stacking (360 px) | ✅ import row stacks < 420 px; manual-add row stacks < 480 px |
| P0-3 outer content margin on feed | ✅ `Frame::none().inner_margin(symmetric(10, 8))` — cards no longer touch the edge |
| P0-4 status bar severity colors | ✅ `StatusKind {Info, Success, Error}` state + colored caption text |
| P0-5 primary/destructive buttons | ✅ emerald-fill `Save token`, red-text `Clear`, text `Validate` |
| P1-6 cards flat gray(37), radius 6, pad 10, hairline stroke, hover brighten | ✅ `theme::card_frame(hovered)`; hover via `Frame::show().response.hovered()` (1-frame lag) |
| P1-7 day headers 13 strong accent, no rule | ✅ |
| P1-8 follow rows: no separators, quiet actions | ✅ (see deviation 1) |
| P1-9 time on hover | ✅ absolute time in `on_hover_text`, relative shown inline |
| P1-10 empty state gets an action | ✅ Clear search / Refresh contextual button |
| P2-11 avatar initials 26 px, hash color from author id | ✅ |
| P2-12 author name clickable filter (not link-styled) | ✅ `Label::sense(click)` + primary-strong |
| P2-13 underline tabs, refresh rightmost text button | ✅ accent `Stroke::new(2.0)` painted at label bottom, clip-safe |
| P2-14 attachment/link captions 11 | ✅ |
| P2-15 single emerald accent constant | ✅ `theme::ACCENT` only |
| P2-16 type scale 16/13/12.5/11 | ✅ set on `style.text_styles` |
| P2-17 spacing rhythm item 6/8, button 9×4, radius 6, interact 40×26 | ✅ |
| P2-18 explicit `Visuals::dark()` (no `dark_mode` reliance) | ✅ every widget role configured |
| P2-19 `hyperlink_color = ACCENT`, no `override_text_color` | ✅ |
| P2-20 selection dark-emerald bg (readable) | ✅ `#1f4d3a` bg + emerald stroke |

### Glyph verification (bundled-font trap — caught before shipping)

Coverage was checked against egui 0.28's bundled proportional chain
(Ubuntu-Light → NotoEmoji-Regular → emoji-icon-font) by parsing each font's
`cmap`. **The old UI's search-clear “✕” (U+2715) is in NONE of them — it has
been rendering as a tofu box.** Verified-safe set in use:
`↻ refresh · 🔍 search · 📥 import · 📎 attachment · × clear · + add · ↗ external`.
Rejected as tofu-risk: `✕ ⌕ ⇩ ⧉ ＋ ↓ ✓ ● ➜`.

### Deviations from the written plan (deliberate)

1. **Follow-row actions are always-visible frame-less buttons**, not hover-only:
   matches `ui-preview.html` and is required on touch (Android), where there is
   no hover. Remove stays red, View stays secondary.
2. **Attachment icon is `📎`, not `🔗`** — only glyphs with verified coverage
   ship (🔗 was unverified).
3. **“View on Facebook ↗” is a real `Hyperlink` bound to the post permalink**
   (egui 0.28's `Link` has no `.url()`; `Hyperlink::from_label_and_url` does).

### Verification

- `cargo fmt --all -- --check` → clean.
- `cargo check -p ghostbook-app` → **0 errors, 0 new warnings** (the 4
  pre-existing `ghostbook-core` warnings are untouched).
- API facts confirmed from the egui 0.28.1 source before use: `Button` has no
  `text_color()` (color goes through `RichText`), `Frame::show().response` is
  hover-sense (card hover works), `Margin::symmetric` / `Label::wrap()` /
  `TextEdit::frame()` all exist.
