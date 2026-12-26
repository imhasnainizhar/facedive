Rev: 3 | Updated: 2026-12-26

# Agent runs: what the providers allow

Checked 2026-12-26. Claude pages were read in full. OpenAI pages could not be opened from here, so those rows come from search summaries of its official docs and must be proven by a prototype before anything is promised.

| Need | Claude | OpenAI |
|---|---|---|
| Start a session from our server | Yes: Managed Agents, API key, beta | Yes: Agents API, API key, public beta |
| Follow it and get the result | Yes: stream, poll, webhooks | Poll invocations; webhooks not confirmed for this API |
| Create, pause and list schedules by API | Yes: scheduled deployments, cron only, may start late by up to 15% of the interval | Yes: automations, cron or one time |
| Start something in the person's own app account | Only a routine they made by hand, with its own token; research preview; 30 starts an hour each | Workspace agents only, token made by an admin; consumer scheduled tasks have no API |
| List schedules made inside the app | No API | No API |
| Our connector used during their scheduled runs | Yes, including writes, though some actions are blocked or ask | Reads yes; writes may wait for approval |

## Decisions
- **Our own scheduler starts every run at its time**, through the providers' APIs. Rejected: the providers' built-in schedules. Claude's can start late and has no documented one-time run, and two sources of truth would drift.
- **A person chooses what powers a run** (U-30, U-31). The calendar is the same for all three:
  1. **API key**: Managed Agents or the Agents API. Exact start, full status and result. The platform's own key, or the person's in self-host.
  2. **Their ChatGPT plan**: Sign in with ChatGPT with plan usage. OpenAI offers it to all open-source apps, and to selected commercial partners in a limited trial, by interest form. It covers Responses API requests only (`store: false`, `stream: true`), so our own agent loop does the work. Facedive is open source (U-32), so the open-source route applies to a copy people run themselves once the repository is public; whether it also covers our hosted, paid platform is not confirmed. Not confirmed either: that the terms allow unattended runs, and where a hosted app may keep the token (one secondary source says only on the person's side).
  3. **A runner in their own Claude or ChatGPT app**: set up once by the person, then steered from our calendar. Claude: a routine with an API trigger, which we call with the slot's instructions. Or, for either app and with no token to store: a repeating scheduled task that asks our connector "what is due now" and does it. Work shows in their own app and uses their own plan.
- **Runner limits.** Claude routine: 30 starts an hour, a repeated call starts a second session, the saved prompt must say to follow the text we send. Its docs name internal tools as callers and do not say whether a hosted product may keep other people's routine tokens, so self-host first. The "what is due" form starts only as often as the repeating task runs, and ChatGPT may hold writes for approval. This form is our own design and is unproven.
- **Never route requests through a Claude plan ourselves.** Anthropic does not allow it.
- **Schedules made in the apps arrive only through our connector**, by the app calling a "report a schedule" tool.

## Prove first, with real keys
0. The runner, both forms, in a real Claude and a real ChatGPT account.
1. Start one session on each provider from a due slot, follow it to the end, and read the result.
2. Kill our server mid-run and restart it: no second session, and the result still arrives.
3. A call that times out after the provider accepted it: how do we find that session again?
4. What one ordinary run costs on each.

Sources: https://platform.claude.com/docs/en/managed-agents/scheduled-deployments , https://platform.claude.com/docs/en/api/claude-code/routines-fire , https://code.claude.com/docs/en/legal-and-compliance , https://developers.openai.com/api/docs/guides/agents-api/sessions/automations , https://help.openai.com/en/articles/10291617-scheduled-tasks-in-chatgpt , https://help.openai.com/en/articles/20001542-using-your-chatgpt-plan-in-other-apps-and-sites , https://developers.openai.com/siwc/token-sharing-open-source
