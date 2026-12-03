#!/usr/bin/env python3
"""Export compression pairs from a Keelson session store.

The store keeps two files per session: `<id>.snapshot.json` (the memo, facts and
counters) and `<id>.segments/` (one JSON file per segment, plus a manifest).
Every sealed segment carries the memo a model wrote for it (`record.memo`, see
`Session::set_segment_memo` and `split_segment_memo`), plus the transcript it
was written from (`segment.entries`). That pair is supervision for the one part
of the context pipeline a model actually does; everything else in the pipeline
is deterministic:

  deterministic (no training data in it)
    ContextGovernor pressure levels      keel-runtime/src/governor.rs
    segment sealing on topic change      Session::seal_reason
    record fields goal/result/changes    build_record (heuristics + artifacts)
    fact extraction                      extract_facts
    recall scoring (IDF, no embeddings)  Session::recall

  model-written (this script exports it)
    "SEGMENT_MEMO: <120 words>" + rolling summary
                                         ProviderSummarizer::summarize

Two task shapes are written:

  segment_memo    transcript of one sealed segment -> "SEGMENT_MEMO: ..."
                  one example per sealed segment; the input is the exact text
                  `transcript_text` renders (secrets redacted, 1000 head /
                  500 tail characters per message).

  session_summary all covered segments -> the session's final summary text
                  one example per session. The live call was incremental (old
                  summary + newest segment), so this is an approximation: it
                  asks for the same text from the full material. Use it as
                  extra data, never as the main signal.

Usage:
  python export_pairs.py                       # report only
  python export_pairs.py --output pairs.jsonl  # report + write
  python export_pairs.py --state ~/.keelson/state
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

HEAD_CHARS = 1000
TAIL_CHARS = 500
MEMO_MARKER = "SEGMENT_MEMO:"

# A short list of shapes that must not reach a training set. The kernel redacts
# the same ones; keep both ends honest rather than trusting one filter.
SECRET_PATTERNS = [
    re.compile(r"sk-[A-Za-z0-9_\-]{16,}"),
    re.compile(r"(?i)\b(api[_-]?key|token|secret|password)\b\s*[:=]\s*\S{8,}"),
    re.compile(r"eyJ[A-Za-z0-9_\-]{10,}\.[A-Za-z0-9_\-]{10,}\.[A-Za-z0-9_\-]{10,}"),
]


def redact(text: str) -> str:
    for pattern in SECRET_PATTERNS:
        text = pattern.sub("[redacted]", text)
    return text


def clip_message(content: str) -> str:
    """Mirror of `clip_message` in keel-runtime/src/summarizer.rs."""
    if len(content) <= HEAD_CHARS + TAIL_CHARS + 1:
        return content
    return content[:HEAD_CHARS] + "\n...\n" + content[-TAIL_CHARS:]


def estimate_tokens(text: str) -> int:
    """Mirror of `estimate_tokens` in keel-core/src/context.rs."""
    ascii_chars = cjk = other = 0
    for character in text:
        if character.isascii():
            ascii_chars += 1
        elif "\u3400" <= character <= "\u4dbf" or "\u4e00" <= character <= "\u9fff" or "\uf900" <= character <= "\ufaff" or "\u3040" <= character <= "\u30ff" or "\uac00" <= character <= "\ud7af":
            cjk += 1
        else:
            other += 1
    return (ascii_chars + 3) // 4 + cjk + (other + 1) // 2


def transcript(entries: list[dict]) -> str:
    """Mirror of `transcript_text`: user/assistant only, redacted, clipped."""
    parts = []
    for entry in entries:
        role = str(entry.get("role", "")).lower()
        if role not in ("user", "assistant"):
            continue
        parts.append(f"{role}: {redact(clip_message(str(entry.get('content', ''))))}\n")
    return "\n".join(parts).strip()


def memo_of(record: dict) -> str:
    memo = record.get("memo")
    return memo.strip() if isinstance(memo, str) else ""


def segment_pairs(snapshot: dict, session: str) -> list[dict]:
    pairList = []
    for segment in snapshot.get("segments", []):
        record = segment.get("record")
        if not isinstance(record, dict):
            continue
        memo = memo_of(record)
        if not memo:
            continue
        body = transcript(segment.get("entries", []))
        if not body:
            continue
        pairList.append(
            {
                "id": f"{session}-s{segment.get('id')}",
                "task": "segment_memo",
                "session": session,
                "segment": segment.get("id"),
                "input": body,
                "output": f"{MEMO_MARKER} {memo}",
                "tokens_in": estimate_tokens(body),
                "tokens_out": estimate_tokens(memo),
                "topic": segment.get("topic", ""),
                "artifacts": segment.get("artifacts", []),
            }
        )
    return pairList


def summary_pair(snapshot: dict, session: str) -> dict | None:
    summary = snapshot.get("summary")
    if not isinstance(summary, dict):
        return None
    text = summary.get("text", "")
    covers = summary.get("covers", [])
    if not isinstance(text, str) or len(text.strip()) < 64 or not covers:
        return None
    covered = [s for s in snapshot.get("segments", []) if s.get("id") in set(covers)]
    if not covered:
        return None
    parts = []
    for segment in covered:
        body = transcript(segment.get("entries", []))
        if body:
            parts.append(f"[segment {segment.get('id')}]\n{body}")
    if not parts:
        return None
    body = "\n\n".join(parts)
    return {
        "id": f"{session}-summary",
        "task": "session_summary",
        "session": session,
        "segment": None,
        "input": body,
        "output": text.strip(),
        "tokens_in": estimate_tokens(body),
        "tokens_out": estimate_tokens(text),
        "topic": "",
        "artifacts": [],
    }


def load(path: Path) -> dict | None:
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        print(f"skip {path.name}: {error}", file=sys.stderr)
        return None


def load_segments(state_path: Path) -> list[dict]:
    """Reads the segment files beside a state file.

    `EngineStore::save_segments` moves the segments out of the snapshot into a
    directory whose name replaces the state path's extension, so the snapshot's
    own `segments` array is empty on a store written by this build.
    """
    directory = Path(str(state_path)[: -len(".json")] + ".segments")
    if not directory.is_dir():
        # Older stores wrote the segments beside `<id>.json` instead of
        # `<id>.snapshot.json`; accept either layout.
        directory = Path(str(state_path).replace(".snapshot.json", ".segments"))
    if not directory.is_dir():
        return []
    segments = []
    for path in sorted(directory.glob("*.json")):
        if path.name == "manifest.json":
            continue
        segment = load(path)
        if isinstance(segment, dict):
            segments.append(segment)
    return segments


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--state", default=str(Path.home() / ".keelson"), help="Keelson state directory")
    parser.add_argument("--output", default="", help="write JSONL here; omit for a report only")
    parser.add_argument("--min-memo-chars", type=int, default=40, help="drop memos shorter than this")
    parser.add_argument("--max-tokens-in", type=int, default=6000, help="drop examples longer than this; a 6 GB card cannot train on them")
    args = parser.parse_args()

    sessions_dir = Path(args.state) / "sessions"
    if not sessions_dir.is_dir():
        print(f"no session store at {sessions_dir}", file=sys.stderr)
        return 1

    snapshots = sorted(sessions_dir.rglob("*.snapshot.json"))
    pairs: list[dict] = []
    seen: set[str] = set()
    sessions_with_data = 0
    segment_files = 0
    for path in snapshots:
        snapshot = load(path)
        if not snapshot:
            continue
        segments = load_segments(path)
        segment_files += len(segments)
        if segments:
            snapshot["segments"] = segments
        session = path.parent.name
        got = segment_pairs(snapshot, session)
        summary = summary_pair(snapshot, session)
        if summary:
            got.append(summary)
        got = [
            pair
            for pair in got
            if pair["tokens_in"] <= args.max_tokens_in
            and pair["tokens_out"] >= (args.min_memo_chars if pair["task"] == "segment_memo" else 64)
            and pair["id"] not in seen
        ]
        if got:
            sessions_with_data += 1
        for pair in got:
            seen.add(pair["id"])
        pairs.extend(got)

    by_task: dict[str, int] = {}
    for pair in pairs:
        by_task[pair["task"]] = by_task.get(pair["task"], 0) + 1
    tokens_in = sum(p["tokens_in"] for p in pairs)
    tokens_out = sum(p["tokens_out"] for p in pairs)

    print(f"snapshots scanned     {len(snapshots)}")
    print(f"segment files read    {segment_files}")
    print(f"sessions with pairs   {sessions_with_data}")
    print(f"pairs                 {len(pairs)}")
    for task, count in sorted(by_task.items()):
        print(f"  {task:<20}{count}")
    print(f"input tokens          {tokens_in}")
    print(f"output tokens         {tokens_out}")
    if pairs:
        print(f"median input tokens   {sorted(p['tokens_in'] for p in pairs)[len(pairs) // 2]}")
        print(f"largest input tokens  {max(p['tokens_in'] for p in pairs)}")

    if args.output:
        out = Path(args.output)
        out.parent.mkdir(parents=True, exist_ok=True)
        with out.open("w", encoding="utf-8") as handle:
            for pair in pairs:
                handle.write(json.dumps(pair, ensure_ascii=False) + "\n")
        print(f"written               {out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
