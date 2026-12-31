Rev: 7 | Updated: 2026-12-28

# Tasks and calendar

## Tasks
- BR-TSK-01 A task has a title of 1 to 200 characters after surrounding spaces are removed.
- BR-TSK-02 A task is either to do or done. Both moves are allowed, any number of times.
- BR-TSK-03 A task may have a date. It may have a start time only if it has a date.
- BR-TSK-04 A task with a start time has a length from 5 minutes to 24 hours, both included. The length is 60 minutes unless changed.
- BR-TSK-05 A task must end by midnight at the end of its own day. `ASSUMED 2026-12-26`
- BR-TSK-06 A task keeps its clock time when the person's time zone changes: 09:00 stays 09:00. `ASSUMED 2026-12-26`
- BR-TSK-07 A task may have one tag: Work, Personal, Admin or Health. `ASSUMED 2026-12-26`
- BR-TSK-08 On Basic, a person can create 50 new tasks in a calendar month, counted in their own time zone. The 51st is refused.
- BR-TSK-09 Deleting a task does not give its place in the monthly count back. Undoing a delete does not use another.
- BH-TSK-10 At the limit the person reads "You have used your 50 new tasks for this month" and what they typed is not lost.
- BH-TSK-11 Deleting a task shows a message with Undo for 10 seconds. Undo brings it back exactly as it was. `ASSUMED 2026-12-26`
- BR-TSK-12 A deleted task is gone for good after 30 days. `ASSUMED 2026-12-26`
- BH-TSK-13 A task with a start time appears on the calendar on its day, starting at its time and as tall as its length, as soon as it is saved.
- BH-TSK-14 A task with a date and no start time appears in the all-day row of its day.
- BH-TSK-15 The list groups unfinished tasks as Overdue, Today, This week, Later and No date. Empty groups are hidden, except Today. `ASSUMED 2026-12-26`
- BH-TSK-16 Done tasks stay on the calendar, greyed and struck through, and sit under Done in the list. `ASSUMED 2026-12-26`
- BH-TSK-17 Making the same change twice, such as a double click on Add, never makes two tasks.
- BH-TSK-18 Done holds every finished task, latest first, 50 at a time with Show more. `ASSUMED 2026-12-26`
- Repeating tasks. `DEFERRED 2026-12-26`

## Events
- BR-EVT-01 A person can create, change and delete their own events. An event has a title, a start and an end after the start. `ASSUMED 2026-12-26`
- BR-EVT-02 An event keeps its real moment when the person's time zone changes, so it is shown at a different clock time. `ASSUMED 2026-12-26`
- BR-EVT-03 Events do not count towards the monthly task limit. `ASSUMED 2026-12-26`
- BH-EVT-04 Tasks, events, Google Calendar events and suggestions can be told apart without relying on colour.

## Calendar
- BH-CAL-01 The calendar shows one week, Monday to Sunday, with today marked and a line at the current time. `ASSUMED 2026-12-26`
- BH-CAL-02 Previous, next and Today move between weeks.
- BH-CAL-03 Clicking an empty slot starts a new task at that day and quarter hour.
- BH-CAL-04 Two items at the same time are both readable and clickable; neither hides the other.
- BH-CAL-05 Calendar and List show the same tasks. A change in one is there in the other at once.
- NF-CAL-06 With 200 items in a week, the week is ready to use within 1 second on a mid-range laptop. `ASSUMED 2026-12-26`
- NF-CAL-07 Everything can be done with a keyboard alone, and meets WCAG 2.2 AA contrast.
- BH-CAL-08 At 390 pixels wide nothing is cut off, and the page does not scroll sideways except inside the week grid.
- BH-CAL-09 On a phone the calendar shows one day at a time, with the seven days of the week above it to tap and the dates of the week on one line, such as "28 Dec – 3 Jan" (read out in full by screen readers). Previous, next and Today still work. `ASSUMED 2026-12-28`
- BH-CAL-10 On a phone the list still shows a task's time, length and tag. `ASSUMED 2026-12-26`
- BH-CAL-11 With a mouse or pen, a person can drag a task or an event of their own to another time or day of the shown week. It moves in steps of a quarter hour, keeps its length, and shows the new time while it moves. (U-46)
- BH-CAL-12 Dragging the lower edge changes the length in steps of a quarter hour, down to 15 minutes. A task stops at midnight (BR-TSK-05). (U-46)
- BH-CAL-13 A task without a time can be dragged from its day's row to a time, and is then 60 minutes long unless it had a length. A task or event with a time that is dropped on the all-day row keeps its time; only its day changes. (U-46) `ASSUMED 2026-12-27`
- BH-CAL-14 After a drop a message offers Undo for 10 seconds, while the person stays on the calendar and has not changed the same thing again. Escape while dragging puts the item back. A change that is refused puts it back too and says why; for an event changed in Google meanwhile, the newer version is shown. If the item's time changes elsewhere while it is being dragged, the newer version stays and a message says so. A press without moving still opens the item. (U-46) `ASSUMED 2026-12-27`
- BH-CAL-15 Done tasks, agent runs, suggestions and Google events that can't be edited here don't move. On a touch screen a finger scrolls; times are changed in the item's panel, which also serves the keyboard. (U-46) `ASSUMED 2026-12-27`
- BH-CAL-16 With a mouse or pen, a person can press on empty time in the week and drag to select a range within that day, in quarter hours and at least 15 minutes, up or down. The range and its times show while dragging. Letting go opens the new-item panel with that day, start and length, as a task or an event. Nothing is saved until they add it. (U-52)
- BH-CAL-17 Escape while selecting cancels. A press without dragging still opens a new 60-minute item, and on a touch screen a finger scrolls. While the panel is open the range stays visible, not hidden behind the panel, and follows the day, time and length set there. (U-52) `ASSUMED 2026-12-28`
