# Owner design notes: measured from apple.com

Source: https://www.apple.com/es/, measured in Chrome on 9 December 2026 at a 1440 x 900 window. The desktop values are computed styles; the values for 1068 px and 734 px and below come from the site's own CSS media rules. These notes extend spec section 10. Where they disagree with a value in `web/src/tokens.css`, these win for the **marketing pages** (landing, pricing, charity, problem pages). The **signed-in app** follows the iOS patterns in spec 10.3 (grouped lists, sheets, rounded cards); use the colours, type, buttons and spacing below there too.

Take the patterns and the numbers, never the assets. Do not copy Apple's logo, icons, photos, product names, copy, or the SF Pro web font files: those are Apple's. Use the system font stack from spec 10.2, which renders San Francisco on Apple devices.

## 1. Colour

| Role | Value | Where Apple uses it |
|---|---|---|
| Body text on light | `#1d1d1f` (rgb 29,29,31), not pure black | All body copy and headlines on white or grey |
| Text on dark | `#f5f5f7` (rgb 245,245,247), not pure white | Headlines and subheads on dark tiles |
| Page background | `#ffffff` | Body |
| Light tile / footer background | `#f5f5f7` | Every light content tile, the footer |
| Dark tile background | `#000000`, or a deep brand colour for seasonal tiles | Hero tiles |
| Primary button fill | `#0071e3`; hover `#0076df`; pressed `#006edb` | Filled pill buttons |
| Link and secondary button colour | `#0066cc` | Text links, outlined pill buttons, their 1 px border |
| Focus ring | `2px solid #0071e3`, offset `1px` | Every focusable element; `-7px` offset inside the nav |
| Footer text | `rgba(0,0,0,0.56)`; links `rgba(0,0,0,0.72)`; column titles `rgba(0,0,0,0.88)` | Footer |
| Nav bar | `rgba(0,0,0,0.8)` with `backdrop-filter: saturate(180%) blur(20px)` | Global navigation |
| Nav links | `rgba(255,255,255,0.8)` | Global navigation |

One accent colour (the blue) does all the "act here" work. Everything else is neutral. No gradients on interface elements, no shadows on tiles, no borders around content.

Change for our tokens: `label` on the web becomes `#1d1d1f` (not `#000000`), dark-mode text `#f5f5f7`, `grouped-background` `#f5f5f7`, `tint` for filled buttons `#0071e3`, links and outlined buttons `#0066cc`.

## 2. Type

Two optical families: a **Display** cut at 20 px and up, a **Text** cut below. With the system stack, browsers choose the right cut themselves. Tracking is tight, and the numbers below matter.

| Style | Desktop (> 1068 px) | ≤ 1068 px | ≤ 734 px | Weight | Letter spacing |
|---|---|---|---|---|---|
| Hero tile headline | 56 / 60 | 48 / 52 | 32 / 36 | 600 | -0.005em (desktop), +0.002em (phone) |
| Hero tile subhead | 28 / 32 | 24 / 28 | 19 / 23 | 400 | +0.007em |
| Promo tile headline | 40 / 44 | 32 / 36 | 32 / 36 | 600 | normal |
| Promo tile subhead | 21 / 25 | 19 / 23 | 19 / 23 | 400 | +0.011em |
| Body | 17 / 25 | 17 / 25 | 17 / 25 | 400 | -0.022em (-0.374 px) |
| Button, large | 17 / 20 | 17 / 20 | 17 / 20 | 400 | -0.022em |
| Button, small | 14 / 18 | 14 / 18 | 14 / 18 | 400 | -0.016em (-0.224 px) |
| Banner text | 14 / 20 | 14 / 20 | 14 / 20 | 400 | -0.016em |
| Nav links, footer | 12 / 16 | 12 / 16 | 12 / 16 | 400 | -0.01em (-0.12 px) |

Rules seen on the page:
- At most three sizes inside one tile: headline, subhead, button.
- Headlines are short, one line, end with a full stop, and are centred.
- Subheads are one or two lines, never a paragraph.
- Weight 600 for headlines, 400 for everything else. No bold body text, no italics.

## 3. Layout and spacing

**Global navigation**
- Height 44 px, full width, fixed to the top.
- Content capped at 1024 px wide with 22 px side padding, centred.
- Links spaced by 8 px padding on each side; icons 14 px wide.

**Banner under the nav** (one line of information plus a link ending in `›`)
- 53 px tall, white, text centred, 14 px.

**Hero tiles** (the first three blocks)
- Full bleed, edge to edge, square corners, about 692 px tall on desktop.
- 12 px of white between stacked tiles; the gap is the only divider.
- Padding: 56 px top, 63 px bottom (54/61 at ≤ 1068 px; 39/43 at ≤ 734 px).
- Copy block centred; widest headline block about 540 to 670 px. Copy sits either at the top with the image below, or at the bottom over the image.
- Headline to subhead: 6 px. Subhead to buttons: 17 px. Between the two buttons: 17 px.

**Promo grid** (the smaller tiles further down)
- Two columns of equal width, 12 px gap, 12 px outer padding (each tile 702 px at a 1440 window).
- One column at ≤ 734 px, with no outer padding: tiles go edge to edge on a phone.
- Tile about 580 px tall; padding 53 px top, 60 px bottom. Square corners.

**Footer**
- `#f5f5f7` background, content capped at 980 px with 22 px side padding.
- Columns of 12 px links; titles the same size, darker, not bold.

**Breakpoints:** 1068 px and 734 px (also 480 px for the smallest phones). Design at 390 first, check 734 to 1068, then 1440.

**Rhythm:** the space comes from big tiles and small fixed gaps. Inside a tile everything is centred on one vertical axis. There are no sidebars, no multi-column text and no cards inside tiles.

## 4. Buttons

| Variant | Spec |
|---|---|
| Primary, large | Pill (`border-radius: 980px`), `#0071e3` fill, white 17 px text, padding `11px 21px`, 44 px tall |
| Secondary, large | Same pill, transparent, `1px solid #0066cc` border, `#0066cc` text. Hover: fill `#0076df`, text white |
| Small (in promo tiles) | 14 px text, padding `8px 15px`, 36 px tall; same colours |
| Neutral secondary (on light, when blue is too loud) | Transparent, border and text `#1d1d1f`; hover fill `#272729`, text white |

- Buttons come in pairs: the filled one first ("Learn more"), then the outlined one ("Buy").
- Never more than two buttons in a tile.
- Text links end in `›` and use `#0066cc`.
- Every button and link has the 2 px blue focus ring when reached by keyboard.

## 5. Media gallery

- Captions are 21 / 25 in `#f5f5f7` over the image.
- Controls: a row of dots and a play/pause control in a pill (`border-radius: 999px`), 56 px tall, 16 px side padding.
- Autoplay can always be paused.

## 6. What to take for our product

**Landing page**
1. Dark hero tile with one headline ("The world is for the brave." works) and a one-line subhead.
2. Two pill buttons: "Start free" (filled) and "See how it works" (outlined).
3. A second, light `#f5f5f7` tile showing the three steps.
4. A two-column promo grid (pricing, interview practice, charity) with the 12 px gaps.
5. The footer exactly as measured.

**Onboarding question card**
- Centred, one question per screen.
- The question at the promo-headline size (40 desktop, 32 phone).
- Options as large tappable rows at least 44 px tall, on `#f5f5f7` or white with the 12 px rhythm between them.
- One filled primary button at the bottom.

**Dashboard and the rest of the app**
- Body 17 px, `#1d1d1f` on white, grouped sections on `#f5f5f7`.
- Translucent nav exactly as measured.
- Rounded cards are allowed here (iOS patterns), but keep one accent colour, no shadows, and the type and tracking above.

**Dark mode**
- Black background, `#f5f5f7` text, `#1d1d1f` for raised surfaces.
- The same blue for buttons; `#2997ff` for links on dark, so they stay readable (this value is from a third-party reference, not measured on this page).

## 7. Check before a screen is done

Run this alongside spec 10.5:

- [ ] Text is `#1d1d1f` / `#f5f5f7`, never pure black on white or white on black
- [ ] One accent blue; links `#0066cc`, filled buttons `#0071e3`
- [ ] Type sizes and letter spacing match section 2 at all three widths
- [ ] Buttons are pills with the measured padding and heights
- [ ] Gaps between tiles are 12 px; tile padding matches section 3
- [ ] Copy centred on one axis; at most headline, subhead and two buttons per tile
- [ ] No shadows, gradients, borders around content, or more than one accent
- [ ] Focus ring visible on every interactive element
