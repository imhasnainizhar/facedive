Rev: 5 | Updated: 2026-12-27

# Plans, billing and credits

Only on the platform. A self-host copy has none of this (BR-ACC-02, BR-ACC-03). (U-12, U-14, U-16)

## Plans
- BR-PLN-01 Basic is free: calendar and 50 new tasks a month, with no AI and no MCP.
- BR-PLN-02 Pro is 30 US dollars a month: calendar, unlimited tasks, AI, agent runs, memory, MCP, Slack and Google Calendar.
- BR-PLN-05 A person pays on the payment company's own page. Facedive never sees or keeps a card number.
- BR-PLN-06 A person can cancel at any time. Pro lasts until the end of the month they paid for. (`NEEDS-REVIEW`: refund and withdrawal rights by country)
- BR-PLN-07 When Pro ends, nothing the person made is deleted. Tasks, memories and results stay readable; the AI, agent runs, connected apps, Slack and Google stop, and work again when they return to Pro. A run planned for a day without Pro is shown as failed and says why. A run already at work when Pro ends finishes, because its money was set aside at the start. Saved routines and connections stay visible and can still be removed. `ASSUMED 2026-12-27`
- BR-PLN-08 When a payment fails, the person is told and Pro goes on while the payment company tries again, but the new month's AI allowance starts only once it is paid. `ASSUMED 2026-12-27`
- BR-PLN-09 A person never has two paid subscriptions at once.

## AI usage
- BR-PLN-03 Pro includes 15 US dollars of AI usage a month, counted at cost. At 15 dollars the AI pauses until the person buys credits.
- BR-PLN-10 The month is the one the person pays for. The allowance starts again at each renewal, and what is left does not carry over. `ASSUMED 2026-12-27`
- BR-PLN-11 At cost means the AI provider's public list price for exactly what was used, with nothing added. A model whose price Facedive does not know is not offered on the platform. `ASSUMED 2026-12-27`
- BR-PLN-12 Chats, learning from chats and agent runs through Facedive's keys count. Work on the person's own Claude or ChatGPT plan does not.
- BR-PLN-13 When the money runs out in the middle of an answer, the answer stops after the step under way, keeps what it did and says so. The small amount by which that step passed the end is not charged. `ASSUMED 2026-12-27`
- BR-PLN-14 A run starts only when what is left covers its spending limit. That amount is set aside while it works, and afterwards only the real cost is taken. `ASSUMED 2026-12-27`
- BR-PLN-15 On the platform the AI uses Facedive's own keys. People cannot enter theirs there. `ASSUMED 2026-12-27`

## Credits
- BR-PLN-04 A person is never charged automatically for extra usage.
- BR-PLN-16 Credits are bought once at a time for 10, 20 or 50 US dollars, and count one to one. The monthly allowance is used first. `ASSUMED 2026-12-27`
- BR-PLN-17 Credits do not expire. They need Pro to be used, and wait while a person is on Basic. (`NEEDS-REVIEW`: rules on prepaid credits) `ASSUMED 2026-12-27`
- BR-PLN-24 At a renewal the past month's unused allowance goes on until the new month is paid or its payment fails, for at most 24 hours. `ASSUMED 2026-12-27`
- BR-PLN-25 A run may be planned for later when nothing is left, because a renewal or credits may come first. The person is warned while planning it. Starting one now is refused. `ASSUMED 2026-12-27`
- BR-PLN-18 Credits that are refunded or disputed are taken back. If they were used already, the AI pauses until what is left, allowance and credits together, is above zero again. If the refund fails or the dispute is won, the credits come back. Never more is taken back than was bought. A month refunded or disputed in full ends what is left of its AI allowance; Pro itself ends when the subscription does. `ASSUMED 2026-12-27`
- BR-PLN-19 One payment gives its credits or its month exactly once, however often the payment company tells us about it. News that never arrives is found within a day by asking for it.

## What people see
- BH-PLN-20 Settings > Plan shows the plan, what it includes, its next date, the AI usage of this month in dollars, the credits left, what was bought, and buttons to upgrade, buy credits and manage the payment.
- BH-PLN-21 From 80 percent of the allowance, a quiet line beside the chat says how much is left. When paused, the chat says so with one button to buy credits.
- BH-PLN-22 A feature that needs Pro says so where it would be, in one sentence, with one button. It is never shown as broken.
- BH-PLN-23 Prices are shown before tax, and say so. (`NEEDS-REVIEW`: sales tax and VAT)
