# UI spec workflow

This folder holds the UI specification and its tools. It is written to be platform-neutral: Part A of the spec
(platform inputs, tokens, formulas) can serve any app or surface; Part B is one app's surface (Bale's TV pages).

## Files

- `ui-spec.md`: the source of truth for layout and look. It is the index (how to change the UI, principles, status,
  migration) and names the part that holds each section: `ui-tokens.md` (§2), `ui-pages.md` (B.1, B.2),
  `ui-components.md` (B.3, B.4), `ui-architecture.md` (B.5, B.7). Section IDs are stable across files. Read the
  index, then only the part your task needs.
- `ui-layout-gen.py`, `ui-layout-pages.py`, `ui-layout-overlays.py` (also `-accent`, `-loading` sheets): render the pages from the spec's tokens and
  formulas (`uv run python -I docs/ui/ui-layout-gen.py xbox|tvos|roku [peek]`). Sample content comes from a private
  JSON file named by `BALE_MOCK_DATA`; without it they draw neutral placeholders. Never commit that file or renders
  made from it.
- `behavior-spec.md`: what happens on input (focus, Back, returns, timing). Approved 12-03; replaces ui-spec §6/§7. Same workflow and ownership as `ui-spec.md`.
- `decisions.md`: why the rules are what they are (owner decisions with dates, renders compared, rejected options,
  the owner's concern list). Record each new decision here; the rule itself goes only in the spec.
- `archive/ui-spec-v1.md`: the v1 rules that pages not yet on layout v2 still follow (`ui-spec.md` §B.6), and the
  old section numbers. **Never take rules, numbers or decisions from the archive**; when a page moves to v2, its
  v1 material there is history only. The full pre-cleanup spec is the Git tag `ui-spec-v1-final`.
- `focus-building-blocks.md`: the shared focus building blocks pages must use.

## Workflow

1. **Spec first.** Every layout or look change starts in the spec (`ui-spec.md` and its parts): a token, a formula or a rule. Never tune a
   number directly in code.
2. **Render.** Re-render the affected pages with the generators and compare. Render every state the change can
   show, not only the page at rest: loading, scrolled to the middle and to the end, empty, long and short text, and
   the state after a value changes (owner 12-08: three console bugs showed only in states no render had drawn).
   Check that the rule text and the render say the same thing before asking for approval.
3. **Approve.** The owner approves the render.
4. **Build.** Code reads every size from the token module (Bale: `LayoutTokens` in Bale.Core), computed from the
   platform inputs with the same formulas; tests compare it with the generators' numbers.

## Who writes what

- **The spec is written by the main thread with the owner**, who has the full picture of how it should look.
  Delegated agents and subagents don't edit `ui-spec.md` or its parts unless their brief gives the exact wording; they report
  proposed spec changes instead.
- **Ask before deviating.** If anything seems to require deviating from the spec or from your brief, stop and ask
  the parent first. Never decide it alone.
- When a delegated agent finishes, the parent reviews its diff against the spec and asks the agent the reason for
  any deviation before accepting or reverting it.
