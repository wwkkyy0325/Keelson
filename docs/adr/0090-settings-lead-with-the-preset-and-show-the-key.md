# 0090 — Settings lead with the preset and can show the saved key

## Context

Two follow-ups to ADR 0089, reported after trying the fixed build:

1. **The panel drew the flow backwards.** Presets are now the container for
   every API setting, but the settings panel still listed the model and key
   form first and the preset section last. Picking a preset is now the first
   decision; the connection form edits what that preset owns.
2. **The key field was write-only.** After saving, the field showed only the
   placeholder "saved, leave empty to keep". On the machine the key belongs
   to, it already travels through the window to be saved; hiding it with no
   way to look at it means a typo can only be found by typing the key again.

## Decision

- **The preset section is the first section of the settings panel.** It names
  the active preset under its hint, and the hint text says that Save below
  writes into it. Clicking a preset in the list still switches to it at once
  and closes the panel, as before.
- **The key field has an eye toggle.** Revealing a key that is not being
  edited asks the host for the OS keychain entry of the slot on screen
  (`read_key` command, `readKey` in `api.ts`). The read is lazy: once per
  slot, on the first reveal. Hiding it returns the password mask; the read
  value is kept for the same slot so a second reveal does not ask again.
- **A typed draft wins over the stored key.** If the user typed something
  new, the eye shows the draft. Save still treats an empty field as "keep
  the key"; the stored key is never written back into `desktop.json`, which
  continues to hold only the key slot.
- **A slot change hides the value.** Changing the provider, the slot field
  or the list/manual mode clears the read key and closes the reveal, so one
  endpoint's key is never shown under another endpoint's name.
- **`read_key` is a local convenience, not a secret boundary.** It reads the
  same keychain entry `save_key` wrote, for a non-empty slot name. An empty
  slot is refused before the keychain is touched.

## Consequences

- Opening Settings, the first thing on screen is which preset will be edited;
  the connection, key, search and journal sections sit below it.
- The key can be checked against the provider's console without re-entering
  it; it is still stored only in the OS keychain.
- A slot whose key was removed outside the app answers with
  `settings.keyMissing` ("No key is saved in this slot") instead of showing
  an empty revealed field.
- Covered: `svelte-check` 0 errors, vitest 111 passed, `cargo test` in
  `desktop/src-tauri` 110 passed (one new test, `a_key_lookup_needs_a_slot`).
  Not covered: the eye toggle and the reordered panel have no component test
  and were not seen in a running window.
