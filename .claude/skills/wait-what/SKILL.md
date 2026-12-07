---
name: wait-what
description: "Stop. That last message did not land: re-explain it in plain words."
disable-model-invocation: true
---

> Adapted from the `wait-what` skill in [mattpocock/skills](https://github.com/mattpocock/skills) (MIT, Copyright (c) 2026 Matt Pocock). Licence text: `LICENSES/MIT-mattpocock-skills.txt`. Operandi changes: plain language for a product designer, not a developer.

The reader says they don't understand where you've got to. Explain your last message again, from the start.

The reader is a product designer, not a developer. So:

1. **Start with what it means for them.** One or two sentences: what changed or what is wrong, as the person using Operandi would see it ("the colour change froze the window for 30 seconds"), not as the code sees it.
2. **Give a little context.** Why you were doing this, in the order things happened.
3. **Use short, plain sentences.** One idea each. Prefer everyday words. No code names, file paths, function names, branch names or tool names unless the reader needs one to act. If you must use a technical word, explain it in the same sentence ("a branch, which is a separate copy of the work").
4. **Use the words the modeling tools use** (polygon, edge, selection, Move tool, Bevel) when they fit. Those are the reader's words.
5. **Say what you need from them, if anything.** Put it last, as one clear question or action. If nothing is needed, say "nothing needed from you".
6. **Be honest about gaps.** Say what you checked and what you only guessed.

Keep it short. Don't apologise and don't repeat the whole thread.
