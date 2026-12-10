# Tokens

All values live in `web/src/tokens.css` and nowhere else. This file is the reference for what that file must contain. The starting values follow Apple's published system defaults as best recalled; check them against the current guidelines through Context7 before the first screen ships.

## Colour

| Token | Light | Dark |
|---|---|---|
| `tint` | #007AFF | #0A84FF |
| `label` | #000000 | #FFFFFF |
| `secondary-label` | rgba(60,60,67,0.60) | rgba(235,235,245,0.60) |
| `tertiary-label` | rgba(60,60,67,0.30) | rgba(235,235,245,0.30) |
| `background` | #FFFFFF | #000000 |
| `grouped-background` | #F2F2F7 | #000000 |
| `secondary-grouped-background` | #FFFFFF | #1C1C1E |
| `separator` | rgba(60,60,67,0.29) | rgba(84,84,88,0.60) |
| `success` | #34C759 | #30D158 |
| `warning` | #FF9500 | #FF9F0A |
| `destructive` | #FF3B30 | #FF453A |

`tint` means "tap here" and nothing else. `success`, `warning` and `destructive` carry status, always with a word or an icon as well, never colour alone. Text on a coloured or tinted surface must still meet WCAG AA; `tertiary-label` is for decoration and placeholders, not for text a person must read.

### Text variants

The table values of `tint`, `secondary-label` and `destructive` are below WCAG AA as text (`docs/decisions/OPEN.md` #15). Keep them for marks that are not text. For text use:

| Token | For |
|---|---|
| `tint-text` | Text and icons in the signal colour on any background |
| `tint-fill` with `on-tint` | The primary button: fill and the text on it |
| `tint-wash` | The tinted background of a secondary button or a selected row |
| `secondary-text` | Secondary text a person must read |
| `destructive-text` | Error messages and destructive actions |

**Changed by the owner's notes** (`docs/OWNER_DESIGN_NOTES.md`, which win over the table above; `web/src/tokens.css` holds these): `tint` and `tint-fill` #0071E3 in both themes (hover #0076DF, pressed #006EDB); `tint-text` #0066CC light, #2997FF dark; `label` #1D1D1F light, #F5F5F7 dark; `grouped-background` #F5F5F7 light; `secondary-grouped-background` #1D1D1F dark. Body and headline are 17/25 with tracking -0.022em, the button 17/20, the subheadline 14/20 with -0.016em and the caption 12/16 with -0.01em (they replace the 15 and 13 of spec 10.2; there is no footnote style), the question 32/36 (40/44 above 1068 wide). Every type style has a `--tracking-<style>` token, set on the line after `font: var(--font-<style>)`. A colour is written once as `light-dark(<light>, <dark>)`; `data-theme="light"` or `"dark"` on the root element forces a theme.

`web/src/tokens.test.ts` computes the contrast of every pairing in light and dark; add the pairing there when a component introduces a new one.

## Type

Font stack: `-apple-system, BlinkMacSystemFont, system-ui, "Segoe UI", Roboto, sans-serif`. Do not bundle or self-host Apple font files.

| Style | Size / line height (px) | Weight |
|---|---|---|
| large title | 34 / 41 | regular |
| title 1 | 28 / 34 | regular |
| title 2 | 22 / 28 | regular |
| title 3 | 20 / 25 | regular |
| question | 32 / 36, and 40 / 44 above 1068 wide | semibold |
| headline | 17 / 25 | semibold |
| body | 17 / 25 | regular |
| button | 17 / 20 | regular |
| callout | 16 / 21 | regular |
| subheadline | 14 / 20 | regular |
| caption | 12 / 16 | regular |

Written in `rem` (px divided by 16) so text scales with the user's setting. A screen uses at most four styles.

## Space and shape

| Token | Value |
|---|---|
| grid | 8 (4 for fine adjustment) |
| touch target | at least 44 by 44 |
| card radius | 16 to 20 |
| control radius | 10 to 12 |
| page gutter | 16 on phone, 20 to 24 above |

## Materials

Bars: translucent background, `backdrop-filter: blur(20px) saturate(180%)`, hairline `separator`. Solid fallback under `@supports not (backdrop-filter: blur(1px))`.

## Motion

Springs through `motion`, 200 to 350 ms, interruptible. Under `prefers-reduced-motion: reduce`, replace movement with a short opacity change or nothing.
