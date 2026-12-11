# The coding rig

A living summary of the first rig: what it can do, what it refuses, and where
it still stops. The task docs under `tasks/m4*.md` hold the per-increment
evidence; this file is the map.

## Boundary

The rig is a profile, a persona and a set of tools over the Keel kernel. It
reads and edits the workspace the user chose, runs the project's own check
after a turn that changed files, and reports evidence. It does not index the
workspace, speak LSP, or execute an arbitrary command without permission.

## Tools

| Tool | Contract |
|---|---|
| `read_file` | UTF-8, `offset`/`limit`, optional `line_numbers`; every read stops at 1000 lines and names the next offset; a ranged read names the file's line count; 8 MiB head cap; the ledger records line coverage, so ranges that cover every line allow a rewrite. |
| `write_file` | Creates or replaces a file; an existing file needs a full read; the previous version goes to the trash. |
| `edit_file` | One exact replacement, optional `replace_all`; CRLF/LF fallback preserves the file's endings; needs a current read; the result names the line every replacement landed on.
| `multi_edit` | Several replacements to one file; validates all in memory, one backup, one write; the result names every line it landed on.
| `apply_edits` | Parallel `paths`/`old`/`new` lists across files; validates every replacement before any write; a write failure restores earlier files from backups; the result names `file:line` for each replacement. |
| `glob` | `*` and `**`, newest first, bounded; ignores `.gitignore` and build directories. |
| `code_search` | Literal or regex, case flag, glob filter, `context` 0-5 with merged blocks; bounded by matches, line length and output bytes; ignore-aware. A file above 8 MiB is not searched and is named in the output. |
| `git_diff` | Read-only `status` or unstaged `diff`, optional `path`; 15 s timeout and 32 KiB cap; no permission card. |
| `shell` | Fixed argv, no shell; allowlisted programs; optional background and `mutates` hint; confirm-only. |
| `list_dir`, `move_file`, `delete_file` | Bounded directory and file operations; delete and overwrite keep a trash copy. The kernel also has `make_dir`, but the coding profiles do not expose it: `write_file` already creates missing parent directories. |
| `list_trash`, `restore_file` | Inspect and restore recoverable versions. |
| `todo` | A turn-scoped task list; the kernel continues while it is open. |

## Verification

- Detection order: Cargo, Go, Python, Node. Each check targets its project
  directory at the workspace root, depth 1, 2 or 3.
- Cargo uses `--manifest-path`; Go uses `-C`; Node uses `npm --prefix`;
  Python runs `pytest` when the project declares it (config file or
  requirements) and `unittest discover` otherwise, with a project `.venv`
  preferred over the bare interpreter. The venv interpreter runs from its
  workspace path: a check may name a program by an absolute path inside the
  workspace when the file name is allowlisted.
- Every project of an ecosystem is a candidate; every Python test root that is
  not nested inside another is a candidate.
- After a turn that changed files, the host selects the deepest project that
  contains each changed path (from `write_file`, `edit_file`, `multi_edit`,
  `apply_edits`, `move_file`, `delete_file`, `make_dir`, `restore_file`, or a
  shell call marked `mutates: true`). No match runs every check.
- A workspace whose tooling is outside those ecosystems can declare its own
  checks in `.keelson/checks.toml`:

  ```toml
  [[check]]
  name = "jvm"
  program = "java"
  args = ["-version"]
  ```

  A declared check always runs, its id is `workspace-check:<name>`, and its
  program still has to be allowlisted. A file that does not parse becomes one
  required item (`workspace-checks-file`) whose reason quotes the error, so a
  typo is visible instead of silently leaving the workspace unchecked.
- Each item id is `workspace-tests:<ecosystem>:<project>`; a Python id uses
  the test root. A failure names the item.
- A command or test item reports its own run time as `[duration: 0.42 s]` in
  the evidence, on pass and on failure, so the cost of a check is visible
  where its result is.
- The shell tool is not a workspace change unless the model sets `mutates`.
  A shell-only turn that omits the hint skips verification.

## Safety

- Permissions: `workspace_auto` auto-allows reads and workspace writes;
  `shell` is confirm-only; extra roots are explicit and read-only by default.
- Read ledger: one per engine; `write_file` on an existing file needs a full
  read, edits need a current read; a changed file is refused with a re-read
  instruction.
- Trash: overwrite, delete and restore keep the previous version; the desktop
  offers `list_trash`/`restore_file`.
- Checkpoints: the desktop snapshots the workspace in a shadow repository
  before and after a turn; `撤销本轮` restores the latest turn's paths.
- Secrets: the API key lives in the OS keychain; `.env` is ignored; no key is
  logged or committed.

## Persona

The coding persona forbids inventing output, claiming an unrun command,
weakening tests, writing secrets, installing packages or changing the
interpreter to make a check pass, and mixed-separator test paths. It asks for
a full read before `write_file`, `line_numbers` when lines matter, `mutates`
for a writing shell command, `apply_edits` for a cross-file change, a
`git_diff` review before finishing, and a completed `todo` list in one turn.

It also refuses to fill a greenfield brief by invention (ADR 0087). A message
that says what a thing is for ("a personal site for my IP: jobs, notes") does
not say which pages exist, what the copy says or how it looks; the turn
delivers the structure, one real page, placeholders named as placeholders and a
build, then asks the two to four questions it would otherwise have answered
for the user — all of them in one `keel_interact` call, because a second one
in the same response is refused and ends the turn. A brief for something that
is not a site takes the same shape: one script that runs end to end, its paths
and columns as constants, `# TODO` where the user's knowledge goes. What
summons the question is where the missing answer lives, not how big the build
would be: a thirty-line script that invents a column name costs the user the
same as a site that invents a bio. The rule stops at a repository that already
decides: a bug, a refactor or a failing check is answered, not asked about.

## Writing a brief

A turn costs what its brief does. The same rig spent 617.79 s on a one-line bug
report and 137.20 s on a feature whose five elements were written down.

Say five things:

1. **Goal** — what must be true when the turn ends.
2. **Where** — the files, modules or symptoms you already know; "start in X"
   when you do not.
3. **Constraints** — what must not change: tests, public API, other modules.
4. **Acceptance** — the check that decides it, when it is more than the suite.
5. **Evidence** — "run the suite and report the real result" is already the
   persona; say it when the task is about a specific failing case.

Leave out how to do it. The expensive part of a vague brief is the model
discovering the requirement space: in the DocFusion run it extracted the clap
crate source to confirm an enum before editing.

**The rig can ask.** The kernel offers every non-final model call a control
tool (`clarify`, `choice`, `plan_approval`); the provider turns the call into an
`InteractionRequest`, the driver routes it to the host, and the desktop renders
it as a card with the options. `PermissionCard` answers with the option id, so
a `choice` needs no new UI.

The persona uses it in two places. Once, before editing, when the repository
cannot answer a choice that changes the result — which file holds the behavior,
whether a test may change, which reading of the request is meant. And in a
greenfield turn, where the answer is the user's own facts, voice or taste and is
therefore not in the workspace at all (ADR 0087): the shape is built, the
sections and the copy wait for the answer.
The model names the option it would pick in `recommended`, and the card marks
it (`推荐` / `Recommended`), so the answer is one click.
Everything else keeps existing behavior, states the assumption, and continues.
A fixed questionnaire before every turn was rejected: it taxes every small
task to help a few large ones.

## Test matrix

| Layer | Coverage |
|---|---|
| Keel kernel | Tool contracts: read ledger, CRLF, multi-edit, apply-edits, glob, regex/context search, ignore walk, shell, trash, verification, turn driver, acceptance selector. |
| Keelson host | Engines, stores, rig schema, check detection/selection, named ids, git tool, registry, persona/instructions. |
| Deterministic evals | `examples/demo-workspace`, `inventory-workspace`, `shop-workspace`, `polyglot-workspace`, `cross-file-workspace`, `messy-workspace`. |
| Live evals | `coding_eval` (Python two-module), `shop_eval` (Rust multi-file), `polyglot_eval` (Node vs failing Python), `cross_file_eval` (two-file rename), `messy_eval` (1274-line Python plus 570-line Java repair), `ask_eval` (a choice the repository cannot answer), `greenfield_eval` (one-line briefs in two shapes — a site and a script — counted in calls and files, failing when nothing is asked), `real_task_eval` (external copy). |

Live eval record on 2026-11-09 against a local OpenAI-compatible endpoint
(`q2_0`, 256k window):

| Eval | Result |
|---|---|
| `coding_eval` | passed (17.76 s, 12 model calls) |
| `messy_eval` | passed (132.47 s) — both indentation regions and both braces repaired; python check 0.09 s, `javac` 0.58 s |
| `real_task_eval` on a copied DocFusion | passed (617.79 s) — found and fixed `docfusion` exiting 2 on an argument error, a code its own schema reserves for a partial run; 576 tests and clippy pass, `schema` output unchanged |
| `real_task_eval` on a copied ValveGuard | passed (137.20 s) — implemented the open `compare_demos.py` harness; three projects were detected (two Cargo, one Python) and only the Python check was selected; 15 passed / 6 skipped after the change |
| `ask_eval` | passed (26.24 s) — the model asked one `choice` with three options because the brief's currency decision was not in the repository, then finished the turn with the answer |

The same endpoint held a 256,285-token prompt with a leading needle
(`4739281`) and answered it correctly; prefill 28.7 s for 187k fresh tokens,
184 tokens/s decode.

Live eval record on 2026-11-08:

| Eval | Result |
|---|---|
| `coding_eval` | first attempt failed (13.03 s), rerun passed (30.45 s) |
| `shop_eval` | passed (85.76 s) |
| `polyglot_eval` | passed (8.63 s) |
| `cross_file_eval` | passed (11.71 s) |
| `keelson doctor` | 2 rigs, 2 profiles |

Live eval record on 2026-12-03, against the desktop's own DeepSeek slot
(`deepseek-flash` at `https://api.deepseek.com`, key read from the app's
`api-key:deepseek.keelson` keychain entry):

| Eval | Result |
|---|---|
| `greenfield_eval` | run 1 failed (156.09 s, 29 calls, 22 files; the one `choice` came after the build), runs 2 and 3 passed (119.19 s / 272.90 s, 9 and 10 files; the `choice` came first) |

Run 1 is what put the number in the persona: the ten-file ceiling, the route
list written as data, and the ban on invented personal facts all date from it
(ADR 0087).

A live eval is a model run, not a deterministic test. The first `coding_eval`
attempt was a model-side miss; the rerun passed without a code change. Treat a
single live failure as a signal to inspect the transcript, not as a product
defect.

## Known limits

- No LSP, no symbol graph, no semantic rename. `apply_edits` is textual.
- Discovery stops at depth 3; a manifest or test root deeper is missed.
- A file larger than 8 MiB cannot be read whole: the recorded digest is of the
  prefix, so neither an edit nor a rewrite matches it. Only inspection works.
- One check per project; a project with no recognized manifest is unverified
  unless the workspace declares a check. A declared check runs at the
  workspace root and cannot name a working directory; it also runs on every
  verified turn, not only when its files changed.
- The declared-checks file is read when the engine opens, so an edit takes
  effect in the next session. It is the user's configuration; the persona
  tells the model not to edit it to make a check pass.
- The Node check needs a `scripts.test`; a Python check needs a
  `test_*.py`/`*_test.py` file; Go runs `go test ./...` even with no test
  files; Cargo runs the workspace.
- Shell-only mutations depend on the model setting `mutates`.
- The desktop checkpoint undo covers the latest turn only.
- A `git_diff` in a non-repository workspace returns a plain message.
- A greenfield brief used to have no run verdict. `tests/greenfield_eval.rs`
  now encodes two, as tests: `a_site_brief_comes_back_as_a_shape` and
  `a_pipeline_brief_comes_back_as_a_shape` — ≤ 40 calls, ≤ 12 files, at least
  one file, and at least one question. Run on 2026-12-03 against
  `deepseek-flash`: the site brief 29/22 (fail, asked after the build), 10/9 and
  23/10 (pass), 17/10 and 12/10 on the current wording; the pipeline brief 39/2
  with nothing asked (fail), then 29/3, 30/1 and 24/1 (pass, one question
  first). The final pair ran together in 285.25 s. What runs on every
  `cargo test` is still only `tests/rig_tools.rs` matching the persona
  sentences — the live eval stays `#[ignore]`d because it needs a key and a
  provider.
- Two interactions in one model response end the turn. The driver retries once
  and then reports `model returned more than one interaction in one response`
  (`crates/keel-runtime/src/driver.rs`, Keel), and since only the last of the
  queued requests is answered, accepting them would silently drop questions.
  One measured run died that way (3 calls, 0 files); the persona now says one
  `keel_interact` call carries every question.

## Next candidates

1. LSP diagnostics or a read-only `diagnostics` tool behind a safe policy.
2. A per-workspace check command override for projects outside the four
   ecosystems.
3. Checkpoint history with per-turn undo.
4. A real-repository eval with several ecosystems and tests.
5. A third brief whose answers are the user's but the build is trivial — a
   one-off query, a rename script — to check the ask trigger survives a brief
   the model can finish in two tool calls. The script shape passed, but it was
   the smallest one that still had a schema to guess.
