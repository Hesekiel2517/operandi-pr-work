# Discord test-build posts list pull requests a merge train closed

- **Build log:** the test-build post on Discord left out pull requests that a
  merge train landed and that were then closed, such as Union All (#2830) on
  2026-12-29. GitHub links a commit to a pull request only while it is open
  or merged, and a "merge main in" commit added afterwards never lands. The
  poster now also finds a pull request by the train's "Merge PR #N into"
  commit, and peels later merge commits off its head before checking that its
  own work landed.
- **Build log:** `scripts/discord-missed-prs.txt` lists pull requests an
  earlier post left out by mistake; the next post includes them. It starts
  with the five the 2026-12-29 post missed. Empty it once that post is out.
