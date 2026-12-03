#!/usr/bin/env python3
"""QLoRA fine-tune of a small model on the kernel's segment-memo task.

This is the cheapest of the three routes in README.md: teach a 0.6B-1.5B model
to write `SEGMENT_MEMO:` the way the connected provider writes it today, so the
seal-time call can run locally instead of at a frontier price.

It is deliberately narrow. The student sees

  [newest segment record]
  [segment N] goal: ...; result: ...; changes: ...

  [newest segment transcript]
  user: ...
  assistant: ...

and answers with one `SEGMENT_MEMO: ...` line. It does not rewrite the rolling
summary; `ProviderSummarizer` still does that (README.md, "接入点").

  python train_qlora.py --data pairs.jsonl --dry-run      # no torch needed
  python train_qlora.py --data pairs.jsonl --out out/memo --base Qwen/Qwen3-0.6B

Not run in this repository: the machine has torch 2.6.0+cpu and a 6 GB RTX 3060
Laptop. Install the CUDA build before training (README.md has the commands).
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

SYSTEM = (
    "You compress one finished segment of a long work session into a memo. "
    "Keep the exact file paths, identifiers, commands and error messages, the decisions and why, "
    "and anything the user required or rejected. Drop details that no longer matter. "
    "Answer with one line beginning `SEGMENT_MEMO: ` followed by at most 120 words. No preamble."
)

HEAD_CHARS = 4000
TAIL_CHARS = 1200


def render_record(segment: dict) -> str:
    """Mirror of `render_summary_record` in keel-runtime/src/driver.rs."""
    record = segment.get("record") or {}
    line = f"[segment {segment.get('id')}] goal: {record.get('goal', '')}; result: {record.get('result', '')}"
    changes = record.get("changes") or []
    if changes:
        line += "; changes: " + ", ".join(changes)
    if record.get("verified"):
        line += "; verified"
    pending = record.get("pending") or []
    if pending:
        line += "; pending: " + "; ".join(pending)
    return line


def clip(text: str) -> str:
    if len(text) <= HEAD_CHARS + TAIL_CHARS:
        return text
    return text[:HEAD_CHARS] + "\n...\n" + text[-TAIL_CHARS:]


def render_example(segment: dict, memo: str) -> dict[str, str]:
    """The prompt and the completion, in the shape the kernel uses."""
    entries = []
    for entry in segment.get("entries", []):
        role = str(entry.get("role", "")).lower()
        if role in ("user", "assistant"):
            entries.append(f"{role}: {clip(str(entry.get('content', '')))}\n")
    transcript = "\n".join(entries).strip()
    prompt = (
        "[previous summary]\n(none)\n\n"
        "[newest segment record]\n"
        f"{render_record(segment)}\n\n"
        "[newest segment transcript]\n"
        f"{transcript}\n"
    )
    return {"prompt": prompt, "completion": f"SEGMENT_MEMO: {memo}"}


def load_examples(pairs_path: Path, task: str) -> list[dict[str, str]]:
    """Rebuilds (prompt, completion) from the exported pairs.

    export_pairs.py keeps the rendered input and output; the structured record
    is not in the pair, so the record block is rebuilt from the pair's own
    fields, which are the ones the store kept.
    """
    examples = []
    for line in pairs_path.read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        pair = json.loads(line)
        if pair.get("task") != task:
            continue
        memo = pair["output"]
        if memo.startswith("SEGMENT_MEMO:"):
            memo = memo[len("SEGMENT_MEMO:") :].strip()
        prompt = (
            "[previous summary]\n(none)\n\n"
            "[newest segment record]\n"
            f"[segment {pair.get('segment')}] goal: {pair.get('topic', '')}"
            + ("; changes: " + ", ".join(pair["artifacts"]) if pair.get("artifacts") else "")
            + "\n\n"
            "[newest segment transcript]\n"
            f"{pair['input']}\n"
        )
        examples.append({"prompt": prompt, "completion": f"SEGMENT_MEMO: {memo}", "id": pair.get("id")})
    return examples


def encode(tokenizer, example: dict, max_length: int):
    """Tokens with the prompt masked out, so only the memo carries loss."""
    prompt_ids = tokenizer(example["prompt"], add_special_tokens=False)["input_ids"]
    reply_ids = tokenizer(example["completion"] + tokenizer.eos_token, add_special_tokens=False)["input_ids"]
    input_ids = (prompt_ids + reply_ids)[:max_length]
    labels = ([-100] * len(prompt_ids) + reply_ids)[:max_length]
    return {"input_ids": input_ids, "labels": labels, "attention_mask": [1] * len(input_ids)}


def main() -> int:
    parser = argparse.ArgumentParser(description="QLoRA on the segment-memo task")
    parser.add_argument("--data", required=True, help="pairs.jsonl from export_pairs.py")
    parser.add_argument("--task", default="segment_memo")
    parser.add_argument("--base", default="Qwen/Qwen3-0.6B", help="0.6B fits a 6 GB card; 1.5B needs --max-length 2048")
    parser.add_argument("--out", default="out/memo")
    parser.add_argument("--max-length", type=int, default=3072)
    parser.add_argument("--epochs", type=float, default=3.0)
    parser.add_argument("--lr", type=float, default=2e-4)
    parser.add_argument("--rank", type=int, default=16)
    parser.add_argument("--accum", type=int, default=8)
    parser.add_argument("--dry-run", action="store_true", help="render and report only, no torch")
    args = parser.parse_args()

    examples = load_examples(Path(args.data), args.task)
    if not examples:
        print(f"no {args.task} pairs in {args.data}", file=sys.stderr)
        return 1
    chars = sum(len(e["prompt"]) + len(e["completion"]) for e in examples)
    print(f"examples            {len(examples)}")
    print(f"characters          {chars}")
    print(f"longest prompt      {max(len(e['prompt']) for e in examples)}")

    if args.dry_run:
        first = examples[0]
        print("\n--- prompt (tail) ---")
        print(first["prompt"][-800:])
        print("--- completion ---")
        print(first["completion"])
        return 0

    import torch
    from peft import LoraConfig, get_peft_model, prepare_model_for_kbit_training
    from transformers import (
        AutoModelForCausalLM,
        AutoTokenizer,
        BitsAndBytesConfig,
        Trainer,
        TrainingArguments,
    )

    if not torch.cuda.is_available():
        print("no CUDA device; install the CUDA build of torch first", file=sys.stderr)
        return 2

    tokenizer = AutoTokenizer.from_pretrained(args.base, trust_remote_code=True)
    if tokenizer.pad_token is None:
        tokenizer.pad_token = tokenizer.eos_token

    encoded = [encode(tokenizer, example, args.max_length) for example in examples]
    kept = sum(1 for item in encoded if len(item["input_ids"]) > 64)
    print(f"examples kept       {kept}")

    quant = BitsAndBytesConfig(
        load_in_4bit=True,
        bnb_4bit_quant_type="nf4",
        bnb_4bit_compute_dtype=torch.bfloat16,
        bnb_4bit_use_double_quant=True,
    )
    model = AutoModelForCausalLM.from_pretrained(
        args.base, quantization_config=quant, device_map={"": 0}, trust_remote_code=True
    )
    model = prepare_model_for_kbit_training(model, use_gradient_checkpointing=True)
    model = get_peft_model(
        model,
        LoraConfig(
            r=args.rank,
            lora_alpha=args.rank * 2,
            lora_dropout=0.05,
            bias="none",
            task_type="CAUSAL_LM",
            target_modules=["q_proj", "k_proj", "v_proj", "o_proj", "gate_proj", "up_proj", "down_proj"],
        ),
    )
    model.print_trainable_parameters()

    def collate(batch):
        width = max(len(item["input_ids"]) for item in batch)
        pad = tokenizer.pad_token_id
        return {
            "input_ids": torch.tensor([item["input_ids"] + [pad] * (width - len(item["input_ids"])) for item in batch]),
            "labels": torch.tensor([item["labels"] + [-100] * (width - len(item["labels"])) for item in batch]),
            "attention_mask": torch.tensor([item["attention_mask"] + [0] * (width - len(item["attention_mask"])) for item in batch]),
        }

    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    trainer = Trainer(
        model=model,
        train_dataset=encoded,
        data_collator=collate,
        args=TrainingArguments(
            output_dir=str(out),
            per_device_train_batch_size=1,
            gradient_accumulation_steps=args.accum,
            num_train_epochs=args.epochs,
            learning_rate=args.lr,
            lr_scheduler_type="cosine",
            warmup_ratio=0.03,
            logging_steps=1,
            save_strategy="epoch",
            bf16=True,
            gradient_checkpointing=True,
            optim="paged_adamw_8bit",
            report_to=[],
        ),
    )
    trainer.train()
    trainer.save_model(str(out))
    tokenizer.save_pretrained(str(out))
    print(f"saved               {out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
