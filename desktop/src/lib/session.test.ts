import { describe, expect, it } from "vitest";
import type { SessionMeta, Turn } from "./protocol";
import { initialSession, reduce } from "./session";

function turn(seq: number, input = `in ${seq}`, answer = `out ${seq}`): Turn {
  return {
    seq,
    input,
    answer,
    thinking: "",
    state: "Done",
    error: null,
    durationMs: 1,
    usage: { inputTokens: 0, outputTokens: 0, cachedInputTokens: 0 },
    modelCalls: 0,
    verificationPassed: null,
    verification: null,
    tools: [],
  };
}

function meta(id: string, updatedAt: number, title = ""): SessionMeta {
  return {
    id,
    title,
    archived: false,
    rig: "coding",
    createdAt: updatedAt,
    updatedAt,
    turns: 0,
  };
}

describe("session reducer", () => {
  it("opens a session with turns sorted by sequence", () => {
    const state = reduce(initialSession(), {
      type: "session-opened",
      view: {
        rig: "coding",
        workspace: "/w",
        sessionId: "s",
        running: null,
        pending: null,
        sessions: [],
        projects: [],
        turns: [turn(3), turn(1), turn(2)],
        nextBefore: 1,
      },
    });

    expect(state.turns.map((item) => item.seq)).toEqual([1, 2, 3]);
    expect(state.nextBefore).toBe(1);
    expect(state.running).toBeNull();
  });

  it("streams deltas only into the matching running turn", () => {
    let state = reduce(initialSession(), {
      type: "turn-started",
      seq: 4,
      input: "hi",
    });
    state = reduce(state, { type: "text-delta", seq: 4, text: "hel" });
    state = reduce(state, { type: "text-delta", seq: 3, text: "stale" });
    state = reduce(state, { type: "text-delta", seq: 4, text: "lo" });

    expect(state.running?.text).toBe("hello");
  });

  it("streams thinking separately from the answer", () => {
    let state = reduce(initialSession(), {
      type: "turn-started",
      seq: 4,
      input: "hi",
    });
    state = reduce(state, { type: "thinking-delta", seq: 4, text: "检查" });
    state = reduce(state, { type: "thinking-delta", seq: 4, text: "文件" });
    state = reduce(state, { type: "text-delta", seq: 4, text: "答案" });

    expect(state.running?.thinking).toBe("检查文件");
    expect(state.running?.text).toBe("答案");
  });

  it("parks a call's commentary when that call goes on to use a tool", () => {
    let state = reduce(initialSession(), {
      type: "turn-started",
      seq: 1,
      input: "hi",
    });
    state = reduce(state, {
      type: "text-delta",
      seq: 1,
      text: "let me look",
    });
    state = reduce(state, {
      type: "tool-started",
      seq: 1,
      callId: 1,
      name: "read_file",
      args: "a",
    });

    expect(state.running?.text).toBe("");
    expect(state.running?.process).toEqual(["let me look"]);

    state = reduce(state, { type: "text-delta", seq: 1, text: "answer" });
    expect(state.running?.text).toBe("answer");
  });

  it("keeps live tool rows keyed by call id and ignores stale turns", () => {
    let state = reduce(initialSession(), {
      type: "turn-started",
      seq: 4,
      input: "hi",
    });
    state = reduce(state, {
      type: "tool-started",
      seq: 4,
      callId: 7,
      name: "read_file",
      args: "path=a",
    });
    state = reduce(state, {
      type: "tool-started",
      seq: 3,
      callId: 8,
      name: "stale",
      args: null,
    });
    state = reduce(state, {
      type: "tool-finished",
      seq: 4,
      callId: 7,
      name: "read_file",
      ok: true,
      durationMs: 3,
      error: null,
      output: "one",
    });

    expect(state.running?.tools).toHaveLength(1);
    expect(state.running?.tools[0]).toMatchObject({
      callId: 7,
      name: "read_file",
      args: "path=a",
      ok: true,
      output: "one",
    });
  });

  it("marks a call the kernel answered from an earlier one in the turn", () => {
    let state = reduce(initialSession(), {
      type: "turn-started",
      seq: 1,
      input: "hi",
    });
    state = reduce(state, {
      type: "tool-finished",
      seq: 1,
      callId: 2,
      name: "shell",
      ok: true,
      durationMs: 0,
      error: null,
      output: "same listing",
      reused: true,
    });

    expect(state.running?.tools[0].reused).toBe(true);

    // A turn stored before the field existed reads as not reused.
    state = reduce(state, {
      type: "tool-finished",
      seq: 1,
      callId: 3,
      name: "read_file",
      ok: true,
      durationMs: 3,
      error: null,
      output: "one",
    });
    expect(state.running?.tools[1].reused).toBe(false);
  });

  it("replaces the running turn when it finishes and ignores duplicates", () => {
    let state = reduce(initialSession(), {
      type: "turn-started",
      seq: 1,
      input: "hi",
    });
    state = reduce(state, { type: "text-delta", seq: 1, text: "partial" });
    state = reduce(state, { type: "turn-finished", turn: turn(1, "hi", "done") });
    state = reduce(state, { type: "turn-finished", turn: turn(1, "hi", "done") });

    expect(state.running).toBeNull();
    expect(state.turns).toHaveLength(1);
    expect(state.turns[0].answer).toBe("done");
  });

  it("prepends older pages without duplicates", () => {
    let state = reduce(initialSession(), {
      type: "session-opened",
      view: {
        rig: "r",
        workspace: "/w",
        sessionId: "s",
        running: null,
        pending: null,
        sessions: [],
        projects: [],
        turns: [turn(4), turn(5)],
        nextBefore: 4,
      },
    });
    state = reduce(state, {
      type: "turns-loaded",
      page: { turns: [turn(2), turn(3), turn(4)], nextBefore: 2 },
    });
    state = reduce(state, {
      type: "turns-loaded",
      page: { turns: [turn(1)], nextBefore: null },
    });

    expect(state.turns.map((item) => item.seq)).toEqual([1, 2, 3, 4, 5]);
    expect(state.nextBefore).toBeNull();
    expect(state.loadingOlder).toBe(false);
  });

  it("clears the running turn and records a backend failure", () => {
    let state = reduce(initialSession(), {
      type: "turn-started",
      seq: 7,
      input: "hi",
    });
    state = reduce(state, {
      type: "turn-failed",
      seq: 7,
      message: "provider down",
    });

    expect(state.running).toBeNull();
    expect(state.lastError).toBe("provider down");

    state = reduce(state, { type: "turn-started", seq: 8, input: "again" });
    expect(state.lastError).toBeNull();
  });

  it("keeps the message and the work of a turn that failed", () => {
    let state = reduce(initialSession(), {
      type: "turn-started",
      seq: 7,
      input: "修一下按钮",
    });
    state = reduce(state, {
      type: "tool-started",
      seq: 7,
      callId: 1,
      name: "shell",
      args: "cargo test",
    });
    state = reduce(state, {
      type: "tool-finished",
      seq: 7,
      callId: 1,
      name: "shell",
      ok: true,
      durationMs: 12,
      error: null,
      output: "ok",
    });
    state = reduce(state, {
      type: "turn-failed",
      seq: 7,
      message: "provider down",
    });

    // The question is still in the transcript, with what ran before it stopped.
    expect(state.turns.map((item) => item.input)).toEqual(["修一下按钮"]);
    expect(state.turns[0].error).toBe("provider down");
    expect(state.turns[0].state).toBe("Error");
    expect(state.turns[0].tools.map((tool) => tool.name)).toEqual(["shell"]);
    expect(state.running).toBeNull();
  });

  it("does not turn another conversation's failure into a turn", () => {
    let state = reduce(initialSession(), {
      type: "turn-started",
      seq: 4,
      input: "still running",
    });

    state = reduce(state, { type: "turn-failed", seq: 9, message: "elsewhere" });

    expect(state.turns).toHaveLength(0);
    expect(state.running?.seq).toBe(4);
  });

  it("keeps one pending interaction and resolves it by id", () => {
    const interaction = {
      id: "i-1",
      kind: "permission_approval",
      prompt: "Allow?",
      options: [{ id: "allow_once", label: "Allow once" }],
    };
    let state = reduce(initialSession(), {
      type: "interaction-requested",
      interaction,
    });
    expect(state.pendingInteraction?.id).toBe("i-1");

    state = reduce(state, { type: "interaction-resolved", id: "other" });
    expect(state.pendingInteraction?.id).toBe("i-1");

    state = reduce(state, { type: "interaction-resolved", id: "i-1" });
    expect(state.pendingInteraction).toBeNull();
  });

  it("draws a card only in the conversation that asked for it", () => {
    // The card names the conversation whose turn is waiting; a conversation
    // that did not ask must drop the event, or a switch carries the question
    // along to wherever the user went.
    const interaction = {
      id: "i-9",
      sessionId: "s-a",
      kind: "clarify",
      prompt: "Which one?",
      options: [{ id: "one", label: "One" }],
    };
    const asked = reduce(
      { ...initialSession(), sessionId: "s-a" },
      { type: "interaction-requested", interaction },
    );
    expect(asked.pendingInteraction?.id).toBe("i-9");

    const elsewhere = reduce(
      { ...initialSession(), sessionId: "s-b" },
      { type: "interaction-requested", interaction },
    );
    expect(elsewhere.pendingInteraction).toBeNull();
  });

  it("clears a pending interaction when the turn ends", () => {
    const interaction = {
      id: "i-2",
      kind: "clarify",
      prompt: "Which one?",
      options: [{ id: "one", label: "One" }],
    };
    let state = reduce(initialSession(), {
      type: "interaction-requested",
      interaction,
    });
    state = reduce(state, { type: "turn-finished", turn: turn(1) });
    expect(state.pendingInteraction).toBeNull();

    state = reduce(state, { type: "interaction-requested", interaction });
    state = reduce(state, { type: "turn-failed", seq: 2, message: "gone" });
    expect(state.pendingInteraction).toBeNull();
  });

  it("reopens onto a running turn with the answer it had already shown", () => {
    // A card rebuilt from a view used to start empty, so the text that streamed
    // before the window came back was replaced by whatever arrived after it
    // (ADR 0083).
    const state = reduce(initialSession(), {
      type: "session-opened",
      view: {
        rig: "r",
        workspace: "/w",
        sessionId: "s",
        running: { seq: 4, input: "go on", partial: "The sweep " },
        pending: null,
        sessions: [],
        projects: [],
        turns: [],
        nextBefore: null,
      },
    });

    expect(state.running?.seq).toBe(4);
    expect(state.running?.text).toBe("The sweep ");
  });

  it("keeps the text the store holds over a view's older tail", () => {
    // ADR 0080 outranks the partial: what the window already relayed is newer
    // than the tail the host wrote to disk half a second ago.
    let state = reduce(initialSession(), {
      type: "session-opened",
      view: {
        rig: "r",
        workspace: "/w",
        sessionId: "s",
        running: { seq: 4, input: "go on", partial: "The sweep " },
        pending: null,
        sessions: [],
        projects: [],
        turns: [],
        nextBefore: null,
      },
    });
    state = reduce(state, { type: "text-delta", seq: 4, text: "and the sidecars" });

    state = reduce(state, {
      type: "session-opened",
      view: {
        rig: "r",
        workspace: "/w",
        sessionId: "s",
        running: { seq: 4, input: "go on", partial: "The sweep " },
        pending: null,
        sessions: [],
        projects: [],
        turns: [],
        nextBefore: null,
      },
    });

    expect(state.running?.text).toBe("The sweep and the sidecars");
  });

  it("carries the answer into the card a restart offers", () => {
    const state = reduce(initialSession(), {
      type: "session-opened",
      view: {
        rig: "r",
        workspace: "/w",
        sessionId: "s",
        running: null,
        pending: { seq: 4, input: "go on", startedAt: 1, partial: "The sweep " },
        sessions: [],
        projects: [],
        turns: [],
        nextBefore: null,
      },
    });

    expect(state.running).toBeNull();
    expect(state.pending?.partial).toBe("The sweep ");
  });

  it("does not resurrect a persisted turn from a late start", () => {
    let state = reduce(initialSession(), {
      type: "session-opened",
      view: {
        rig: "r",
        workspace: "/w",
        sessionId: "s",
        running: null,
        pending: null,
        sessions: [],
        projects: [],
        turns: [turn(1)],
        nextBefore: null,
      },
    });
    state = reduce(state, { type: "turn-started", seq: 1, input: "late" });

    expect(state.running).toBeNull();
    expect(state.turns).toHaveLength(1);
  });

  it("opens a project's conversations newest first", () => {
    const state = reduce(initialSession(), {
      type: "session-opened",
      view: {
        rig: "r",
        workspace: "/w",
        sessionId: "a",
        running: null,
        pending: null,
        sessions: [meta("a", 1), meta("b", 2)],
        projects: [{ path: "/w", name: "w", openedAt: 1 }],
        turns: [],
        nextBefore: null,
      },
    });

    expect(state.sessions.map((item) => item.id)).toEqual(["b", "a"]);
    expect(state.projects.map((item) => item.name)).toEqual(["w"]);
  });

  it("adds a conversation the list did not have yet", () => {
    // A new conversation is named the moment its first message is sent, so its
    // row arrives before any turn exists. The list has to take it, not wait for
    // a reload of the whole page.
    let state = reduce(initialSession(), {
      type: "session-opened",
      view: {
        rig: "r",
        workspace: "/w",
        sessionId: "old",
        running: null,
        pending: null,
        sessions: [meta("old", 1, "yesterday")],
        projects: [],
        turns: [],
        nextBefore: null,
      },
    });

    state = reduce(state, {
      type: "session-updated",
      meta: meta("fresh", 9, "刚发出去的话"),
    });

    expect(state.sessions.map((item) => item.id)).toEqual(["fresh", "old"]);
    expect(state.sessions[0].turns).toBe(0);
  });

  it("moves an updated conversation to the front with its new title", () => {
    let state = reduce(initialSession(), {
      type: "session-opened",
      view: {
        rig: "r",
        workspace: "/w",
        sessionId: "a",
        running: null,
        pending: null,
        sessions: [meta("a", 1), meta("b", 2)],
        projects: [],
        turns: [],
        nextBefore: null,
      },
    });

    state = reduce(state, {
      type: "session-updated",
      meta: meta("a", 3, "first question"),
    });

    expect(state.sessions.map((item) => item.id)).toEqual(["a", "b"]);
    expect(state.sessions[0].title).toBe("first question");
  });

  it("keeps the verification result on a finished turn", () => {
    let state = reduce(initialSession(), {
      type: "turn-started",
      seq: 1,
      input: "fix it",
    });
    state = reduce(state, {
      type: "turn-finished",
      turn: { ...turn(1, "fix it"), verificationPassed: true },
    });

    expect(state.turns[0].verificationPassed).toBe(true);
  });

  it("carries the verification evidence on a failed turn", () => {
    let state = reduce(initialSession(), {
      type: "turn-started",
      seq: 1,
      input: "fix it",
    });
    state = reduce(state, {
      type: "turn-finished",
      turn: {
        ...turn(1, "fix it"),
        verificationPassed: false,
        verification: {
          passed: false,
          evidence: [
            {
              itemId: "workspace-tests",
              verifier: "test",
              outcome: "failed",
              detail: "FAILED (failures=1)",
            },
          ],
        },
      },
    });

    expect(state.turns[0].verification?.evidence[0].detail).toContain("FAILED");
  });

  it("carries the archived flag through a row update", () => {
    let state = reduce(initialSession(), {
      type: "session-opened",
      view: {
        rig: "r",
        workspace: "/w",
        sessionId: "a",
        running: null,
        pending: null,
        sessions: [meta("a", 1)],
        projects: [],
        turns: [],
        nextBefore: null,
      },
    });

    state = reduce(state, {
      type: "session-updated",
      meta: { ...meta("a", 2, "renamed"), archived: true },
    });

    expect(state.sessions[0].archived).toBe(true);
    expect(state.sessions[0].title).toBe("renamed");
  });

  it("replaces the conversation list without touching the transcript", () => {
    let state = reduce(initialSession(), {
      type: "session-opened",
      view: {
        rig: "r",
        workspace: "/w",
        sessionId: "a",
        running: null,
        pending: null,
        sessions: [meta("a", 1)],
        projects: [],
        turns: [turn(1)],
        nextBefore: null,
      },
    });

    state = reduce(state, {
      type: "sessions-loaded",
      sessions: [meta("b", 5), meta("a", 1)],
    });

    expect(state.sessions.map((item) => item.id)).toEqual(["b", "a"]);
    expect(state.turns).toHaveLength(1);
  });

  it("accumulates model usage on the running turn", () => {
    let state = reduce(initialSession(), {
      type: "turn-started",
      seq: 3,
      input: "hi",
    });
    state = reduce(state, {
      type: "model-finished",
      seq: 3,
      inputTokens: 100,
      outputTokens: 10,
      cachedInputTokens: 90,
    });
    state = reduce(state, {
      type: "model-finished",
      seq: 3,
      inputTokens: 200,
      outputTokens: 20,
      cachedInputTokens: 190,
    });

    expect(state.running?.modelCalls).toBe(2);
    expect(state.running?.usage).toEqual({
      inputTokens: 300,
      outputTokens: 30,
      cachedInputTokens: 280,
    });

    const stale = reduce(state, {
      type: "model-finished",
      seq: 2,
      inputTokens: 1,
      outputTokens: 1,
      cachedInputTokens: 0,
    });
    expect(stale.running?.usage.inputTokens).toBe(300);
  });

  it("takes a background row's runtime from the engine poll", () => {
    let state = reduce(initialSession(), {
      type: "background-started",
      id: "bg-1",
      program: "npm",
    });
    expect(state.background[0].durationMs).toBe(0);

    state = reduce(state, {
      type: "background-synced",
      tasks: [
        {
          id: "bg-1",
          program: "npm",
          command: "npm run dev",
          ok: null,
          durationMs: 4000,
          stopped: false,
          outputPath: "/out",
        },
      ],
    });
    state = reduce(state, {
      type: "background-synced",
      tasks: [
        {
          id: "bg-1",
          program: "npm",
          command: "npm run dev",
          ok: null,
          durationMs: 8000,
          stopped: false,
          outputPath: "/out",
        },
      ],
    });

    expect(state.background[0].durationMs).toBe(8000);
  });

  it("shows the command a row runs and ignores a poll that repeats it", () => {
    const task = {
      id: "bg-1",
      program: "sh",
      command: "sh -c npm run build",
      ok: false,
      stopped: false,
      durationMs: 2400,
      outputPath: "/out/bg-1.log",
    };
    const state = reduce(initialSession(), {
      type: "background-synced",
      tasks: [task],
    });
    expect(state.background[0].command).toBe("sh -c npm run build");

    // A dispatch replaces the store's value, so an idle poll that reports what
    // is already on screen would wake every view once a second.
    const repeated = reduce(state, {
      type: "background-synced",
      tasks: [{ ...task }],
    });
    expect(repeated).toBe(state);
  });

  // The reconcile of background rows runs in an effect that reads the store,
  // and it dispatches. Those two facts are safe together only because the
  // guard is the epoch: a poll that moves a running row's clock replaces the
  // state (so the effect re-runs) without opening a conversation (so the
  // guard holds). A `background-synced` that bumped the epoch would turn the
  // poll into a loop — measured in WebKit before the guard existed: 2001 host
  // calls in 1.09 s and the renderer at 117%.
  it("moves a running row's clock without opening a new conversation", () => {
    const task = {
      id: "bg-1",
      program: "npm",
      command: "npm run dev",
      ok: null,
      stopped: false,
      durationMs: 1000,
      outputPath: "/out/bg-1.log",
    };
    const state = reduce(initialSession(), {
      type: "background-synced",
      tasks: [task],
    });
    const ticked = reduce(state, {
      type: "background-synced",
      tasks: [{ ...task, durationMs: 2000 }],
    });

    expect(ticked).not.toBe(state);
    expect(ticked.background[0].durationMs).toBe(2000);
    expect(ticked.epoch).toBe(state.epoch);

    // The one action that does open a conversation: the reconcile has to run
    // again because a task started before a switch is never replayed.
    const reopened = reduce(ticked, {
      type: "session-opened",
      view: {
        rig: "coding",
        workspace: "/tmp",
        sessionId: "s-2",
        sessions: [],
        projects: [],
        turns: [],
        running: null,
        pending: null,
        nextBefore: null,
      },
    });
    expect(reopened.epoch).toBe(state.epoch + 1);
  });

  it("keeps the answer that streamed while the view was away", () => {
    let state = reduce(initialSession(), {
      type: "session-opened",
      view: {
        rig: "r",
        workspace: "/w",
        sessionId: "s",
        running: { seq: 2, input: "do the thing" },
        pending: null,
        sessions: [],
        projects: [],
        turns: [turn(1)],
        nextBefore: null,
      },
    });
    state = reduce(state, {
      type: "tool-started",
      seq: 2,
      callId: 7,
      name: "shell",
      args: "ls",
    });
    state = reduce(state, { type: "text-delta", seq: 2, text: "half an ans" });

    // Switching away and back re-reads the same conversation. The view carries
    // the question and the sequence, not the text: rebuilding the card from it
    // threw away everything that had streamed (ADR 0080).
    const reopened = reduce(state, {
      type: "session-opened",
      view: {
        rig: "r",
        workspace: "/w",
        sessionId: "s",
        running: { seq: 2, input: "do the thing" },
        pending: null,
        sessions: [],
        projects: [],
        turns: [turn(1)],
        nextBefore: null,
      },
    });

    expect(reopened.running?.text).toBe("half an ans");
    expect(reopened.running?.tools.map((tool) => tool.name)).toEqual([
      "shell",
    ]);
    expect(reopened.running?.seq).toBe(2);
  });

  it("drops the live card when the engine reports no running turn", () => {
    let state = reduce(initialSession(), {
      type: "turn-started",
      seq: 1,
      input: "hi",
    });
    state = reduce(state, { type: "text-delta", seq: 1, text: "part" });

    const reopened = reduce(state, {
      type: "session-opened",
      view: {
        rig: "r",
        workspace: "/w",
        sessionId: "s",
        running: null,
        pending: null,
        sessions: [],
        projects: [],
        turns: [turn(1)],
        nextBefore: null,
      },
    });

    expect(reopened.running).toBeNull();
    expect(reopened.turns.map((item) => item.seq)).toEqual([1]);
  });

  it("offers an unanswered question until a turn is started for it", () => {
    const note = { seq: 3, input: "sweep the sidecars", startedAt: 1 };
    let state = reduce(initialSession(), {
      type: "session-opened",
      view: {
        rig: "r",
        workspace: "/w",
        sessionId: "s",
        running: null,
        pending: note,
        sessions: [],
        projects: [],
        turns: [turn(1), turn(2)],
        nextBefore: null,
      },
    });

    expect(state.pending).toEqual(note);

    // Asking again writes the note anew; the card must not sit beside the live
    // turn it belongs to.
    state = reduce(state, { type: "turn-started", seq: 3, input: note.input });
    expect(state.pending).toBeNull();
  });
});
