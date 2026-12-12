---
paths:
  - "**/*.md"
---

# Markdown documents

> **Context**
> - **What this is:** how Pothi's Markdown documents (`docs/`, rule files, `CLAUDE.md`) are written. Loads when a `.md` file is read or edited.
> - **Origin:** the Context-block and "documents inform, they don't bind" rules are copied from the user's global working agreement (`~/.claude/CLAUDE.md`) so the repo stands on its own (D10). When either copy changes, update the other.
> - **Last updated:** 2026-12-12.

## Context block

Every Markdown file opens, right after its H1, with a **Context** blockquote written for a future session that has none of today's conversation. Cover what applies:

- **What this is**, in one sentence.
- **Why it exists**: the goal and the problem behind it.
- **Environment**: versions, paths, tools, platform facts.
- **How we got here**, including failed approaches and why they failed, so they are not repeated.
- **Status**: done, proposed, open. Never imply more is finished than is.
- **Working notes**: verification commands, gotchas, related files.
- **Last updated**: an absolute date.

Revise the Context block in the same edit as the document; a stale one is trusted and misleads. `README.md`, changelogs and issue templates are exempt, since convention dictates how they open.

## Writing

- Mark anything unverified as unverified in the text itself.
- Absolute dates only (2026-12-12), never "today" or "last week".
- Plain hyphens only, never em or en dashes; ranges too ("3-5").
- Short sentences, concrete words, real numbers.

## The decision log (`docs/decisions.md`)

- Settled decisions get the next D-number, with the rejected alternatives and the reason, in the same commit as the change they cause.
- Open questions get O-numbers. They belong to the user: ask, don't settle them in code.
- The user is the authority. When a request contradicts a recorded decision, the request wins: say what the record says, confirm with the user, then update the record in the same session. Never cite a document back at the user as a reason not to do something.
