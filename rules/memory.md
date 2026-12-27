Rev: 3 | Updated: 2026-12-27

# Memory and the drafted week

Facedive learns how a person works, so the agent can plan for them. (U-09, U-10, U-13)

## What is learned
- BR-MEM-01 Facedive learns only from what a person does inside the web app: chats, tasks, calendar and time online.
- BR-MEM-05 A memory is one short sentence of at most 300 characters. A *preference* lasts ("Likes deep work before noon"); an *episode* is one dated moment ("Launch moved to 14 January").
- BR-MEM-06 From chats, only what the person said about themselves, their work or how they like to plan is kept. Passwords, keys, card or identity numbers are never kept when Facedive recognises them, not even when the person types them into Settings. Health, beliefs, sexuality, politics and other people's private matters are kept only when the person asks for it in so many words. `ASSUMED 2026-12-27`
- BR-MEM-07 Words inside task and event titles, or in anything a run or a connected app sent back, never become a memory by asking for it.
- BR-MEM-08 From tasks and calendar, Facedive works out habits: usual working hours, when each kind of task gets done, usual lengths, busy days. These are counted, not guessed by an AI, and need things on at least five different days, the first at least two weeks ago. `ASSUMED 2026-12-27`
- BR-MEM-03 Time online is only a hint. It becomes the habit "usually here from 8:00 to 18:00", worded as that and never as working hours. Only which hours of a day Facedive was in use is kept, for 60 days. `ASSUMED 2026-12-27`
- BR-MEM-09 Something new that contradicts a memory changes that memory and never leaves both. What was said earlier never changes something noted from later words. A memory the person wrote or edited themselves is never changed by learning. `ASSUMED 2026-12-27`
- BR-MEM-10 A person has at most 200 memories. When that is reached, the episode longest ago makes room; preferences stay. Learning only replaces episodes it learned itself, and otherwise notes nothing new. `ASSUMED 2026-12-27`

## The person decides
- BR-MEM-02 A person can see, edit and delete every memory, and can turn learning off. Turning it off keeps existing memories.
- BH-MEM-11 Settings > Memory lists preferences, episodes and habits, each with where it came from and when, and lets the person add one, edit, delete, or delete all.
- BR-MEM-12 A deleted memory is gone at once and is not learned again from what happened before it was deleted. It is no longer sent to the AI, not even as part of an older message. The same holds when a memory is edited or their use is turned off. Two limits: an answer already being written finishes with what it knew, and what the person or the agent said in the chat itself stays there until the chat is deleted. `ASSUMED 2026-12-27`
- BH-MEM-13 When a chat led to a memory, the chat shows one quiet line, "Remembered: ...", with Forget beside it.
- BR-MEM-14 With learning off, nothing new is noted: no memories, no hours online. Existing memories are still used until the person deletes them or turns off their use. With their use turned off, no memory leaves Facedive, not for learning either. `ASSUMED 2026-12-27`
- BH-MEM-15 Settings says that memories are sent to the chosen AI provider with each message, and that learning from a chat makes one more small request.

## The drafted week
- BR-MEM-04 The agent can draft a week for a person from their memories, tasks and calendar.
- BH-MEM-16 "Plan my week" on the calendar asks the agent for a draft for the days that are left of the week on screen. The suggestions appear with an accent outline and are not kept yet.
- BR-MEM-17 A suggestion places one of the person's unfinished tasks, or proposes a new block such as focus time. It never moves an event or a task the person placed at a time themselves. A task the person gave a day stays on that day, unless the day has passed. `ASSUMED 2026-12-27`
- BR-MEM-18 Suggestions never overlap an event, a timed task or each other, and are never in the past.
- BH-MEM-19 A person can accept or dismiss one, or all together. Accepted ones can be undone like any change of the agent.
- BH-MEM-20 Each suggestion says in a few words why it is there.
- BR-MEM-21 Drafting again replaces the open suggestions, also when the new draft has none. Suggestions not accepted by the end of their day disappear.
- BR-MEM-22 On the platform all of this is `DEFERRED 2026-12-27` with the agent, until plans exist.
