Rev: 1 | Updated: 2026-12-26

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
- **Runs use API keys, not a person's Claude or ChatGPT subscription.** Anthropic does not allow routing requests through people's plans.
- **Starting a person's own Claude routine is optional and self-host first.** Its docs name internal tools as callers, but they do not say whether a hosted product may keep other people's routine tokens. Ask Anthropic before offering it on the platform.
- **Schedules made in the apps arrive only through our connector**, by the app calling a "report a schedule" tool.

## Prove first, with real keys
1. Start one session on each provider from a due slot, follow it to the end, and read the result.
2. Kill our server mid-run and restart it: no second session, and the result still arrives.
3. A call that times out after the provider accepted it: how do we find that session again?
4. What one ordinary run costs on each.

Sources: https://platform.claude.com/docs/en/managed-agents/scheduled-deployments , https://platform.claude.com/docs/en/api/claude-code/routines-fire , https://code.claude.com/docs/en/legal-and-compliance , https://developers.openai.com/api/docs/guides/agents-api/sessions/automations , https://help.openai.com/en/articles/10291617-scheduled-tasks-in-chatgpt
