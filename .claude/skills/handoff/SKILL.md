---
name: handoff
description: Compact the current conversation into a handoff document for another agent (Claude or Codex) to pick up.
argument-hint: "What will the next session be used for?"
disable-model-invocation: true
---

> Adapted from the `handoff` skill in [mattpocock/skills](https://github.com/mattpocock/skills) (MIT, Copyright (c) 2026 Matt Pocock). Licence text: `LICENSES/MIT-mattpocock-skills.txt`. Operandi changes: project files to read, the maintainer's private status file, what must stay out.

Write a handoff document summarising the current conversation so a fresh agent (Claude or Codex) can continue the work. Save it to the temporary directory of the user's OS (`$TMPDIR`, else `/tmp`; `%TEMP%` on Windows), not the repo. Never commit it.

Start the document with the date and time you wrote it, and tell the next agent that every claim was true then but may have moved on: check any state (branches, PRs, issues, worktrees) before acting on it.

Tell the next agent what to read first:

- `AGENTS.md` in the repo. It holds the rules every agent here follows (clean room, checks, git, code style). Codex reads it directly; Claude reads it through `CLAUDE.md`. If Claude hands off to Codex because Claude's usage ran out, `AGENTS.md` is the fallback rulebook.
- The maintainer's private status file `~/Developer/Operandi-Handoff/STATUS.md`, if it exists on this machine. Say whether you refreshed it. If the work changes what that file says (open branches, what is waiting on a merge), tell the maintainer it needs a refresh. Don't paste its contents into the handoff.

Include:

- The branch, worktree path, and the last commit.
- What is done, what is half done, what is blocked, and what the maintainer still has to decide or approve ("merge it", pushes, deviations from the UI bible or research rules).
- A "suggested skills" section naming which skills the next agent should call.

Do not duplicate content already captured in other artifacts (specs, plans, PRs, issues, commits, diffs). Reference them by path or URL instead.

Keep out of the handoff:

- Secrets, passwords, keys and personal details.
- Anything from Modo or from the private Research folder. Only behaviour specs cross over (`AGENTS.md`, clean-room boundary).
- User scene files and anything that identifies their contents (the bike, `test.opscene`, a tester's model). Name them as "the user's scene, local only" if needed.
- Codex's own branches and worktrees are not yours to touch; say so if the next agent is Codex's counterpart.

If the user passed arguments, treat them as a description of what the next session will focus on and tailor the doc accordingly.
