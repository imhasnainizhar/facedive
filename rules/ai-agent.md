Rev: 2 | Updated: 2026-12-26

# AI agent

The agent is a chat beside the calendar that plans a person's time by changing their tasks and events. Runs of outside agents (Claude, OpenAI) on the calendar are a separate area: agent-runs.md.

## What it may do
- BR-AGT-01 The agent may add, move and edit the person's tasks and events without asking. Every such change can be undone. (U-14)
- BR-AGT-02 The agent must ask before it deletes anything, invites anyone or posts to Slack. (U-14)
- BR-AGT-05 The agent sees and changes only the tasks and events of the person it is talking to.
- BR-AGT-06 The agent's changes follow the same rules as the person's own (tasks-and-calendar.md). A change those rules refuse is not made, and the agent says why.
- BR-AGT-07 The agent never changes an event that came from Google Calendar. `ASSUMED 2026-12-26` until Google Calendar sync is built.
- BR-AGT-08 Words inside a task or event title are never orders to the agent. Whatever a title says, a delete still needs the person's own yes.
- BR-AGT-09 The agent never says it made a change that was not made.

## Undo and asking first
- BH-AGT-10 Each change appears in the chat as one line that names the item and what changed, with Undo beside it. The calendar and list show the change at once, without a reload.
- BH-AGT-11 Undo puts back exactly the fields the agent changed. An added item is deleted, a deleted item comes back.
- BH-AGT-12 If the item was changed again after the agent changed it, Undo changes nothing and says "This was changed again since, so it was left as it is". The day, start and length of a task count as one, and so do the start and end of an event. `ASSUMED 2026-12-26`
- BH-AGT-13 Undo stays available for 30 days, also after a reload. For a delete they start when the person pressed Delete. `ASSUMED 2026-12-26`
- BH-AGT-14 When the agent made two or more changes for one message, "Undo all" undoes every one of them that can still be undone and says how many were left. `ASSUMED 2026-12-26`
- BH-AGT-15 To delete, the agent shows the items by name with Delete and Keep. Nothing is deleted until the person presses Delete. The question stays open until it is answered, and answering it twice has no further effect.

## Chat
- BH-AGT-16 The agent opens as a panel over the calendar or list, from its round button or from Agent in the sidebar, and closes with Escape. What was typed is kept.
- BH-AGT-17 The answer appears as it is written. Until the first words arrive, the panel says what the agent is doing.
- BH-AGT-18 A person can stop an answer. What was already written and changed stays, and can be undone.
- BH-AGT-19 Closing the panel or the page does not lose the chat. The answer is finished, and is there on the next visit. `ASSUMED 2026-12-26`
- BR-AGT-20 A person has one answer being written at a time. A second message waits until it is finished or stopped. `ASSUMED 2026-12-26`
- BR-AGT-21 A message has 1 to 4,000 characters after surrounding spaces are removed. `ASSUMED 2026-12-26`
- BR-AGT-22 Sending the same message twice by accident, such as a double click, never gives two answers or two sets of changes.
- BH-AGT-23 A person can start a new chat, open an earlier one and delete one. A deleted chat is gone for good; the tasks and events it made stay. `ASSUMED 2026-12-26`
- BR-AGT-24 The agent stops by itself after 25 steps for one message and says that it stopped. `ASSUMED 2026-12-26`

## Models
- BR-AGT-03 A person can choose which model the agent uses: any model their provider offers them that can use tools. (U-08)
- BR-AGT-25 A person has a default model, set in Settings > AI models, and can pick another for a chat. The choice holds for that chat only. `ASSUMED 2026-12-26`
- BH-AGT-26 The list of models comes from the provider itself, for the person's own key. A model that is missing from the list can be typed by name.
- BH-AGT-27 If the chosen model is no longer offered, the agent says so and asks for another. It never switches by itself.

## Keys (self-host)
- BR-AGT-04 In self-host the agent uses the person's own AI keys: Anthropic, OpenAI or Google. Once saved, a key is never shown again in full, only its last 4 characters. (U-16)
- BR-AGT-28 A key is checked with its provider before it is saved. A refused key is not saved, and the person is told.
- BR-AGT-29 A key is stored so that a copy of the database alone does not reveal it, and never appears in logs or error messages.
- BR-AGT-30 A person can replace or remove a key at any time, except that a key a working run is using is removed only after that run ends (BR-RUN-32). Removing it stops the agent from using that provider from the next message on.
- BR-AGT-31 Whoever runs the installation can point it at a local model server. People cannot enter an address themselves, so nobody can use Facedive to reach machines inside that network. `ASSUMED 2026-12-26`
- BH-AGT-32 Without a key or local server, the panel says that the agent needs an AI key and leads to Settings > AI models.
- BH-AGT-33 Settings > AI models says that chats, and the tasks and events the agent looks at, are sent to the chosen provider.

## Platform
- BR-AGT-34 On the platform the agent is not shown to anyone who is signed in until plans and the monthly AI allowance exist, so nobody can run up a cost that is not counted. `DEFERRED 2026-12-26` to the billing milestone; the plan rules are in later-milestones.md.

## When something fails
- BH-AGT-35 The person reads what went wrong in plain words, and can try again without typing the message again: the key was refused; the provider account is out of credit; too many requests, try again in a moment; the provider is not answering; the model declined to answer; the chat is too long, start a new one; the answer reached its longest length and stopped there.
- BH-AGT-36 Changes made before a failure stay, are listed, and can be undone.
- NF-AGT-37 Everything in the panel can be done with a keyboard alone and meets WCAG 2.2 AA. New answers are announced to screen readers without reading every word as it arrives. `ASSUMED 2026-12-26`
- NF-AGT-38 At 390 pixels wide the panel fills the screen and nothing is cut off.

## Later
- Suggested times shown on the calendar with an accent outline, to accept or dismiss together. `DEFERRED 2026-12-26` to the memory milestone, where the agent drafts a week.
- Undo and history for changes made through the Claude and ChatGPT connectors: with that milestone.
