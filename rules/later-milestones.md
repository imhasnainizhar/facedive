Rev: 3 | Updated: 2026-12-26

# Agreed for later milestones

Each becomes its own area file, in full, when its milestone starts.

## Agent
- BR-AGT-01 The agent may add, move and edit tasks and events without asking. Every such change can be undone.
- BR-AGT-02 The agent must ask before it deletes anything, invites anyone or posts to Slack.
- BR-AGT-03 A person can choose which model the agent uses.
- BR-AGT-04 In self-host the agent uses the person's own AI keys. Once saved, a key is never shown again in full.

## Agent runs on the calendar (core milestone, U-28)
- BR-RUN-01 A person can put an agent run on the calendar: what to do, Claude or ChatGPT's maker as provider, a start time, and whether it repeats.
- BR-RUN-02 The run starts by itself at its time, with nobody signed in. A run that could not start is shown as failed with the reason, never silently skipped.
- BR-RUN-03 One slot starts one run. A retry never starts a second.
- BH-RUN-04 The calendar shows each run as planned, running, done, failed or waiting for the person, and opens its result.
- BR-RUN-05 A person can cancel a planned run and stop a running one.
- BR-RUN-06 A run follows the agent's limits: it asks before deleting, inviting or posting to Slack.
- BR-RUN-07 A person chooses what powers a run: an API key (the platform's, paid from allowance and credits, or their own in self-host), their ChatGPT plan, or a runner they set up once in their own Claude or ChatGPT app. Each choice is offered only where its provider allows it. (U-30, U-31)
- BR-RUN-08 A schedule a person made inside the Claude or ChatGPT app appears here only when that app reports it through our connector. It is labelled as reported, and we never claim the list is complete.

## Memory
- BR-MEM-01 Facedive learns only from what a person does inside the web app: chats, tasks, calendar and time online.
- BR-MEM-02 A person can see, edit and delete every memory, and can turn learning off. Turning it off keeps existing memories.
- BR-MEM-03 Time online is only a hint. It is never shown as proof of working hours.
- BR-MEM-04 The agent can draft a week for a person from their memories, tasks and calendar.

## Plans (platform only)
- BR-PLN-01 Basic is free: calendar and 50 new tasks a month, with no AI and no MCP.
- BR-PLN-02 Pro is 30 US dollars a month: calendar, unlimited tasks, AI, MCP, Slack and Google Calendar.
- BR-PLN-03 Pro includes 15 US dollars of AI usage a month, counted at cost. At 15 dollars the AI pauses until the person buys credits.
- BR-PLN-04 A person is never charged automatically for extra usage.

## Connections
- BR-CON-01 A Pro or self-host person can connect Claude and ChatGPT through MCP and disconnect them at any time.
- BR-CON-02 Google Calendar sync goes both ways.
- BR-CON-04 A person can attach Google Drive files they pick. Facedive sees only those files, never the whole Drive. (U-27) `ASSUMED 2026-12-26`
- BR-CON-05 Facedive is offered in the connector lists of the Claude and ChatGPT apps, once each has approved it. (U-26)
- BR-CON-03 Facedive can add tasks from Slack and send the plan there.
