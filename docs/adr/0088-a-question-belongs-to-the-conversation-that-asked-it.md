# 0088 — A question belongs to the conversation that asked it

## Context

The window offered a card when a turn needed a decision. Five things were wrong
with it, and all five came from the same place: the card was app state rather
than conversation state, and the answer path had no way to say "I did not hear
you".

1. **The card appeared in another conversation.** `DesktopInteractions::request`
   emitted `EV_INTERACTION_REQUESTED` with a payload that named no conversation,
   and the frontend routes every event by `sessionId` — an untagged event is
   dispatched to `focus`, whatever is on screen.
2. **Switching carried the card along.** `pending_interaction` answered from a
   registry shared by all conversations (`values().next()`), and every open
   restored whatever it found into the conversation being opened. A question
   asked in A was drawn in B.
3. **There was no way to stop the turn from the card.** The only control that
   was not an option was "skip this question", which sends `Deferred` and lets
   the turn continue. `cancel_turn` existed and the composer used it; the card
   did not.
4. **A question with nothing to click was invisible.** A non-permission request
   whose `options` were empty returned `Deferred` before a card was written, and
   no command could produce `InteractionResponse::Freeform` — so "要不要我填一个
   key" was answered "no answer" on the user's behalf, on the spot.
5. **The answer was not the one given.** Three separate causes: an answer for an
   id that no longer existed returned `Ok(())`, so the window cleared the card
   while the turn had already moved on; and the rigs set no `[interaction]`
   section, so `keel-policy`'s default applied — 300 s, `defer_and_continue`,
   which continues the turn five minutes after a question was asked, with the
   card still on screen.

## Decision

1. **The port is per conversation.** `SessionPort` wraps the shared registry and
   carries the session id; `Engine::open` gets one per open. `Pending` records
   the session, and both `EV_INTERACTION_REQUESTED` and
   `EV_INTERACTION_RESOLVED` name it, so the existing routing seam sends the
   card to the conversation that asked and to no other.
2. **A restore asks for one conversation.** `current(session)` filters, and
   `pending_interaction` takes the session id the window names. The reducer also
   drops a card whose `sessionId` is not its own: routing is the first check, and
   this one covers a restore that lands after a switch.
3. **The user's own words are an answer.** `reply_interaction` sends
   `InteractionResponse::Freeform`, which the driver already hands to the model.
   The card shows the input for every non-permission kind, and a request with no
   options is no longer deferred unseen — the card is the only way in, so it is
   drawn with just the prompt and that input.
4. **The card can stop the turn.** Its cancel button calls the same
   `cancel_turn` the composer uses. Persistence needed no change: the engine
   writes the turn whether `run` returns or is cancelled, and the stored row
   says the turn was cancelled.
5. **An answer for a closed question is an error.** `respond`, `reply` and
   `dismiss` return `Err` when the id is gone, and `respond` refuses an option
   the question never offered. The window drops a card it could not answer and
   shows why, instead of a card that answers nothing.
6. **A question waits.** `profiles/live-base.toml` now sets
   `[interaction] on_timeout = "block"` and `max_per_turn = 16`. `block` is the
   kernel's own "wait for the host" mode: `keel-runtime/src/interaction.rs`
   selects on the cancel token only, with no deadline, so the only ways out are
   the card's buttons. Raising `max_per_turn` matters once questions are real:
   the kernel fails a whole turn with "interaction budget exceeded" past that
   count, and four was a ceiling a live session reaches.

## Consequences

- A turn that asks waits, including while the window is on another conversation.
  The card is there when the user comes back; switching neither closes it nor
  copies it.
- Cancelling from the card is the composer's cancel: the turn ends, what it
  already wrote stays in the conversation document, and the history shows a
  cancelled turn rather than losing it.
- Skip still exists and still means "continue without an answer"; it is now next
  to a control that ends the turn, and the two say which is which.
- `desktop/src/lib/session.test.ts` covers the foreign-session drop; the rig
  contract tests load the shipped profile, so the `[interaction]` block is
  parsed by the kernel's own loader. Nothing here exercises a real window: the
  card was not seen on screen, and a question asked from a live turn is still
  the only proof of the round trip.
- Left alone, and still open: `keel-runtime/src/driver.rs:1633` takes the last
  pending interaction of a response with `pop()` and drops the others without a
  word. A model that asks twice in one response has the second question
  answered by nobody. Fixing that is a driver change — asking the queue in
  order, with the step machine told once per ask — and it belongs in Keel, not
  here.
