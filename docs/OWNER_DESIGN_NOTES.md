# Owner design notes: measured from lumalabs.ai

Source: https://lumalabs.ai/ (home, pricing), measured with a headless Chrome on 10 December 2026 at 1440, 1024, 768 and 390 wide. Values are computed styles. On 10 December 2026 the owner made this site the reference for the whole front end, the first page and the app (`docs/decisions/LOG.md` #89). These notes replace the ones measured from apple.com on 9 December, which are in this file's history. They win over spec section 10 and over the `apple-ui` skill wherever they differ; where they are silent, spec section 10 still holds (tokens only, 44 px targets, the four states, keyboard and screen reader, WCAG AA, reduced motion).

Take the patterns and the numbers, never the assets. Do not copy the reference's logo, images, video, product names or copy. Its typeface (Graphik) is commercial and is not used; see section 2.

**The idea in one line: minimal interface, maximum visual impact.** Black, white and a few greys. Large type set tight. One action per screen. Space instead of boxes. The pictures on the site are the product's own screens.

## 1. Colour

No accent hue. The signal is the inverse of the page: a black pill on white, a white pill on black.

| Role | Light | Dark | Measured where |
|---|---|---|---|
| Page | `#ffffff` | `#000000` | Body; dark sections |
| Text | `#000000` | `#ffffff` | Headings and text |
| Secondary text | `#666666` | `#8c8c8c` | The reference uses 115,115,115 on light; that fails AA on a grey panel, so ours is a step darker (#90) |
| Raised panel, field, chip | `#ededed` | `#191919` | Pricing cards, the promo chip; the dark feature card |
| Fine line | black at 10% | white at 16% | Card edges, list separators |
| Hairline under a bar | black at 30% | white at 30% | Under the navigation |
| Primary button | `#000000`, text white | `#ffffff`, text black | Every call to action |
| Primary, hover and pressed | `#333333`, `#4d4d4d` | `#d9d9d9`, `#bfbfbf` | Hover measured on dark; the rest follow it |
| Text under the hero headline | | white at 70% | Hero |

Status colours (success, warning, destructive) stay as in spec 10.2 and always come with a word or an icon. A chosen option, the chosen segment and a switch that is on are the inverse of the page, like the primary button.

A page is made of dark and light parts that follow one another. A part says which it is with the class `theme-dark` or `theme-light`; every colour inside follows. The app's own screens follow the system setting.

## 2. Type

One family, **Schibsted Grotesk** (SIL Open Font License, the file and the licence are in `web/src/fonts/`), served from our own origin. It was chosen by setting eight open-licence families beside the reference's headline; it is the closest in shape. Fallback: the system's sans-serif. OWNER CONFIRM (#90): license Graphik instead if you want the reference's exact face.

Headings are weight 500, never bold, and set tight. Text is weight 400.

| Style | Phone | From 768 | From 1024 | Weight | Tracking | Measured from |
|---|---|---|---|---|---|---|
| Display (hero headline) | 40 / 44 | 56 / 60 | 72 / 76 | 500 | -0.045em | Larger than the reference's 52: our hero has no film behind it, the type carries it |
| Statement (one large sentence) | 32 / 38.4 | 44 / 52.8 | 52 / 62.4 | 500 | -0.04em | Hero and mission line, 52 / 62.4 and 32 / 38.4 |
| Section heading, page title | 28 / 33.6 (title 32) | 40 / 48 | 48 / 57.6 | 500 | -0.04em | h2, 48 / 57.6 and 28 / 33.6 |
| Question | 28 / 33.6 | 36 / 43.2 | 36 / 43.2 | 500 | -0.04em | Ours |
| Feature title | 22 / 26.4 | 28 / 33.6 | 32 / 38.4 | 500 | -0.04em | h3, 32 / 38.4 and 22 / 26.4 |
| Title (a match, an empty state) | 22 / 28.6 | | | 500 | -0.03em | News titles, 22 |
| Lead | 18 / 23.4 | 22 / 28.6 | 22 / 28.6 | 500 | -0.04em | Second lines, 22 / 28.6 and 18 / 23.4 |
| Body, large | 18 / 25.2 | | | 400 | -0.03em | Card text, 18 / 25.2 |
| Body | 16 / 24 | | | 400 | -0.025em | Body, 16 / 24 at -0.4 px |
| Button | 16 / 24 (hero 18) | | | 500 | -0.025em | Buttons 14, 16 and 18, all 500 |
| Small | 14 / 20 | | | 400 | -0.028em | Small text, 14 at -0.4 px |
| Navigation link | 14, capitals | | | 500 | normal | The bar's links; 20 in the phone menu |

Rules: at most four styles on a screen. Headings are sentences, in sentence case, and end with a full stop when they are one. A heading of two sentences breaks between them. Running text is no wider than 768 px. Capitals are for the bar's links only.

## 3. Layout and spacing

- **Page:** content capped at 1280 px, centred, with a gutter of 32 px (24 on a phone). The app's own screens keep one column of 640 px.
- **Breakpoints:** 768 px (tablet) and 1024 px (desktop), the reference's. Build at 390 first, then 768, 1024 and 1440.
- **Sections:** 160 px above and below from 1024, 128 from 768, 80 on a phone. Between a section's heading and its content: 80, 64, 40.
- **Section heading:** set from the left, a second line under it in the secondary grey, both no wider than 768 px. Only the hero, a statement and the closing line are centred.
- **Media and panels:** radius 24 px. Cards 16. Fields and option rows 12. Buttons are pills.
- **Two of a kind** stand side by side from 768 and one under the other on a phone, 20 px apart.
- **No shadows on content, no borders around content.** A panel is set off by its fill. Fine lines separate rows of a list.

## 4. Buttons and controls

| Variant | Spec |
|---|---|
| Primary | Pill, the inverse of the page, weight 500. 44 tall with 24 px at the sides; 48 tall with 32 px and 18 px text in a hero |
| Secondary | The same pill filled with the raised grey, text in the text colour |
| Plain | Words only, weight 500; 70% under the pointer |
| Small (in a bar) | 32 tall, 12 px at the sides, 14 px text; under a finger it is still a 44 px target |

- One primary action on a screen. Hover changes the fill or dims to 70% in 150 ms; a press scales to 98%.
- A link inside a sentence is the text colour, weight 500, with a fine underline.
- The focus ring is 2 px in the text colour, 2 px away from the control.
- An option row is a raised grey row 56 tall; the chosen one is the inverse of the page.
- A segmented control is a pill with a fine edge; the chosen segment is the inverse of the page.

## 5. Navigation

- **The site's bar:** 64 tall, fixed, the name on the left, the parts of the page as links in capitals, then a small primary pill ("Sign in"). Clear over the top of the hero; once the page scrolls it takes the colours of the part under it (white bar on light parts, black on dark) with a hairline that stops at the gutters.
- **On a phone** the links move into a menu: two lines that become a cross, a black screen under the bar, the links one under the other at 20 px in capitals, the way to an account at the bottom. Escape closes it; the page behind is inert while it is open.
- **The app's bar** is the same 64, with the name where the site has it; it is clear over the large title and solid, with a fine line, once the title scrolls under it.

## 6. The first page

Dark and light parts in turn. In order:

1. **Hero (dark).** The headline in two lines ("The world is / for the brave."), one line under it, one primary pill. Behind it, rows of role titles drift slowly, barely visible, and one lights up now and then: every posting read, a few that fit. Still for people who ask for less motion.
2. **The product's first screen** stands on the edge between the hero and the next part: the matches screen, drawn by the product's own components with example data.
3. **A statement (light)**, centred: what the product does in one sentence, and one quieter line on where the roles come from.
4. **How it works (light).** A heading from the left, then a control with three steps (questions, CV, matches); each shows its real screen on a black stage and two lines of words. The stage keeps one height, so nothing moves when the step changes.
5. **Reasons (dark).** One example reason set as large as a headline on a charcoal panel, marked as an example, then two points in words under hairlines.
6. **Your data (light).** Two grey frames with the settings' own rows: download everything, delete it all.
7. **Closing (dark).** The second brand line and the same primary pill.
8. **Footer (light).** The name, the parts of the page, the two ways in, the year.

Rules for the pictures: they are the product's own components with invented people and employers (`web/src/site/previews.tsx`), each one image with a description to assistive technology, never a screenshot file and never a stock photograph. The page says nothing the product does not do today.

## 7. Motion

- One entrance, on the hero: the two lines of the headline, its second line and its button rise 24 px and fade in, one after the other, over 800 ms.
- A part of the page rises and fades in once, as it first comes into view. Nothing plays twice.
- Hover and press: 150 ms. A change of state: 250 ms. No parallax, nothing that loops except the hero's backdrop, which is slow (three minutes a turn) and stops when the hero is out of view.
- Everything has a `prefers-reduced-motion` form: there, nothing moves.

## 8. Check before a screen is done

Run this alongside spec 10.5:

- [ ] Black, white and the greys of section 1 only; no accent hue, no gradient, no shadow on content
- [ ] One primary action, and it is the inverse of the page
- [ ] Headings weight 500 with the tracking of section 2; at most four styles on the screen
- [ ] Headings and text start at the left edge of the column unless the screen is a hero, a statement or sign-in
- [ ] Looked at, in a browser, at 390, 768, 1024 and 1440 wide, light and dark: no sideways scroll, no clipped or overlapping element, line breaks that read well
- [ ] Every touch target at least 44 px; the focus ring visible on every control
- [ ] Still and complete with `prefers-reduced-motion`
- [ ] `axe` reports nothing (`docs/sim/axe.mjs` scans every screen)
