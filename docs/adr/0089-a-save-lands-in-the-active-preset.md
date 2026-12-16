# 0089 — A connection save lands in the active preset

## Context

A user reported that after saving the API settings a switch only worked after
saving another preset and restarting the app. Three separate causes, all in the
desktop host:

1. **A save detached the connection from its preset.** `save_model` cleared
   `active_preset` with the comment "editing the connection by hand detaches it
   from the preset it came from". The connection then lived outside the preset
   list: the status bar marked nothing, the list did not show it, and the only
   way back was "save as a preset" — which is exactly the workaround the report
   describes.
2. **A finished background command pinned the old engine.** `conversation_busy`
   asked `!engine.background_tasks().is_empty()`, and `snapshot()` lists
   commands that have exited but whose result no turn has drained yet.
   `rebuild_wanted` was false for as long as such a row existed, so the reopen
   after a save returned the old engine — old connection — with no error. A
   restart rebuilt it, so the switch looked like it "needed a restart".
3. **A switch that did not happen looked like it did.** The panel closed on a
   successful reopen without asking whether the engine now ran the connection
   that had just been saved.

Two smaller things around the same setting: the panel's manual form kept the
key slot of the catalog provider the user came from, so a self-hosted key could
overwrite the catalog provider's; and the preset section still told the user to
press Save before storing a preset, which described the detaching behaviour.

## Decision

1. **Presets are the container for every API setting.** Saving a connection
   edits the active preset in place (`store_connection_in_preset`). A
   connection that is in no preset — an install from before presets, or one
   whose preset was deleted — becomes one, named after the provider and the
   model, with ` 2`, ` 3` … when that name is taken. There is no state in which
   a saved connection is not in a preset.
2. **Storing a preset adds one.** `save_preset` refuses a name that belongs to
   another preset instead of overwriting its rig and permission without saying
   so; renaming the active preset is still allowed.
3. **Rig and permission are written back into the active preset** by
   `save_rig` and `save_permission`, so switching away and back keeps them.
4. **A finished background command is not work in flight.** `conversation_busy`
   counts a streaming turn and background commands that are still `running`. A
   finished one waits for the next turn's drain whatever engine is open.
5. **A switch that did not take says so.** After the reopen, the settings panel
   compares the model the open engine calls (`sessionStatus().model`) with the
   saved setting; when they differ the panel stays open and shows
   `app.switchPending` — the conversation still has work in flight, the new
   connection applies when it ends.
6. **The manual form owns its key slot.** Entering it from a catalog provider
   sets the slot to `custom`; a connection that was already custom keeps the
   slot it has.

## Consequences

- `desktop.json` needs no migration: the config the report came from already
  names an active preset, and the next save writes into it.
- The status bar and the settings list now always agree about which preset is
  active.
- Switching a preset while a turn or a background command runs is still
  deferred, by design (ADR 0039). The difference is that the panel no longer
  closes as if it had switched.
- Covered by `cargo test` in `desktop/src-tauri`: the three new tests around
  `store_connection_in_preset` (`saving_a_connection_edits_the_active_preset`,
  `a_connection_outside_any_preset_becomes_one`,
  `a_second_automatic_preset_gets_its_own_name`). Not covered: `save_preset`
  and `conversation_busy` remain inside Tauri commands and an engine handle;
  neither has a unit test. Nothing here was seen in a running window.
- Left alone: `save_preset` from the status bar still defaults the name to the
  model, so a second store of the same model now answers with an error instead
  of silently replacing the first preset. The message says to pick another name.
