# Handoff (2026-12-29)

## Where things stand
The redesign is built, tested and pushed as eight stacked pull requests, #77 to #84.
Nothing is merged. Merging is the owner's call.

- Merge #77 to #84 in order with squash, all in one sitting. After #78 alone, some old
  screens show white text on the white accent until #80, #81 and #84 are in.
- When a lower one is squash merged, the next branch may show the same changes again or
  conflict. Retarget it to main and run `git rebase --onto origin/main <old base branch> <branch>`,
  then push with `--force-with-lease`.
- Full suite passed on the combined code: `scripts/check.sh` (409 Rust, 214 frontend tests).
  Each branch alone passed types, lint, frontend tests and build, not the Rust tests.
- Not tested: Safari, Firefox, a real phone or trackpad, the hosted paid mode, agent chat
  with a real model. One short hitch when the landing feature cards appear. With the agent
  docked on a tablet, the week scrolls sideways.

## Run it
`scripts/dev.sh` and `scripts/check.sh`. On the original machine prefix both with
`env -u DATABASE_URL PG_BIN=/usr/bin FACEDIVE_PG_PORT=5442` (port 5432 belongs to another database).

## Not decided yet (ask the owner)
1. When to build real scheduling of agent runs from the agent chat. The landing page says
   "Coming soon" until then. Suggested: a confirm step showing agent, time and spending limit.
2. Order of the agentic features (`docs/ledger.md` U-67), and whether an assigned agent may
   change the calendar or only read and post (suggested: read and post).

## Next milestone
Several calendars, invites and assignees: `rules/sharing.md`. Settle its Open line first.

## How the owner likes to work
Read `docs/ledger.md`. Small pull requests, about 100 commits on main.
