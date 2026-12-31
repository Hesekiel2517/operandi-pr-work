<!-- help-ids: operandi.keySet.new, operandi.keySet.add, operandi.keySet.remove, operandi.keySet.rename, operandi.keySet.delete, operandi.keySet.current, operandi.keySet.key ; template: panel ; since: 0.1.1 -->
# Key sets

A **key set** is a named group of channels that you key together, such as everything in a hand. One button sets a key on all of them, whatever is selected.

## Make a key set

1. Click the labels of the rows you want in Properties (Shift-click adds more). A picked label is highlighted.
2. On the timeline, open **Channel Set** and choose **New Key Set From Selected Channels**.

A **Key Set** button appears beside **Channel Set** and shows the new set's name. To rename the set, or to make more, open **Key Set**.

## Key it

Go to a time and click **Key This Set** beside the **Key Set** button. Every channel in the set gets a key with the value it has now, in one undo step.

## Change a set

Open **Key Set** on the timeline:

- Pick another set in the list to make it current, or **(none)**.
- **Add Selected Channels** and **Remove Selected Channels** change the current set. In the Channels panel, right-click a channel and choose **Add to Current Key Set**.
- **Rename to Name** gives it the name you typed in **Name**.
- **Delete Set** deletes the set. The channels and their keys stay.
- **New Empty Key Set** and **New From Selected Items** make the other kinds of set.

## Tips

- A key set changes only what **Key This Set** does. The other key buttons, Auto Key and stepping from key to key work the same with or without one.
- A channel can be in several sets.
- **Key This Set** passes by whole items in a set. Add their channels to key them.
- Sets are saved with the scene.

## Related

- [Channel panel](channel-panel.md)
