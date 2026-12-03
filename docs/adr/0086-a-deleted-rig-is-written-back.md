# 0086 — A deleted rig is written back

## Context

Keelson had one way to lose its own front door. A rig and the profile a rig
points at are files, and the install writes them once into the state directory
(`~/.keelson/rigs`, `~/.keelson/profiles`); nothing inside the window can create
them again. Clearing the state directory, deleting a single rig, or deleting the
project directory a conversation was opened in therefore left `open_session`
with nothing to build an engine from. It returned an error, the failure page
appeared, and all three of its buttons called `open_session` again — the same
call, the same failure. The window could not be recovered from inside itself.

The second half is older than this ADR: `resolve_workspace` ended in
`std::fs::canonicalize(&wanted).unwrap_or(wanted)`, and `Engine::open` refuses a
path that does not resolve. A project folder that had been deleted (or whose
drive was unmounted) took the app down the same route.

Both are the same mistake: a shipped default was treated as user state that must
already be there, and a failure to find it was reported instead of repaired.

## Decision

1. **The files ship inside the app.** `tauri.conf.json` lists the repository's
   `rigs/` and `profiles/` as bundle resources, so a packaged install carries
   them at `resource_dir()/rigs` and `resource_dir()/profiles`. A source run has
   no such directory and uses the repository it was built in instead; `roots()`
   tries both and skips what is not there.
2. **`defaults.rs` writes them back where they are missing.** `install()` copies
   the two directories into the state directory, directory for directory, and
   skips every path that already exists — including a rig somebody edited or
   deleted on purpose. A file that cannot be written does not stop the rest; the
   return value is how many files had to be written, and zero is reported as
   nothing to do. `install_dir` is the same operation for one directory, used to
   restore only the profiles when the rigs are still listed.
3. **Discovery repairs, then reports.** `discover_rigs` runs the ordinary
   discovery first, so nothing is written on the normal path. Only when it finds
   no rig at all does it call `defaults::install` and discover again, printing on
   stderr how many files it wrote. `missing_rig_reason` names the directories
   that were searched and the first parse error, so a machine that genuinely has
   no rig says where it looked.
4. **Choosing a rig cannot dead-end while any rig exists.** `pick_rig` takes the
   rig the conversation recorded, else the default rig, else the first rig the
   install has. A conversation whose rig file is gone keeps its transcript and
   runs on a rig that is present. `restore_profile_if_missing` covers the one
   remaining shape — the rig is listed but its `profile` file is not — by
   writing the profiles back and letting the engine parse again.
5. **A missing project directory is put back, not refused.** `usable_workspace`
   keeps a directory that is there; creates a missing one, because a project's
   conversations are keyed by its path and the empty directory restores the list
   they belong to; and falls back to the default workspace, with a line on
   stderr, when the path is held by a file or its drive is gone. Losing the
   window is never the answer to a stale path.
6. **The failure page grows a way out.** It gains a fourth control, "choose
   workspace" (`pickWorkspace`), which calls `openDialog` and opens what the user
   picks. It is the only control on that page that is not the call that just
   failed.

## Consequences

- Deleting `rigs/`, `profiles/` or a project folder costs the user that content
  and no more: the app opens, the rigs come back from the install, the project
  list comes back with the new empty folder.
- A rig deleted on purpose is restored too, on the next open that finds no rig
  at all — the write-back is a repair of an empty set, not a preference. Edits to
  a rig that is still present are never overwritten.
- The repair is deliberately shallow: it runs when there is no rig to run and
  when a listed rig's profile is missing, not on every open, so a normal start
  still costs no writes.
- `desktop/src-tauri/src/commands.rs` tests cover the recreated directory, the
  fallback when it cannot be created, the rig chain and the empty-install case;
  `defaults.rs` tests cover write-only-missing, layered directories and a source
  that is gone. The rig and profile repairs are not exercised through a real
  window.
- A packaged install only proves it carries the resources at `tauri build` time:
  a run from the source tree passes the same tests while looking at the
  repository instead.
