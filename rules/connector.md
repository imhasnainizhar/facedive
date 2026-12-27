Rev: 3 | Updated: 2026-12-27

# Connecting the Claude and ChatGPT apps

A person adds Facedive as a connector in their own Claude or ChatGPT app. That app can then read and plan their calendar. (U-02, U-05, U-26)

## Connecting
- BR-CON-01 A Pro or self-host person can connect Claude and ChatGPT through MCP and disconnect them at any time. On the platform this is `DEFERRED 2026-12-27` until plans exist.
- BH-CON-06 Settings > Connected apps shows the address to paste into the app and the steps, in plain words.
- BH-CON-07 The app sends the person to Facedive, where they sign in if needed and see which app asks, where its answer goes, and what it may do: read their tasks and events, add and change them, and ask to delete them. They press Allow or Cancel.
- BR-CON-08 Nothing is shared before the person presses Allow. No other site can press it for them.
- BH-CON-09 Settings lists every connected app with when it was connected and last used, and Disconnect beside it. Disconnecting works from the app's next request on.
- BR-CON-10 A connected app reaches only the tasks and events of the person who allowed it, and the runs they planned for their own app. The consent page says both. Any connected app may take such a run. `ASSUMED 2026-12-27`
- BR-CON-11 Any app that speaks the same standard may connect, not only Claude and ChatGPT. The person always sees the site the answer goes to, because an app's name is only what it calls itself. `ASSUMED 2026-12-27`
- BR-CON-12 A connection unused for 90 days ends by itself. Changing or resetting the password ends every connection. `ASSUMED 2026-12-27`

## What a connected app may do
- BR-CON-13 It follows the same limits as the agent: it adds, moves and edits without asking Facedive, every change can be undone for 30 days, and it can never delete. It can only ask, and the person decides inside Facedive. (U-14)
- BR-CON-14 Its changes follow the person's own rules, also the monthly limit on new tasks, and events from Google Calendar cannot be changed.
- BR-CON-15 A request the app sends twice by accident never adds the same task or event twice within ten minutes. `ASSUMED 2026-12-27`
- BH-CON-16 Changes by connected apps are listed in Facedive under Connected apps, with the app's name and Undo, newest first. Waiting delete questions come first, and the sidebar shows how many are waiting.
- BR-CON-17 At most 120 requests a minute for one connection. `ASSUMED 2026-12-27`

## Schedules and work in the person's own app
- BR-RUN-08 A schedule a person made inside the Claude or ChatGPT app appears on the calendar only when that app reports it through the connector. It is labelled as reported, and we never claim the list is complete. (U-28)
- BR-CON-18 A person can plan a run "in my own app". It waits at its time until the app asks what is due. The app then does it on the person's own plan and sends the result back. (U-30, U-31)
- BR-CON-19 Such a run is given out once. If no app has asked for it two hours after its time, it is shown as failed: no app picked it up. (Two, because an app's own repeating task may look only once an hour.) If the app took it and sent nothing back within an hour, it is shown as handed over, not as done. `ASSUMED 2026-12-27`
- BR-CON-21 A result that comes later than that hour is still kept, and the run then shows as done. Only the connection that took the work can send its result. `ASSUMED 2026-12-27`
- BR-CON-24 Disconnecting an app that is still working on such a run says so first. The run is then shown as handed over at once, and says that no result will come. Run again is offered. `ASSUMED 2026-12-27`
- BR-CON-22 Stopping such a run ends it in Facedive. Facedive says that it cannot stop the app itself. `ASSUMED 2026-12-27`
- BR-CON-23 An app reports its whole list of schedules each time, at most 50, and the new list replaces its old one. Disconnecting the app removes them. `ASSUMED 2026-12-27`
- BH-CON-20 Settings explains how to set up the repeating task in the app that asks what is due, with the words to paste.

## Other connections, later
- BR-CON-02 Google Calendar sync goes both ways.
- BR-CON-03 Facedive can add tasks from Slack and send the plan there.
- BR-CON-04 A person can attach Google Drive files they pick. Facedive sees only those files, never the whole Drive. (U-27) `ASSUMED 2026-12-26`
- BR-CON-05 Facedive is offered in the connector lists of the Claude and ChatGPT apps, once each has approved it. (U-26)
