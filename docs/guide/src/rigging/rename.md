<!-- help-ids: Rename, rename.rename, rename.searchAndReplace, rename.addNumericSuffix, rename.addPrefixSuffix, rename.stripCharacters, rename.toLower, rename.toUpper, rename.removeWhitespace ; template: panel ; since: 0.1.0 -->
# Rename

The **Rename** tab changes the names of many items at once. It is in the
**Setup** set at the top of the toolbox.

Select the items first, in the order you want them numbered. The line at the top
of the tab says what a click will rename. It counts the layers selected in the
[Shader Tree](../panels/shader-tree.md) too. Items under a selected item keep
their names unless you select them as well.

Each click is one undo step.

| To do this | Fill in | Click |
| --- | --- | --- |
| Give everything one name | **Rename To** | **Rename** |
| Swap a piece of text | **Search For**, **Replace With** | **Replace** |
| Number the names | **Separator**, **Start Number**, **Number Length** | **Add Numeric Suffix** |
| Add text | **String**, **Separator** | **Add Prefix** or **Add Suffix** |
| Cut characters off | **Count** | **Remove from Start** or **Remove from End** |

Good to know:

- Two items can't end up with the same name in one click. The second gets
  **(2)**, the third **(3)**, and so on.
- **Replace** changes the text everywhere it occurs. Capitals matter unless
  **Ignore Case** is on. Leave **Replace With** empty to take the text out.
- **Number Length** puts zeros in front: 3 gives 001, 002, 003.
- Numbers are added after an old number: **Arm_1** becomes **Arm_1_1**. Remove
  the old one first with **Remove from End**.
- A name never becomes empty.

Open **Utilities** for **Convert to Lower Case**, **Convert to Upper Case** and
**Remove Whitespace**.

Renaming a joint renames its weight map too. Renaming a material group here
changes only its label; to rename the material itself, use
**Rename Material…** in the Shader Tree.

## Scripts

```text
rename.rename Leg
rename.searchAndReplace Left Right ignoreCase:true
rename.addNumericSuffix _ 1 3
rename.addPrefixSuffix Old _ prefix
rename.stripCharacters end 2
rename.toLower
```

Add `layers:12,15` to rename those Shader Tree layers as well.
