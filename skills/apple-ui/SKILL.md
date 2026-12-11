---
name: apple-ui
description: Use when building, changing or reviewing any screen, component or style in web/. The design requirement of docs/OWNER_DESIGN_NOTES.md and spec section 10 in full - principles, tokens, type, spacing, materials, motion, icons, the first components, what to avoid and the definition of done for a screen.
paths: web/**
---

# Apple-like interface

## Overview

Spec section 10 is a requirement, not a preference: a screen that works but does not meet it is not done. Follow Apple's Human Interface Guidelines. Do not copy Apple's logos, icons, wordmarks or product imagery, do not bundle Apple font files, and do not use SF Symbols.

Sibling files: `tokens.md` (every token and its value) and `components.md` (a recipe for each first component).

## When to use

Before writing or changing anything under `web/`, and when reviewing a screen. The `apple-design-reviewer` subagent judges against this skill.

## Steps

1. **Principles first.**
   - Clarity: content first, one primary action per screen, plain words.
   - Deference: the interface recedes. Whitespace, not borders. No decoration without a job.
   - Depth: at most three visual planes (background, content, overlay), conveyed by translucency and subtle shadow.
   - One signal colour (`tint`) means "tap here" and is used for nothing else.
   - **The owner's notes win.** `docs/OWNER_DESIGN_NOTES.md` (measured from the owner's reference, lumalabs.ai since 10 December 2026, `docs/decisions/LOG.md` #89) overrides spec section 10 and this skill where they differ: black, white and greys with no accent hue; the one action of a screen is the inverse of the page (a black pill on white, a white pill on black); one family, Schibsted Grotesk from our own origin, headings at weight 500 set tight; breakpoints at 768 and 1024; media radius 24, cards 16, fields 12; bars 64 tall and solid, no blur; headings set from the left. Read it before any front-end work; where a step below names a value the notes changed (the signal colour, the font stack, radii, gutters, translucent bars, springs), the notes' value is the one to use.
2. **Tokens only.** Every colour, type size, space, radius, shadow and duration comes from `web/src/tokens.css` (values in `tokens.md`). No literal colour or pixel value anywhere else. Before the first screen ships, check the starting values against the current guidelines through Context7; Apple's documented values are for reference and can change.
3. **Type.** The system font stack, so Apple devices render San Francisco. Sizes in `rem` so text scales with the user's setting. A screen uses at most four text styles; skip middle sizes.
4. **Space and shape.** 8-point grid (4 for fine adjustment). Touch targets at least 44 by 44. Card radius 16 to 20, control radius 10 to 12 (fields, options, tracks); a button is a pill. Page gutters 16 on phone, 20 to 24 above.
5. **Materials.** Navigation and tab bars: translucent background, `backdrop-filter: blur(20px) saturate(180%)`, a hairline separator, and a solid fallback where the filter is not supported.
6. **Motion.** Springs through `motion`, 200 to 350 ms, interruptible. Confirm success with a brief pulse; morph between states instead of swapping; dim everything but the focus for sheets. Every animation has a purpose and a `prefers-reduced-motion` alternative.
7. **Icons.** `lucide-react`, 1.5 stroke, sized to the text style beside them.
8. **Build with the components** in `components.md`; add a new one only when none fits, and add it to the gallery.
9. **Phone first.** Build at 390 wide, then make it correct at 768, 1024 and 1440, in light and dark.
10. **All four states** for anything that loads data: loading (skeleton, not a spinner), empty (one action), error (what happened and what to do), success.

## What to avoid

Purple or multicolour gradients; glowing buttons; coloured stripes on cards; heavy drop shadows; more than one accent colour; centred walls of text; modal dialogs for routine choices; custom scrollbars; spinners where a skeleton or staged progress would do; any layout that only works at desktop width.

## Excuses, answered

| Excuse | Answer |
|---|---|
| "One hard-coded colour will not hurt." | It will not follow dark mode, and the token test fails. Add a token if one is really missing. |
| "A spinner is quicker to build." | The spec asks for skeletons and staged progress. The skeleton component exists. |
| "Dark mode can come later." | A screen is reviewed in light and dark, or it is not done. |
| "It looks fine on my desktop width." | It is built at 390 first. Most candidates are on a phone. |
| "A second accent colour makes this stand out." | One signal colour. Use weight, size or position. |

## Red flags

- A hex value, `rgb(` or a pixel size outside `web/src/tokens.css`.
- More than four text styles on one screen, or two primary buttons.
- A border doing the job whitespace should do.
- An animation with no reduced-motion branch.
- A tap target smaller than 44 by 44.
- A request to a third-party host for a font or an icon (the one font file is ours: `web/src/fonts/`).

## Verify

Definition of done for a screen (spec 10.5 and the notes' section 8): built at 390 wide first; correct at 768, 1024 and 1440; light and dark; all four states; keyboard and screen-reader complete; WCAG AA contrast; `axe` clean; within the performance budget of spec 7.9; `apple-design-reviewer` PASS with screenshots attached to the pull request.
