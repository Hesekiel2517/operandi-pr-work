<!-- help-ids: operandi.key.toggle, operandi.channel.state ; template: concept ; since: 0.1.0 -->
# Channel status lights

Most rows in Properties have a small circle between the label and the field. That circle is the row's **status light**: it tells you where the value comes from, and it is where you key it. A row with a light is a **channel**, and a channel can hold keys.

## What the light shows

| Light | Meaning |
|---|---|
| Plain grey ring | At its default value. |
| Filled dot | Changed from its default, not animated. |
| Red ring | Animated: it has keys, but none on this frame. |
| Filled red dot | Animated, with a key on this frame. |
| Yellow dot in a red ring | Animated, and you changed it on this frame without keying it. The next time you change frames the change is dropped, unless you key it first. |
| Ring with an orange core | Driven: a channel link, a constraint or a node wire sets it, so keys would do nothing. |
| Ring with an orange arrow | Driver: this channel feeds a channel link. |
| Half-filled ring | Several items are selected and their lights differ. |

If more than one applies, driven wins, then the key states, then driver.

## Key a channel

1. Go to the frame you want.
2. Click the row's light. It turns into a filled red dot.
3. Go to another frame, change the value, and click the light again (or let Auto Key do it).

Click a filled red dot to remove that key. Right-click a light for the other key commands. Click a row's label to pick the channel for **S** (Set Key) and the Graph Editor; Shift-click picks more.

You can key while Move, Rotate, Scale or Transform is on: the light, **S**, **Shift+S**, **Shift+W**, **Shift+E** and the Animate ▸ Key entries key the values the item has right now, and the tool stays on for the next drag. Scripts and the MCP bridge still wait until the tool is dropped.

## Which rows can be keyed

Channels on item Properties key the same way, whatever the item is:

- an item's position, rotation and scale, and its common settings (Visible, Show Label, Label Offset and the rest);
- lights and cameras;
- materials and shader layers: the layer's **Enable**, **Invert** and **Opacity**, and every number, colour and switch the layer's settings show (Diffuse Amount, a texture layer's Color and Value, and so on);
- environments: Intensity, the Visible to switches, and the Environment Material's settings (sky colours, exponents, fog and so on);
- the **Render** item's settings on every tab, Final Color's **Denoising** rows, and **Bloom** and **Glare** in the Render window. A kit renderer's own settings key too;
- rig pieces and user channels.

Whole numbers, choices and switches hold their value until the next key. Decimal numbers and colours ease from one key to the next.

Text fields and item pickers have no light: they can't hold keys. Tool settings aren't part of the scene, so they never have lights either.

## For scripts

`operandi.channel.state item:<id>` (or `layer:<id>` for a shader layer, or `channels:` with a list) answers with every keyable channel, its value now and its state: `static`, `animated`, `key`, `edited`, `driven` or `driver`. A shader layer's channel is written `layer:<id>:<name>`, for example `operandi.key.set channels:layer:7:diffuse_amount`. The Render item is layer 0: `operandi.key.set channels:layer:0:samples`.

## Related

- [Channel panel](channel-panel.md)
- [Schematic](../rigging/schematic.md)
