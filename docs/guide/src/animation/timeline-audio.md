<!-- help-ids: operandi.audio.load, operandi.audio.remove, operandi.audio.settings ; template: concept ; since: 0.1.0 -->
# Sound on the timeline

Put a WAV file on the timeline to animate to a voice or a piece of music. A scene has room for one sound. Operandi saves the sound with the scene but doesn't play it yet.

## Load a sound

1. Choose **File > Load Audio to Timeline…**.
2. Pick a `.wav` file.

The new sound takes the place of the one already there. **File > Remove Audio from Timeline** takes it off again. Both can be undone, and neither changes the file on your disk.

Operandi reads ordinary uncompressed WAV files. If a file isn't one, or is damaged, a message says so and your scene stays as it was.

## When it starts, Scrub and Mute

These settings belong to the timeline. They stay as they are when you load, replace or remove a sound. Set them with a command:

| To | Type |
|---|---|
| Start the sound at frame 12 | `operandi.audio.settings start:12` |
| Start it between two frames | `operandi.audio.settings start:10.5` |
| Start it after 2 seconds | `operandi.audio.settings startTime:2` |
| Turn Scrub off | `operandi.audio.settings scrub:false` |
| Turn Mute on | `operandi.audio.settings mute:true` |

A start outside the scene's range moves to the nearest end of the range. The start is a moment in time, so it stays put when you change the frame rate.

## Keep the sound with the scene

The scene remembers where the WAV is. It doesn't contain a copy, so keep the two together:

- **Without a project**, keep the scene and the WAV in the same folder, or in folders inside it. You can then move that folder anywhere.
- **With a project set**, a WAV from outside is copied into the project's `references` folder, and you can move the whole project. See [Projects](../interface/projects.md).

## If the sound is missing

The scene still opens, and a message names the missing file. Put the WAV back where the message says and open the scene again. You can save meanwhile: the scene keeps the link and the settings.

## Related

- [Time settings](time-settings.md)
- [File menu](../menus/file.md)
