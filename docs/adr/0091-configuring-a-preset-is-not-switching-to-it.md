# 0091 — In settings a preset row is configured, not selected

## Context

ADR 0090 put the preset list first in the settings panel and left the click
behaviour of ADR 0089 in place: clicking a row called `apply_preset`, made that
preset the active one, reconnected and closed the panel. With presets now the
container for every API setting (ADR 0089), that made the settings panel the
wrong place to change one: there was no way to open a preset, look at what it
holds and change a model without switching the running window to it. The status
bar's preset menu already switches the connection, so the settings list was
doing the same job twice.

## Decision

- **Clicking a preset row loads it into the form below.** Nothing is applied,
  nothing reconnects, the panel stays open. The row that is in the form is
  marked `editing`; the row the window runs keeps the `active` badge and its
  accent border, so the two can differ on screen without being confused.
- **Save writes into the preset being edited.** A new command
  `save_preset_connection(id, …connection args…)` (`savePresetConnection` in
  `api.ts`) replaces the connection fields of that preset only; the name, rig
  and permission stay. When that preset is the active one the live connection
  follows, so the next turn runs what was saved — and only then does the panel
  reconnect and close, as before. Editing another preset saves in place, keeps
  the panel open and says `已保存到预设 {name}`.
- **"Save as a new preset" no longer builds the preset from the running
  connection.** `add_preset(name, …connection args…)` (`addPreset`) stores the
  form's values this time, under the typed name, and returns the id so the
  panel can open it. It does not become the active preset; `save_preset` stays
  for the status bar's own "save this connection", which does switch.
- **Switching a preset is the status bar's menu** (`apply_preset`, unchanged),
  which was already there. The panel's hints now say so.
- **The panel opens editing the active preset**, since the live connection and
  the active preset hold the same values. Deleting the preset being edited
  opens the active one, or none, which lets the next save store the form as a
  new preset.
- **A preset whose model the catalog no longer lists opens in the manual
  fields** with its own address, model, context and key slot, instead of
  silently picking another catalog model. Saving it then writes it as a manual
  endpoint (`provider_id = "custom"`), which is what the rest of the app would
  already have treated it as.
- **`save_model` and the new commands share one connection path** in
  `commands.rs`: `checked_connection` validates and normalises,
  `apply_connection` writes the live fields, `write_preset_connection` writes a
  preset, `store_connection_in_preset_id` decides by whether the preset is the
  active one.

## Consequences

- Settings is for configuring presets; the status bar is for picking which one
  runs. Clicking a row no longer closes the panel or touches the conversation.
- A save into a non-active preset does not need the engine to be idle: nothing
  is switched, so nothing is deferred.
- Keys are unchanged: the eye still reads the slot on screen from the OS
  keychain, and a typed draft is saved to that slot before either write path
  runs.
- Covered: `cargo test` in `desktop/src-tauri` 113 passed, including three new
  tests for `store_connection_in_preset_id` (another preset keeps the live
  connection, the active preset updates it, an unknown id is refused);
  `svelte-check` 0 errors; vitest 111 passed. Not covered: `add_preset` and
  `save_preset_connection` are thin Tauri wrappers over the tested helpers and
  have no test of their own; the panel's click-to-edit flow has no component
  test and was not seen in a running window.
