# UI checklist

Run this before merging any UI change. It applies birep's [LLM UI Smells](https://gist.github.com/birep/bb865b2799d3f86d55fde62d7911afbb) to this site, so read that first.

1. **Screenshot it.** `pnpm build && pnpm preview` in one terminal, then `pnpm shots` writes every page in light, dark and phone width to `shots/`. Look at each one.
2. **One primary thing per page, in the biggest card.** Play: the board you are building. Explore: the word pair and its results. Findings: the charts. Settings and help live in side cards (below the main card on a phone).
3. **A dedicated component for each interaction.** Words are letter tiles; modes and sizes are segmented controls; move rules and dictionary levels are choice cards with a worked example; feedback is a banner with an icon; progress toward the shortest ladder is a bar; numbers are stat tiles. If something reads as a paragraph of instructions, it should be a component instead.
4. **One surface level.** Group with cards that have a title, a body and an optional footer for actions. Nothing inside a card is boxed again, except selectable things (choice cards, tiles, inputs).
5. **Copy the player reads.** No stack, build or CLI details on the page; the footer links to the repository for those. No jargon in a primary control: say "Common words, used 1+ times per million words", not "Zipf ≥ 3". A tooltip must add information, never repeat its button.
6. **Motivated motion and state.** Animate only to report something: the entry row shakes when a word is rejected and the progress bar grows with each move. Chips only for state that changes (the puzzle's settings, claim results).
7. **Palette.** Neutral surfaces, one blue accent (the same blue as chart series 1), green only for success and red only for rejection, each with an icon. Chart colors come from the validated palette in `src/style.css`. No gradients, no emoji, and no monospace except in tables of numbers.
8. **Walk it.** With the preview running, `pnpm flow` plays a puzzle to the end on hints, undoes, gives up, and drives every explore control, failing on any console error.
