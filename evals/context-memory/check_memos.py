#!/usr/bin/env python3
"""Automatic check on any segment memo: did it keep what the prompt demands?

`SUMMARY_PROMPT` (keel-runtime/src/summarizer.rs) tells the model to keep exact
file paths, identifiers, commands, numbers and error messages. That makes most
of the memo's job measurable without a reader model: extract the exact strings
from the transcript, then count how many survive in the memo.

It is not a quality metric — a memo can keep every path and still be useless.
Use it as a floor: a trained student that scores far below the provider's own
memos has lost the details the harness relies on, before anyone reads it.

  python check_memos.py pairs.jsonl
  python check_memos.py pairs.jsonl --show 3

The reader-level evaluation (does a model answer better from this memo than
from that one) needs an API key and lives in README.md, not here.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

PATH_RE = re.compile(r"[A-Za-z0-9_][A-Za-z0-9_./\\-]{1,120}\.(?:md|rs|py|js|mjs|ts|svelte|json|jsonl|toml|html|css|txt|ya?ml|sh)")
BACKTICK_RE = re.compile(r"`([^`\n]{2,80})`")
NUMBER_RE = re.compile(r"(?<![\w.])\d[\d_]*(?:\.\d+)?(?![\w])")


def extract(text: str) -> dict[str, set[str]]:
    paths = {match.group(0).replace("\\", "/").lstrip("./") for match in PATH_RE.finditer(text)}
    # A path that is only a suffix of a longer one adds nothing; drop those so
    # one exact mention in the memo cannot count twice.
    paths = {p for p in paths if not any(p != other and other.endswith("/" + p) for other in paths)}
    idents = {
        match.group(1).strip()
        for match in BACKTICK_RE.finditer(text)
        # Mermaid and markdown fences put code pipes inside a span; they are
        # syntax, not names a memo has to keep.
        if "|" not in match.group(1) and len(match.group(1).strip()) <= 48
    }
    numbers = {match.group(0) for match in NUMBER_RE.finditer(text) if len(match.group(0)) >= 2}
    return {"path": paths, "ident": idents, "number": numbers}


def score(pair: dict) -> dict:
    want = extract(pair.get("input", ""))
    have_text = pair.get("output", "")
    have = extract(have_text)
    counts = {}
    for kind, wanted in want.items():
        if not wanted:
            continue
        kept = sum(1 for item in wanted if item in have_text or item in have[kind])
        counts[kind] = {"wanted": len(wanted), "kept": kept, "rate": kept / len(wanted)}
    # Anything the memo invented: identifiers and paths absent from the input.
    invented = sorted(
        item for kind in ("path", "ident") for item in (have[kind] - want[kind]) if len(item) > 3
    )
    return {"counts": counts, "invented": invented}


def main() -> int:
    parser = argparse.ArgumentParser(description="Memo retention check")
    parser.add_argument("pairs", help="JSONL written by export_pairs.py")
    parser.add_argument("--show", type=int, default=1, help="print this many per-example breakdowns")
    parser.add_argument("--task", default="segment_memo", help="only this task; '' for all")
    args = parser.parse_args()

    rows = []
    for line in Path(args.pairs).read_text(encoding="utf-8").splitlines():
        if line.strip():
            pair = json.loads(line)
            if not args.task or pair.get("task") == args.task:
                rows.append(pair)
    if not rows:
        print("no pairs", file=sys.stderr)
        return 1

    totals: dict[str, list[float]] = {}
    for pair in rows:
        result = score(pair)
        for kind, value in result["counts"].items():
            totals.setdefault(kind, []).append(value["rate"])

    print(f"pairs scored          {len(rows)}")
    for kind, rates in sorted(totals.items()):
        mean = sum(rates) / len(rates)
        print(f"  {kind:<8} kept {mean * 100:5.1f}%  (n={len(rates)})")

    for pair in rows[: max(0, args.show)]:
        result = score(pair)
        print(f"\n[{pair['id']}] {pair['task']} in={pair.get('tokens_in')} out={pair.get('tokens_out')}")
        for kind, value in sorted(result["counts"].items()):
            print(f"  {kind:<8} {value['kept']}/{value['wanted']}")
        if result["invented"]:
            print("  not in the transcript: " + ", ".join(result["invented"][:8]))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
