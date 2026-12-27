# Scico rules ledger

Every rule, preference, constraint and decision the user stated, verbatim, in the order they said it.
Append-only: a changed rule gets a new row, and the old row's status becomes `superseded by U-xx`.
Kinds: business (filed where the project keeps its business rules), working (how we work; coding rules go to .claude/rules/ or .agent/rules/ when
the project uses them), constraint (scope, limits).

| id | said (verbatim) | kind | status | lives in |
|---|---|---|---|---|
| U-01 | "i m tired of notion bcz it is so complex. I want a great, simple and good productivity features" | constraint | active | |
| U-02 | "agents integration like linking my app with claude(and its products), chatgpt(and its products)" | business | active | rules/later-milestones.md |
| U-03 | "i want calendar, ai agent to work for me" | business | active | rules/tasks-and-calendar.md |
| U-04 | "a todo viewer where i can add task and i i set time for task with calender, it comes to my calender" | business | active | rules/tasks-and-calendar.md |
| U-05 | "facedive mcp for claude and chatgpt working" | business | active | rules/later-milestones.md |
| U-06 | "this is gonna be a whole platform" | constraint | active | |
| U-07 | "slack integration" | business | active | rules/later-milestones.md |
| U-08 | "we will have an integrated ai and any model can be selected" | business | active | rules/later-milestones.md |
| U-09 | "when the app installed on desktop, and user working on web, it creates memories, espsodic and updating memories and checks user preferences and schedules through chats and calender making and tasks" | business | desktop part superseded by U-13; memory part active | rules/later-milestones.md |
| U-10 | "then it can make a calender for user based on personalization" | business | active | rules/later-milestones.md |
| U-11 | "basic(free, for basic calender and no ai use no mcp, limit on task creation)" | business | active | rules/later-milestones.md |
| U-12 | "pro(30usd, for calender and tasks and ai use and tasks, limits applies for 30 usd with extra usage credits option)" | business | active | rules/later-milestones.md |
| U-13 | "update: no desktop. preferences can be tracked by user online time and other stuff on online on web app" | business | active, supersedes the desktop part of U-09 | rules/later-milestones.md |
| U-14 | "yes ok." (accepts the four defaults: AI adds/moves/edits with undo and asks before deleting, inviting or posting to Slack; Basic 50 new tasks a month; Pro $15 of AI usage at cost then pauses until credits are bought; two-way Google Calendar sync on Pro; order tasks+calendar, AI, memory, MCP, billing, Slack; no docs, databases or team workspaces for now) | business | active | rules/later-milestones.md |
| U-15 | "we will develop this using laravel rust framework" | constraint | active | docs/architecture/interface-contract.md |
| U-16 | "we will have two modes: self host and platform. for platform, billings gets enabled and for self host, user use byok with no billings like things" | business | active | rules/accounts-and-modes.md |
| U-17 | "now design ui interface. with main page when user is not signed in inspired by roverfab.com and just copy first two sections and footer area. not between xtwo spilit sections. we will have non-boder radius grid of features" | business | active | rules/appearance.md |
| U-18 | "use my chrome browser" (to view roverfab.com for the landing page reference) | working | not possible in this cloud session: no Chrome tools | |
| U-19 | "amke ui modern and dark. with multiple accent option in artifact for my choosing" | constraint | active; default accent picked in U-24 | docs/design-system/ once picked |
| U-20 | "take inspration from notion" (its look and calm; U-01 still rules out its complexity) | constraint | active | docs/design-system/ once picked |
| U-21 | "use chromme or browser in your cloud anyway" (to view the reference site) | working | active, supersedes U-18 | |
| U-22 | "ufffffff. make ui inspired completely from notion" | constraint | active; strengthens U-20: Notion's look and interaction patterns throughout, dark (U-19). Square corners stay only on the landing feature grid (U-17). No Notion logo, artwork or wording | docs/design-system/ once picked |
| U-23 | "start building" (the go for the design and scope agreed so far) | working | active | |
| U-24 | "use blue and accent will be choosable when user signedin, from settings > appearences" | business | active | rules/appearance.md |
| U-25 | "suggst me some other names, complete rename options" | working | open: options given, no name chosen; stays Facedive until then | |
| U-26 | "we will have claude and chatgpt native connectors in their apps for connecting to our platform" | business | active, details U-05 | rules/later-milestones.md |
| U-27 | "and slack integration in our app, and google calendar and google drive integration" | business | active; Google Drive is new scope | rules/later-milestones.md |
| U-28 | "see that can we connect form this side to spin sessions and agents on claude and chatgpt as per schedules in our calender and can we list agent schedules and routines in those platforms in our calender? this will be our core milestone if possible technically and relibaly" | business | active; feasibility being checked | rules/later-milestones.md |
| U-29 | "give me list of 30 names" | working | open: 30 given, no name chosen | |
| U-30 | "can we not run it using chatgpt subscription account?" | business | active: wanted; possible through Sign in with ChatGPT, see docs/architecture/agent-runs.md | rules/later-milestones.md |
| U-31 | "can we not set schedules for those platforms from this platform?" | business | active: wanted; no API creates them inside the apps, a one-time runner is the way round | rules/later-milestones.md |
| U-32 | "open source it" (answers whether the self-host version will be open source) | constraint | active | docs/architecture/agent-runs.md, LICENSE |
| U-33 | "create multiple commits on my name" | working | active: the user is the author of every commit, and work goes in as several focused commits | |
| U-34 | "Rewrite old commits" (put the user's name on the 15 earlier commits of the working branch; approves replacing that branch's history once) | working | done 2026-12-26 | |
| U-35 | "Keep it private for now" (the repository; still open source later, U-32) | constraint | active until the user says to make it public | |
| U-36 | "rememebr in memory always create multiple commits from my side to count my contributions" | working | active, strengthens U-33 | saved to memory |
| U-37 | "Merge into main" (the finished step 1 work, up to c3f3152; later steps each wait for their own yes) | working | done 2026-12-26 | |
| U-38 | "Merge step 2 into main" (the AI agent, before a test with a real AI; later steps each wait for their own yes) | working | done 2026-12-26 | |
| U-39 | "start making next phases." (the go for step 3 and the phases after it, without waiting for a key; merges into main still each wait for their own yes) | working | active | |
| U-40 | "i want as much possible as much things done before afternoon. i m going to sleep" (work on through the phases unattended; decide open points, mark them ASSUMED and list them at the end) | working | active | |
| U-41 | "now draft roadmap for me here" (a roadmap in the chat) | working | done 2026-12-27 | |
| U-42 | "next time use smaller models for smaller tasks and simpler tasks like sonnet for straight coding and non complex tasks" (applies from the next agent on; those already running finish as they are) | working | active | |
| U-43 | "use sonnet for working" (all agent work runs on sonnet, complex work too; widens U-42) | working | active | |
| U-44 | "make multiple commits and keep each pr small." (finished work reaches main through small pull requests, each with several focused commits; merging each still waits for the user's yes) | working | active, with U-33 and U-36 | |
| U-45 | "them merge each pr." (go-ahead to open the small pull requests for the finished steps 3, 4 and 5 and merge each into main) | working | active, answers the open merge question | |
| U-46 | "Build calendar dragging" (dragging and resizing on the calendar, picked as the next step) | business | promoted | rules/tasks-and-calendar.md BH-CAL-11 to 15 |
| U-47 | "reduce totoal commits count and contributions to approximately to 100 and keep small prs" | working | active, narrows U-33, U-36, U-44 | docs/session/state.md |
| U-48 | "Replace main history" (yes to replacing the history of main on GitHub with the shorter one of about 100 commits) | working | active, answers the question under U-47 | docs/session/state.md |
| U-49 | "Merge both" (yes to merging the two calendar dragging pull requests, 75 and 76, into main) | working | active, answers the merge question under U-46 | |
