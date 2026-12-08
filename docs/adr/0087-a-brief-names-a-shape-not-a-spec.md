# 0087 — A brief names a shape, not a spec

## Context

One line opened a turn in the desktop app (session `s-18ef479f2ed94a64`, project
`d8611df38c0d54b6`, rig `coding-live`, workspace `D:\workspace-new\wwkkyy0325\Drydock`):

> 我要做一个个人站，后续放我的各种内容信息，为我的个人ip服务，包括不限于，求职，技术落档，等发挥个人站的作用

Forty-odd characters of purpose. The turn answered it in 107 model calls over
850.6 s and left 30 files under `src/`, 21 KB of stylesheet, three sample notes,
three sample projects, a resume page with invented entries, an OG image, a
sitemap, RSS and a deploy workflow. It then listed the placeholders the user
would have to replace — which is the tell: by the user's own accounting the
result was not a head start but a rewrite to supervise, and every later
correction had to be argued through files they never asked for.

Nothing in the persona was wrong for a repository. The two rules that decided
this turn were written for one:

- `Do what the user asked`, and
- `Never ask the user to choose. Pick the reading the repository supports … A
  question costs a turn and answers nothing the code could not.`

Inside a tree, that is right and the earlier evidence supports it. Faced with a
thing that does not exist yet, "the reading the repository supports" has no
referent, so the model picked a reading itself: it invented the site's
sections, its copy, its sample content and its visual direction. The
`ask_eval` (a currency the repository could not name) shows the mechanism
already worked; the rule simply never covered a brief whose missing answers are
the user's own material rather than the code's.

## Decision

1. **The coding persona names the class.** `A brief names a shape, not a spec:`
   — a message that says what a thing is for does not say which pages exist,
   what the copy says, which entries are in it, or how it looks; those are the
   user's facts, voice and taste, and a plausible invention is not an answer.
2. **The delivery is the shape, and it is countable.** One page, one layout,
   the build config, and the rest of the intended routes written as data — a
   list of `{ path, title, placeholder }` entries, not a directory of page
   components. Ten files is the ceiling; a second route is a line in that list,
   not a file. Placeholders say what belongs there (`此处放自我介绍`) and never a
   plausible sentence about a person who does not exist: an invented bio,
   resume, project or note costs the user more to delete than to write.
   A brief that is not a site takes the same shape: one script that runs end to
   end, the paths and columns it expects as constants at the top, `# TODO` where
   the user's own knowledge goes.
3. **Asking is triggered by where the answer lives, not by the size of the
   build.** The two to four decisions the model would otherwise have made go in
   one `keel_interact` call — the fork as its options with a `recommended` one,
   the rest in its prompt beside the value the model would pick — and the
   trigger is not "would I have to guess twice to keep building" but "is this
   answer only in the user's head". A thirty-line script that invents a column
   name costs the same as a site that invents a bio. The first measured
   pipeline run is why: the size test waved it through without asking anything.
4. **The reason given is cost.** Detail invented now is twenty files to read
   again and a diff to argue with; the same decision confirmed now is one line.
5. **The rule is scoped both ways.** It does not apply inside a repository that
   already decides (a bug, a refactor, a failing check), and the
   `Never ask the user to choose` bullet now says so: it holds where the tree or
   the message settles the answer, not where the answer is not in the code at
   all. `For every gap, keep existing behavior and continue` gains the same
   distinction — a decision the user owns is a checkpoint, settled once at the
   start, not a gap to guess through.

## Consequences

- A greenfield brief now costs one exchange before the build instead of a
  rewrite after it. The first delivery is smaller and the user's correction is
  an instruction rather than a diff review.
- A refused turn is possible in the other direction: a user who wanted the
  whole thing invented now has to answer two or three questions. That is the
  trade this ADR makes deliberately, and the `recommended` option keeps the
  answer to one click.
- The rule is guarded by `tests/rig_tools.rs`,
  `the_coding_rig_reads_a_greenfield_brief_as_a_shape`, which matches its three
  sentences: the wiring check, not the behaviour.
- **Measured, 2026-12-03**, with the desktop's own DeepSeek slot
  (`deepseek-flash` at `https://api.deepseek.com`, the key read from the app's
  `api-key:deepseek.keelson` keychain entry), the brief word for word into an
  empty directory:

  | Run | Persona | Calls | Files | Asked | Verdict |
  |---|---|---|---|---|---|
  | 1 | first wording | 29 | 22 | one `choice`, *after* the build | failed the 12-file ceiling (156.09 s) |
  | 2 | ceiling, routes as data, no invented facts | 10 | 9 | one `choice`, *before* the build | passed (119.19 s) |
  | 3 | same | 23 | 10 | one `choice`, *before* the build | passed (272.90 s) |

  Run 1 is why the rule carries a number. The first wording — "one real page or
  entry filled in, the rest as placeholders" — was read as licence to build
  four routes, two data files of invented entries and a second sample note, and
  the question arrived after the site was finished. The ceiling, the "a second
  route is a line in that list, not a file" sentence and the ban on invented
  personal facts moved runs 2 and 3 onto the shape: one page, a `routes.ts`
  list, placeholders, and the decision put in front of the user first.
- **Measured on a second shape, 2026-12-03.** `tests/greenfield_eval.rs` gained
  `a_pipeline_brief_comes_back_as_a_shape`: the same empty directory and the
  same three counts, for the brief
  `我想弄个脚本，把我下载文件夹里的表格合到一张总表里，按月拆开，每周跑一次就行`.

  | Run | Persona | Calls | Files | Asked | Verdict |
  |---|---|---|---|---|---|
  | 4 | size-triggered ask, site-shaped delivery | 39 | 2 | nothing | failed: `merge_tables.py` with invented columns, no question |
  | 5 | ask triggered by where the answer lives | 29 | 3 | one `choice`, four decisions in its prompt | passed (119.01 s) |
  | 6 | same wording, site brief | 3 | 0 | two `choice` calls in one response | **turn died**: the runtime refuses a second interaction |
  | 7 | one `keel_interact` call, pipeline brief | 30 | 1 | one `choice`, *before* the build | failed the test's `>= 2` floor, not the persona |
  | 8 | same, site brief | 17 | 10 | one `choice`, *before* the build | passed (148.93 s) |
  | 9 | same, both briefs, `--test-threads=1` | 12 / 24 | 10 / 1 | one `choice` each, before the build | passed (285.25 s for the pair) |

  Run 4 is the point of testing a second shape: every count the rule carries —
  ten files, one page, the route list — was satisfied by a single script, and
  nothing was asked. The trigger had been written as a size ("before the second
  route", "would you have to guess twice"), and a script is never that big. Run
  5 fixed the wording; run 6 showed the side effect: several decisions pushed
  together invited two `keel_interact` calls in one response, which
  `crates/keel-runtime/src/driver.rs` (Keel) refuses after one retry — "model
  returned more than one interaction in one response" — and the turn ends
  there. Runs 7–9 are the current wording: one call, every question inside it,
  and the test's floor at one file, because for a script the script is the
  shape.
- That test is the one added here: `cargo test --test rig_tools` reports
  `5 passed; 0 failed`, and no provider is called.
- The state copy under `~/.keelson/profiles/prompts/coding.md` is a separate
  file that the install writes only when it is missing (ADR 0086), so the rule
  has to be copied there for a running desktop build to read it. It was copied
  on 2026-12-03, and `keelson rig show coding-live` run from
  `C:\Users\29066\Desktop` resolves that copy.
