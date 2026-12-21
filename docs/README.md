# RuBrew docs

> Status: draft · Owner: Rex57 · Reviewed: 2026-12-21

The map of the docs. It holds no facts of its own: it sends each question to the one page that answers it.

## By question

| Question | Page |
|---|---|
| What is RuBrew? | [README](../README.md) |
| Who is it for, what does it promise, and how does it clean itself? | [Product](product.md) |
| How do AI agents use RuBrew, and what is Fast Food mode? | [Product: For agents](product.md#for-agents) |
| What happens when I close the window, and how does RuBrew update itself? | [Product: When the window closes](product.md#when-the-window-closes) |
| What does an agent read about RuBrew? | [The skill](../skills/rubrew/SKILL.md) (a draft) |
| What does RuBrew look like, how does it move, and how does it speak? | [Design](design.md) |
| What does a word such as keg, leaves or tree mean? | [Product: Words](product.md#words) |
| What is done, and what comes next? | [Roadmap](../ROADMAP.md) |
| Which decisions are open? | [Roadmap: Open decisions](../ROADMAP.md#open-decisions) |
| What did we decide, and why? | [Decisions](decisions.md) |

## How we keep docs

- Each fact has one home. Other pages link to it.
- Every page has a status line. `Reviewed` is the day someone last read the whole page.
- A new decision goes on top of [decisions](decisions.md). A change of plans goes in the [roadmap](../ROADMAP.md).
- `python3 -I tools/check_docs.py .` checks the links, the map and the status lines.
