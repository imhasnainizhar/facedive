Rev: 3 | Updated: 2026-12-27

# Slack, Google Calendar and Google Drive

In self-host they appear once whoever runs the copy has entered its Slack or Google app. On the platform they are part of Pro. (U-02, U-14, U-26, U-27)

## All three
- BR-EXT-01 A person connects and disconnects each by themselves in Settings > Connections. One never brings in another.
- BR-EXT-02 Access that Slack or Google gives us is kept like an AI key: never shown, unreadable from a copy of the database alone, never in logs. Disconnecting gives it back to Slack or Google and removes it here.
- BR-EXT-03 When access stops working, Facedive says so in Settings with one button to connect again. It never fails in silence.

## Google Calendar
- BR-CON-02 Google Calendar sync goes both ways.
- BR-GOO-01 Facedive follows the person's main Google calendar, from 30 days back to a year ahead. Other calendars are `DEFERRED 2026-12-27`.
- BR-GOO-02 An event made in Facedive appears in Google Calendar, and changes and deletions follow. Events that were there before connecting are copied only from today on. `ASSUMED 2026-12-27`
- BR-GOO-03 An event from Google appears in Facedive marked as such, all-day ones too. Events the person declined are not shown. `ASSUMED 2026-12-27`
- BR-GOO-04 A person can change or delete a Google event in Facedive when it is their own and does not repeat. Others are changed in Google, with a link. The agent and connected apps never change a Google event (BR-AGT-07). `ASSUMED 2026-12-27`
- BR-GOO-05 Tasks are not copied to Google. `ASSUMED 2026-12-27`
- BR-GOO-06 When the same event was changed on both sides, Google's version stays and the person is told. `ASSUMED 2026-12-27`
- BR-GOO-07 One event never becomes two, however often a change is sent or read.
- BR-GOO-08 Facedive never invites or writes to anyone: other guests get no message from a change made here, and an event with guests is changed in Google. `ASSUMED 2026-12-27`
- NF-GOO-09 A change arrives on the other side within a minute while the person has Facedive open, and within 15 minutes otherwise. `ASSUMED 2026-12-27`
- BR-GOO-10 Disconnecting removes Google's events from Facedive. Events that Facedive put into Google stay there. `ASSUMED 2026-12-27`

## Slack
- BR-CON-03 Facedive can add tasks from Slack and send the plan there.
- BR-SLK-01 `/facedive buy milk tomorrow 15:00` adds a task. Only today, tomorrow, a weekday, and a time at the end are understood, in either order ("at 3pm tomorrow" too); the rest is the title. Short day names, "at" before a time, and 3pm or 3:30pm are understood too. A weekday that is today means a week later. A time alone means today, or tomorrow when it has passed. The answer says the day and time it chose, and is seen only by that person. `ASSUMED 2026-12-27`
- BR-SLK-02 "Add to Facedive" on a message makes a task from its first line, with a link back to the message. Nothing else of the message is kept. `ASSUMED 2026-12-27`
- BR-SLK-03 A person can have their plan for the day sent to them alone at a time they choose. It is off until they switch it on. A plan more than an hour late is not sent. One whose arrival is unknown is not sent again. An empty day says nothing is planned. `ASSUMED 2026-12-27`
- BR-SLK-04 A Slack person belongs to at most one Facedive account, and Slack never reaches another person's tasks. Someone not connected reads how to connect.
- BR-SLK-05 Facedive reads no channels and no messages except the one a person points at, and posts nowhere else.
- BR-SLK-06 A command Slack sends twice never makes two tasks.

## Google Drive
- BR-CON-04 A person can attach Google Drive files they pick. Facedive sees only those files, never the whole Drive. (U-27) `ASSUMED 2026-12-26`
- BR-DRV-01 Files are attached to tasks, at most 10 for each. Only the name, the kind and the link are kept; the content stays in Drive. `ASSUMED 2026-12-27`
- BR-DRV-02 A link opens the file in Drive with the person's own rights. The agent sees the names, not the content. `ASSUMED 2026-12-27`
