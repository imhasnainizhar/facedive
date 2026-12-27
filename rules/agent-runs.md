Rev: 5 | Updated: 2026-12-27

# Agent runs on the calendar

A run is a piece of work a person hands to an outside agent, at a time on their calendar. The chat beside the calendar is a separate area: ai-agent.md. (U-28, U-31)

## Planning
- BR-RUN-01 A person can put an agent run on the calendar: a title, what to do, which agent does it, a start time, and whether it repeats.
- BR-RUN-09 A title has 1 to 200 characters and the instructions 1 to 10,000, after surrounding spaces are removed. `ASSUMED 2026-12-26`
- BR-RUN-10 A run repeats never, every day, every weekday (Monday to Friday) or every week on the same day. `ASSUMED 2026-12-26`
- BR-RUN-11 A run's time follows the person's clock, as a task's does. When clocks change, a run set in the skipped hour starts at the first minute after it, and a run set in the repeated hour starts once, the first time. When a person changes time zone and a coming run's new time has already passed, that one run keeps its old moment. `ASSUMED 2026-12-27`
- BR-RUN-12 A new start time must be in the future. A person can also press Run now. For a run that does not repeat, that starts the planned run itself, so it does not run again at its time. `ASSUMED 2026-12-27`
- BR-RUN-13 A person can change a planned run. For a repeating run the change holds for every run that has not started; past runs keep what they were.
- BR-RUN-05 A person can cancel a planned run and stop a running one. For a repeating run they can cancel one day or all coming ones.
- BR-RUN-14 Saving the same run twice by accident, such as a double click, never plans two.

## Starting
- BR-RUN-02 The run starts by itself at its time, with nobody signed in. A run that could not start is shown as failed with the reason, never silently skipped.
- NF-RUN-15 A run starts within 30 seconds of its time while the server is working. `ASSUMED 2026-12-26`
- BR-RUN-03 One slot starts one run. A retry never starts a second. When nobody can tell whether a run started, it is not started again; it is shown as failed and says so.
- BR-RUN-31 A run that has started is followed until its end is known. Trouble in asking, such as a refused key, never ends it early; when its end can no longer be found out, it says that it may still be working and costing money. `ASSUMED 2026-12-27`
- BR-RUN-32 A key or routine that a working run is using cannot be removed until that run has ended or been stopped; Facedive says which run it is. `ASSUMED 2026-12-27`
- BR-RUN-16 If the server was off at the start time, the run still starts when it is back within one hour. After that it is shown as failed: "Facedive was not running at this time". `ASSUMED 2026-12-26`
- BR-RUN-17 If the earlier run of a repeating run is still going, the next one does not start and says why. `ASSUMED 2026-12-26`
- BR-RUN-18 A run that takes longer than one hour is stopped and says so. `ASSUMED 2026-12-26`

## Seeing it
- BH-RUN-04 The calendar shows each run as planned, running, done, failed, stopped or waiting for the person, and opens its result. The state is never told by colour alone.
- BH-RUN-19 A running run changes on the calendar by itself, without a reload, within 10 seconds.
- BH-RUN-20 The result is the agent's final answer, kept with the run. Where the provider has a page for the run, the person can open it there.
- BH-RUN-21 A failed run can be started again with one press. That is a new run, and the failed one stays visible.
- BH-RUN-22 Runs look different from tasks and events, and coming runs of a repeating run are shown on every day of the weeks ahead.

## What powers a run
- BR-RUN-07 A person chooses what powers a run: an API key (the platform's, paid from allowance and credits, or their own in self-host), their ChatGPT plan, or a runner they set up once in their own Claude or ChatGPT app. Each choice is offered only where its provider allows it. (U-30, U-31) The ChatGPT plan is `DEFERRED 2026-12-27` until the code is public and OpenAI's terms allow it; the person's own ChatGPT or Claude app can do runs through the connector (connector.md, BR-CON-18).
- BR-RUN-23 Facedive never uses a person's Claude plan by itself. A Claude plan is used only by a routine the person made in their own Claude app.
- BR-RUN-24 A routine's token is kept like an AI key: never shown again in full, unreadable from a copy of the database alone, never in logs, removable at any time, except as in BR-RUN-32.
- BH-RUN-25 Work started in the person's own app shows as handed over, with a link. Facedive does not claim that it finished, because it cannot see that.
- BH-RUN-26 A choice that needs something first, such as a key, says so and leads to where it is set.
- BR-RUN-27 Before the first run is planned, the person is told that runs work on their own, use their provider account and can cost money.

## Limits
- BR-RUN-30 A run through an API key has a spending limit, 2 US dollars unless the person sets another between 10 cents and 50 dollars. At the limit it stops and says so. The provider may pass it slightly. `ASSUMED 2026-12-27`
- BR-RUN-06 A run follows the agent's limits: it asks before deleting, inviting or posting to Slack.
- BR-RUN-28 A run through an API key or a routine cannot see or change the person's tasks and events. It knows only its own instructions, the date and the time zone. `ASSUMED 2026-12-26`
- BR-RUN-29 On the platform, runs are not shown until plans and the monthly AI allowance exist. `DEFERRED 2026-12-26` to the billing milestone, as BR-AGT-34.
- BR-RUN-08 Schedules reported by the person's own app: see connector.md.
