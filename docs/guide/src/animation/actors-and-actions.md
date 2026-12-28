<!-- help-ids: operandi.actor.new, operandi.actor.current, operandi.actor.rename, operandi.actor.delete, operandi.actor.add, operandi.actor.remove, operandi.actor.key, operandi.actor.selectItems, operandi.actor.selectChannels, operandi.actor.query, operandi.action.new, operandi.action.activate, operandi.action.rename, operandi.action.duplicate, operandi.action.import, operandi.action.clear, operandi.action.delete, operandi.action.interpolation, operandi.action.offset, operandi.action.autoFit, operandi.actorPose.store, operandi.actorPose.activate, operandi.actorPose.set, operandi.actorPose.update, operandi.actorPose.add, operandi.actorPose.remove, operandi.actorPose.rename, operandi.actorPose.duplicate, operandi.actorPose.delete ; template: panel ; since: 0.1.0 -->
# Actors, actions and poses

An **actor** is a group of items you animate together, such as a character. An **action** is one version of its animation: a walk, a run, an idle. Pick an action and the actor plays it. A **pose** is one stored set of values, such as a fist or a smile, that you can key again anywhere.

All three are in a row under the timeline. It shows in the **Animate** layout, and in every layout once the scene has an actor.

## Make an actor

1. Select the items.
2. Choose **Actors > New Actor…**, type a name and press Enter.

## Make an action

1. Pick the actor in the list next to **Actors**, or select one of its items.
2. Choose **Actions > New Action…** and type a name.
3. Turn on **Transfer** to move the keys the actor already has into the action. Leave it off to start empty.
4. Press Enter, then animate as usual.

An action keeps only what you change in it. Anything else shows the animation you made with **(none)** picked, or the setup pose.

## Switch actions

Pick one in the list next to **Actions**. **(none)** shows the animation outside every action.

Several actors can play at once, each with its own action.

## Reuse an action

- **Actions > Duplicate…** makes a copy you can change on its own.
- **Actions > Import From** copies an action from another actor. The two need the same hierarchy; the names can differ.

## Store and set a pose

1. Pose the actor.
2. Choose **Poses > Store Pose…** and type a name.
3. In **Source Items**, choose the whole actor or the selected items.
4. In **Source Channels**, choose what to store: **Edited** (channels that aren't at their setup value), **Animated** (channels with keys) or **All**. Turn on **Transforms Only** to leave out everything but position, rotation and scale. Press Enter.
5. Go to another time, pick the pose in the list next to **Poses**, and click **Set**.

**Set** puts a key on every channel the pose holds, in the action that is playing. Poses belong to the actor, so every action can use them.

> On a channel with no other keys, the pose's key is the only one, so its value shows at every time.

## Actors menu

| Entry | What it does |
| --- | --- |
| **New Actor…** | Makes an actor from the selected items, the selected channels, or nothing |
| **Rename…**, **Delete…** | Deleting an actor deletes its actions and poses. The items stay |
| **Add Selected Items**, **Remove Selected Items** | Removing an item deletes its animation from every action and pose of the actor |
| **Add Selected Channels**, **Remove Selected Channels** | The same for single channels |
| **Select Items**, **Select Animated Channels** | Selects what the actor holds |

**Key Actor** sets a key on every animated channel of the actor, whatever is selected.

## Actions menu

| Entry | What it does |
| --- | --- |
| **New Action…**, **Duplicate…**, **Rename…** | Makes, copies or renames an action |
| **Import From** | Copies an action from another actor |
| **Interpolation** | Plays the whole action as **Curve**, **Linear** or **Stepped**. The keys don't change |
| **Offset…** | Moves every key by a number of frames |
| **Auto Fit** | Picking an action sets the time range to its first and last key |
| **Clear…** | Removes every key and value, and keeps the empty action |
| **Delete…** | Removes the action |

## Poses menu

| Entry | What it does |
| --- | --- |
| **Store Pose…** | Stores the values showing now as a new pose |
| **Update** | Gives the pose the values its channels have now |
| **Duplicate…**, **Rename…**, **Delete…** | Copies, renames or removes the pose |
| **Add Selected Items…**, **Remove Selected Items** | Changes which items the pose holds |
