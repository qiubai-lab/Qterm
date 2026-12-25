---
name: qterm-gpui-design
description: Design system, token catalog, typography, three-theme material rules (Dark, Light, Cyberpunk), and zero-layout-shift engineering contract for the Qterm GPUI native desktop client (`desktop-gpui/`). Use whenever creating, styling, refactoring, or reviewing any GPUI view, panel, dialog, popover, chrome bar, or theme token.
---

# Qterm GPUI Design System

This skill is the canonical reference for visual design, tokens, typography, materials, and layout stability in `desktop-gpui/app/src/`.

## 1. Design Direction

- **Compact & High-Density**: A pro terminal workbench where content (terminal grids, file trees, diffs, logs) dominates. Chrome stays tight (`36 px` titlebar, `28 px` block headers, `58 px` utility rail, `28 px` standard controls).
- **Clean & Architectural**: Clear visual hierarchy through subtle surface elevation (`canvas` -> `surface` -> `panel_bg` -> `raised` -> `floating_bg`), crisp `1 px` hairlines (`subtle` / `border`), and disciplined corner nesting (`radius::XL` > `LG` > `MD` > `SM`).
- **Tactile & Refined**: Layered shadows (ambient + contact + `1 px` top inset highlight) in `theme/materials.rs`. No muddy oversized glows or unmotivated gradients.
- **Zero Layout Shift**: Opening/closing popovers, dialogs, tooltips, notices, validation errors, hover actions, focus rings, or changing window state (focus/maximize/pin) must **never** change the position or height of any sibling or parent component.

## 2. Source-of-Truth Files

| Concern | Canonical File | Rule |
| --- | --- | --- |
| Geometry, spacing, radii, typography, motion | `desktop-gpui/app/src/design.rs` | Never hardcode magic pixel sizes for controls, fonts, or radii. |
| Semantic palette & font stacks | `desktop-gpui/app/src/theme.rs` | Must match `scripts/fixtures/theme-tokens.json` for all 3 themes. |
| Gradients, shadows, scrims, translucent surfaces | `desktop-gpui/app/src/theme/materials.rs` | Only place where `rgba(0x...)` literals are allowed. |
| High-contrast accessibility override | `desktop-gpui/app/src/theme/contrast.rs` | All new materials must check `if self.high_contrast`. |
| Reusable primitives | `desktop-gpui/app/src/ui.rs` | Prefer `ReadOnlyText`, `read_only_frame`, `action_button`, `ghost_icon_button`, `tool`, `badge`, `status_badge`, `block_banner`, `feedback_slot`, `hairline`, `section_heading`, `list_row`, `empty_state`, `dialog_shell`, `modal_backdrop`, `tip`, `icon`. |

## 3. Token Catalog (`crate::design`)

### 3.1 Spacing (`design::space`) — 4 px grid with 2 px half-step
- `XXS = 2` (micro gaps, badge/icon nudges)
- `XS = 4` (tight element gaps, tooltip vertical padding, stage gutter)
- `SM = 6` (icon-to-label gap inside buttons, dense bar padding)
- `MD = 8` (standard gap between controls, menu horizontal padding)
- `LG = 12` (section spacing, dialog horizontal padding, button horizontal padding)
- `XL = 16` (dialog header/body padding, card padding)
- `XXL = 20`, `XXXL = 24` (spacious empty/lock states)

### 3.2 Corner Radii (`design::radius`) — Nested Rule
Child radius must always be smaller than parent radius:
- `XS = 3` — inline tags inside terminal headers
- `SM = 4` — badges, keycaps, close buttons inside tabs
- `MD = 6` — buttons, inputs, tool buttons, menu rows, tabs, tooltips
- `LG = 8` — terminal/tool blocks, popovers, cards, notices, rail items
- `XL = 10` — modal dialogs, lock screen card

### 3.3 Component Geometry (`design::size`)
- **Shell**: `TITLEBAR = 36`, `TAB = 26`, `BLOCK_HEADER = 28`, `RAIL_WIDTH = 58`, `RAIL_ITEM_WIDTH = 48`, `RAIL_ITEM_MIN = 38`, `RAIL_ITEM_MAX = 48`, `STAGE_GUTTER = 4`
- **Controls**: `CONTROL_XS = 20` (inline chip buttons), `CONTROL_SM = 24` (toolbar icon buttons), `CONTROL_MD = 28` (inputs, buttons, dialog actions), `CONTROL_LG = 32` (prominent actions / search bar)
- **Lists & Menus**: `ROW = 26`, `ROW_DETAIL = 38`, `MENU_ROW = 28`, `MENU_ROW_DETAIL = 38`, `MENU_HEADER = 28`, `MENU_MAX_HEIGHT = 400`
- **Dialogs & Feedback**: `DIALOG_HEADER = 52`, `DIALOG_FOOTER = 48`, `FEEDBACK_LINE = 16`, `NOTICE_HEIGHT = 36`, `TOOLTIP_MAX_WIDTH = 320`
- **Read-only output**: `READ_ONLY_TEXT_MIN` reserves three `Type::BODY_SM` lines, vertical padding and a constant border. The viewport grows to consume the remaining height.
- **Icons**: `ICON_XS = 12`, `ICON_SM = 14`, `ICON_MD = 16`, `ICON_LG = 18`

### 3.4 Typography (`design::Type` & `design::Typography`)
Always apply via `.typo(Type::...)` so font size, whole-pixel line height, and weight stay coupled. Never use fractional sizes (`9.5`, `10.5`, `11.5`) or omit `line_height` on CJK text (CJK requires `>= 1.25x` leading).

| Role | Size / Line | Weight | Use |
| --- | --- | --- | --- |
| `Type::MICRO` | `9 / 12` | `MEDIUM` | Rail captions, badges, protocol chips |
| `Type::CAPTION` | `10 / 14` | `NORMAL` | Shortcuts, counters, timestamps, feedback slots, tooltips (`MEDIUM`) |
| `Type::LABEL` | `11 / 14` | `MEDIUM` | Form labels, menu headers, section overlines |
| `Type::BODY_SM` | `11 / 16` | `NORMAL` | Inputs, dense list rows, subtitles, tab labels (`MEDIUM`) |
| `Type::BODY` | `12 / 18` | `NORMAL` | Default workbench text, menu items, descriptions |
| `Type::BODY_STRONG` | `12 / 18` | `MEDIUM` | Buttons, emphasized row titles |
| `Type::TITLE_SM` | `13 / 18` | `SEMIBOLD` | Panel headings, settings section titles |
| `Type::TITLE` | `14 / 20` | `SEMIBOLD` | Dialog titles |
| `Type::DISPLAY` | `18 / 24` | `SEMIBOLD` | Lock screen / empty-state headlines |

### 3.5 Font Stacks (`crate::theme`)
Configured once at startup via `theme::configure_fonts(cx)`, which embeds SIL OFL 1.1 fonts (`desktop-gpui/app/assets/fonts/`) directly into GPUI via `text_system().add_fonts(...)`:
- **UI Font (`theme::ui_font()`)**: Applied once at `#workbench` root.
  - Embedded primary: **`Inter`** (`Inter-Variable.ttf`, optical size + full weight axis + native `tnum`)
  - Windows CJK fallback: `HarmonyOS Sans SC` -> `MiSans` -> `Noto Sans SC` -> `Microsoft YaHei UI` -> `Microsoft YaHei` -> `SimSun`
  - macOS CJK fallback: `PingFang SC` -> `Hiragino Sans GB`
  - Linux CJK fallback: `HarmonyOS Sans SC` -> `Noto Sans CJK SC` -> `Source Han Sans SC` -> `WenQuanYi Micro Hei`
- **Monospace (`theme::mono()` / `theme::mono_font()`)**: Terminal grid, paths, hashes, shortcuts, numeric inputs.
  - Embedded primary: **`JetBrains Mono`** (`JetBrainsMono-Regular.ttf`, `JetBrainsMono-Bold.ttf`) + platform CJK fallbacks
  - System fallback: `Cascadia Mono` / `SF Mono` / `Consolas` / `DejaVu Sans Mono`
- **Selectable Font Presets (`theme::FontPreset`)**: 4 presets switchable live in System Settings -> Appearance (persisted to `device/font-preset-gpui.json`), each previewed in its own actual UI + mono font:
  - `Modern` (default): `Inter` + `JetBrains Mono` + `HarmonyOS Sans SC / Noto Sans SC`
  - `Studio`: `Geist` + `Fira Code` + `Noto Sans SC / HarmonyOS Sans SC`
  - `Engineer`: `Inter` + `Cascadia Mono / SF Mono` + `HarmonyOS Sans SC / Noto Sans SC`
  - `Classic`: OS native UI (`Segoe UI / .SystemUIFont`) + `Consolas / Menlo` + `Microsoft YaHei UI / PingFang SC`
- **Tabular Figures (`theme::tabular_figures()`)**: Apply `.font_features(theme::tabular_figures())` to counters, byte sizes, latency, timers, and numeric steppers so changing digits never jitter horizontally.

## 4. Three-Theme & Material Contract

Qterm supports **Dark**, **Light**, and **Cyberpunk**, plus system **High Contrast** (`theme.high_contrast == true`).

- **Dark (Obsidian & Mint)**: Deep charcoal canvas (`#090a0c`), restrained elevated surfaces (`#111316` / `#191b1f`), mint accent (`#75e6cf`), subtle white specular top inset (`rgba(0xffffff1a)`).
- **Light (Mineral Paper & Jade)**: Cool mineral canvas (`#f3f5f4`), crisp white cards (`#ffffff`), jade accent (`#167b69`), soft slate shadow (`rgba(0x1b26222e)`), lighter modal scrim (`rgba(0x141b1848)`).
- **Cyberpunk (Night City Slate & Neon)**: Midnight blue-slate canvas (`#07090d`), electric cyan focus/tabs (`#00ddeb`), acid yellow primary/signature (`#fcee0a`), crisp coral active endpoint (`#ff6b75`). Keep neon edges thin (`1 px` border + tight `10 px` active blur) so it stays sleek and legible, never muddy.
- **High Contrast**: Every material helper in `theme/materials.rs` must branch on `if self.high_contrast` and return flat solid fills, full-opacity borders, and empty shadows (`Vec::new()`).

**Rules**:
1. Never write `rgb(0x...)` or `rgba(0x...)` outside `theme.rs`, `theme/materials.rs`, and `theme/contrast.rs`.
2. Use `t.scrim_bg()` for every modal backdrop, `t.floating_bg()` / `t.floating_border()` / `t.floating_shadow()` for dialogs and popovers, `t.tooltip_shadow()` for tooltips and notices, `t.input_focus_shadow()` for focused inputs, `t.button_surface_shadow(primary)` for action buttons, and `t.active_row_bg()` + a `2 px` left `selection_marker` indicator strip for active list/menu rows.
3. Any semantic color token change in `theme.rs` must be mirrored in `scripts/fixtures/theme-tokens.json` so `native_themes_match_shared_theme_tokens_fixture` passes.

## 5. Zero-Layout-Shift Engineering Contract

Violating any rule below is a bug:

1. **Constant Border Width**: Never toggle `.border_1()` or `.border_2()` conditionally on hover, active, selected, or focus. Always declare `.border_1()` unconditionally and switch `.border_color(...)` between the active color and `transparent_black()`.
2. **Constant Font Weight**: Never switch `FontWeight` on hover, active, or selected states (e.g., `if active { SEMIBOLD } else { NORMAL }`). Weight changes alter glyph advance width and shift centered/inline text. Differentiate state with color, surface fill, border, or a dedicated indicator bar.
3. **Explicit Heights**: Every fixed control (`button`, `input`, `tab`, `menu item`, `list row`) must set an explicit `.h(px(size::...))` and `.flex_shrink_0()`. Do not rely on padding + text line height to implicitly size controls.
4. **Reserved Feedback Slots**: Never conditionally insert an error or status row into normal flex flow (`if let Some(err) { body = body.child(...) }`). Always render `ui::feedback_slot(err, danger, t)` with fixed `size::FEEDBACK_LINE` (`16 px`) so validation messages appear in place without pushing buttons or fields.
5. **Overlay-Only Transient Layers**: Dialogs, popovers, tooltips, drag previews, and notices must be `.absolute()` layers (using `t.scrim_bg()` or `clamp_origin`) so opening/closing them never triggers a relayout of the workbench stage, titlebar, or rail.
6. **Hover-Revealed Actions**: Actions that appear only on hover (such as a tab close button or row action icons) must either:
   - be positioned `.absolute()` inside a parent that already reserves matching horizontal padding, or
   - stay mounted with constant width and toggle opacity/pointer state.
7. **Fixed Dialog & Multi-Step Geometry**: Dialogs and multi-step wizards (e.g., Settings, Merge Wizard, Connection/Vault Managers) must keep a constant outer width and consistent body height across tabs/steps, with internal `.overflow_y_scroll()` on the body.
8. **Window State Stability**: Maximizing, restoring, pinning, or activating/deactivating the window must never change titlebar height (`size::TITLEBAR`), button widths, or stage padding.
9. **Motion Discipline**: Use `motion::duration(ms, cx.reduce_motion())` and the shared helpers in `crate::ui` (`animate_modal_panel`, `animate_backdrop`, `animate_popover_panel`, `animate_toast`):
   - **Dialogs**: `motion::DIALOG = 150 ms` enter (`ease_out_quint`, `6 px → 0` + `opacity 0 → 1`), `motion::DIALOG_EXIT = 110 ms` exit (`ease_in_cubic`, `0 → 4 px` + `opacity 1 → 0`), driven via `Workbench::closing_dialogs` so dismissal never blocks new interactions.
   - **Popovers / Pickers / Menus**: `motion::POPOVER = 110 ms` enter (`4 px → 0`), `motion::POPOVER_EXIT = 85 ms` exit (`0 → -3 px`), driven via `Workbench::closing_popover`.
   - **Tooltips**: `motion::TOOLTIP = 85 ms` (`ease_out_cubic`, `2 px → 0` + `opacity 0 → 1`).
   - **Notices / Toasts**: `motion::TOAST = 140 ms` enter / `motion::TOAST_EXIT = 120 ms` exit, auto-dismissing after `NOTICE_DISMISS_INFO_MS = 2400 ms` (info/success) or `NOTICE_DISMISS_WARN_MS = 4200 ms` (warning/error), pausing on hover with `NOTICE_HOVER_GRACE_MS = 1200 ms` resume delay.
   - **Controls**: `motion::SPRING_CONTROL` / `SPRING_TONE` for switches and sliding pills, `opacity::PRESSED = 0.82` for tactile press feedback. Animate only `opacity`, `color`, `BoxShadow`, or absolute/relative overlay offsets. Never animate `width`, `height`, `padding`, or `margin` of flow elements.

### 5.1 Selectable read-only output

Use this pattern for non-secret, copyable long values, including OpenSSH public keys, generated commands, paths and diagnostic output. Keep password and private-key reveal and copy policies separate.

- **Fill available space.** When the output is the last content block in a bounded panel, give it the remaining height with flex. Reserve the toolbar, feedback and footer. Keep a readable minimum and scroll the text inside its frame. Very short windows may scroll the outer detail area to reach that minimum. A short value, loading state, error or selection must leave the same frame geometry.
- **Select the original text.** Use `ui::ReadOnlyText` with `ui::read_only_frame` for wrapped technical output. Show a text cursor, support drag selection across visual lines and provide keyboard select-all and copy (Cmd+A/C on macOS, Ctrl+A/C elsewhere). Preserve original spacing, Unicode and line endings. Soft wraps are visual only. Never truncate a copyable value or turn it into an editable field.
- **Keep a full-copy button.** Label its scope clearly (e.g. “复制全部”). The button copies the complete original value even with a partial selection. The keyboard shortcut copies only the selection. Empty selections, loading messages and errors must never overwrite the clipboard. Keep feedback in the existing status slot.
- **Scope selection to the value.** Keep selection offsets through resize and theme changes. Clear the selection when leaving the output or changing its source. Use the theme's selection background and foreground together, including in High Contrast.

Reference implementation in `desktop-gpui/app/src/vault/detail_view.rs`. Run `QTERM_SMOKE_SCENE=public-key cargo run --locked -p qterm-desktop -- --smoke` from `desktop-gpui/` to verify the pattern with synthetic data.

## 6. Review Checklist Before Merging Any GPUI UI Change

- [ ] All sizes, radii, gaps, and typography come from `crate::design` (`size`, `radius`, `space`, `Type`, `Typography`).
- [ ] Zero raw hex colors (`rgb(0x...)` / `rgba(0x...)`) outside `theme/`.
- [ ] Verified in all 3 themes (Dark, Light, Cyberpunk) and High Contrast mode.
- [ ] No conditional `.border_1()`, no conditional `FontWeight`, no in-flow error row insertion, no hover-induced width/height change.
- [ ] Read-only long output fills its available height, supports partial and full copy, and preserves the source text across visual wraps and resizing.
- [ ] Dynamic numeric counters use `theme::tabular_figures()`.
- [ ] Animations respect `cx.reduce_motion()`.
- [ ] `cargo fmt --all -- --check`, `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`, and `cargo test` pass from `desktop-gpui/`.
- [ ] For window/overlay changes, run `QTERM_SMOKE_SCENE=layout_stability cargo run --locked -p qterm-desktop -- --smoke` on a graphical desktop to verify pixel-exact zero layout shift.
