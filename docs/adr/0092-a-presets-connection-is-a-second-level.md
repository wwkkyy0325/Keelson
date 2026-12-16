# 0092 — A preset's connection is a second level under the list

## Context

ADR 0091 made clicking a preset row load that preset into the form below, but
the panel kept one flat level: the preset list (with a name input and "save as
a new preset" beside it) sat above a connection form that was always on screen
and always belonged to whichever preset had been clicked last. Two things
followed. The form needed a separate hint line to say what it was
configuring, and a new preset was not something created and then filled in —
it was a name typed beside an existing form. The user asked for the ccswitch
shape: a New button, fill the preset in, create it, and the connection nested
one level under the preset it belongs to.

## Decision

- **Two levels.** The presets section shows the list and a `新建预设` button.
  A preset's connection — the model list/manual switch, the key, the search
  URL, and the button that writes it — lives in a card nested under the list
  (`.preset-editor`), opened by clicking a row or the new button, closed by
  `收起`.
- **Creating is its own mode.** `新建预设` opens the same card empty
  (`creating = true`): the name field appears, the form starts from the
  catalog's default model (or an empty manual form when no catalog is loaded),
  and the button says `创建` and calls `add_preset`. The preset does not exist
  until that button runs; collapsing the card writes nothing. After creation
  the card switches to that preset in edit mode.
- **The save logic is unchanged (ADR 0091).** Editing the active preset saves
  and reconnects; editing another preset calls `save_preset_connection`, stays
  open and says which preset took the change. The save button moved into the
  card (`保存并重连` for the active preset, `保存到该预设` otherwise); the
  panel footer is just `关闭`.
- **No backend change.** `add_preset`, `save_preset_connection`,
  `delete_preset` and `apply_preset` are used as they are. Switching which
  preset runs is still the status bar's preset menu.
- Deleting the preset open in the card closes the card.
- `defaultSelection` takes `Pick<SetupState, "providerId" | "model">` so a
  preset that does not exist yet can ask for the default model with empty ids.

## Consequences

- Settings reads as: the list of presets, then one preset's connection nested
  under it. No form is on screen that belongs to no row.
- New and existing presets share one editor; only the title, the name field
  and the button differ.
- Renaming an existing preset is still not possible from the panel: the name
  field belongs to the create step only.
- Covered: `svelte-check` 0 errors, vitest 112 passed (one new test for the
  empty-ids default selection), `cargo test` 113 passed unchanged, release
  build with `custom-protocol`. Not covered: the panel has no component test
  and the nested card was not seen in a running window.
