# Component recipes

The first components of spec 10.3. Each is built once in `web/src/components/`, shown in the component gallery in every state, and used everywhere. Every recipe: tokens only, 44 by 44 targets, visible focus ring in `tint`, works by keyboard, has an accessible name, light and dark.

| Component | Recipe |
|---|---|
| Large-title navigation bar | Large title (34/41) in the content, collapsing on scroll into a headline (17/22 semibold) centred in a translucent bar with a hairline separator. One trailing action at most. Reduced motion: switch without animating |
| Tab bar and sidebar | Below 834 wide: a translucent tab bar fixed to the bottom, 3 to 5 items, icon over caption, the current item in `tint`, safe-area padding. At 834 and above: a sidebar with the same items as a list. Same routes, same order. `aria-current="page"` on the current item |
| Grouped inset list | Rows on `secondary-grouped-background` inside a card (radius 16 to 20) on `grouped-background`; hairline separators inset to the text; a chevron on rows that navigate; the whole row is the target. Section header in footnote, `secondary-label` |
| Sheet and full-screen cover | Sheet slides up over a dimmed page, radius on the top corners, a grabber, closes on Escape, on the close button and on the dimmed area; focus is trapped inside and returns to the opener. Full-screen cover for a flow with its own steps. Built on Radix Dialog. Not for routine choices |
| Segmented control | 2 to 4 options of equal width in a control-radius track; the selected thumb morphs between positions with a spring. A radio group to assistive technology; arrow keys move the selection. Used for weekly or monthly and candidate or employer |
| Buttons | Primary: filled `tint`, one per screen. Secondary: tinted background, `tint` text. Plain: `tint` text only. Destructive actions use `destructive` and are never the primary. Fixed roles: do not restyle one into another. Disabled lowers contrast and sets `disabled`. A brief pulse on success |
| Text field | Label above (never placeholder-only), body text, control radius, validation inline under the field on blur and on submit, the message tied with `aria-describedby`, errors in `destructive` with an icon and words. Correct `type`, `inputmode` and `autocomplete` |
| Searchable picker | A text field that filters a list as you type; results in a grouped list; arrow keys and Enter choose; a clear "no match" row with one action. Follows the combobox pattern for assistive technology. Used for roles and cities |
| Question card | One question per card: "Step N of 10" in the heading and the page title, the thin progress bar fixed to the top of the card, three options as large rows, one primary action. The bar starts at 15%, is never empty, and reaches 100% only at completion |
| Progress ring | A ring that fills clockwise from the top in `tint`, with the value as text in the middle and as `aria-valuenow` on a `progressbar`. Animates to its value with a spring; reduced motion shows the value at once |
| Toast | A short message at the top on phone, bottom corner above 834; leaves on its own after about 4 seconds, stays while hovered or focused; announced through a polite live region; at most one action |
| Skeleton | Grey blocks in the shape of the content that is loading, with a slow shimmer; reduced motion: no shimmer. `aria-busy` on the region. Never a spinner where the shape of the content is known |
| Empty state | An icon, one line saying what will appear here, one line of help, and exactly one action |
