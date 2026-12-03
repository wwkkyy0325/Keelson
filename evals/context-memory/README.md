# 把上下文管理训进模型里：能不能，怎么试

这份文档回答一个问题：Keel / Keelson 现在这套“用户不用管上下文”的做法，能不能变成模型自身的能力；如果能，用什么办法训练、要多少代价、怎么判断成了没有。

结论先放在最前面：**能训的部分只有一处，而且不是“让模型变成长上下文”。** 剩下 90% 的东西在代码里是确定性的，本来就没有模型，也没有可训的东西。

---

## 0. 先分清两件被混在一起的事

**第一件：用户不用手动管理上下文。** 这一条在你的产品里已经成立，功劳在宿主和内核，不在模型。具体是这几段：

| 机制 | 位置 | 谁在做 |
|---|---|---|
| 上下文分片按优先级拼装（system / task / memory / history / latest） | `keel-core/src/context.rs`（`ContextStage`、`Fragment`、`ContextSnapshot`） | 代码 |
| 压力表：green/amber/orange/red，逐级把原文比例从 0.8 压到 0.2 | `keel-runtime/src/governor.rs`（`PressureLevel::detail_share`） | 代码 |
| 话题变了就封段 | `keel-core/src/session.rs:743`（`seal_reason`） | 代码 |
| 封段后生成结构化记录，字段不齐就拒绝压缩 | `keel-core/src/session.rs:1769`（`build_record`） | 代码 |
| 词法召回（IDF 加权，没有向量库） | `keel-core/src/session.rs:1168`（`recall`） | 代码 |
| 事实析出与提升 | `keel-core/src/session.rs`（`extract_facts` / `apply_facts`） | 代码 |
| 滚动摘要 + 每段一句 memo | `keel-runtime/src/summarizer.rs:32`（`SUMMARY_PROMPT`）、`:87`（`Summarizer` trait） | **模型** |

所以“模型自己管上下文”如果要实现，只有一格可以下手：最后那一行。

**第二件：模型自己有无限记忆。** 这是另一回事，属于架构问题，不是微调问题。见 §2。

---

## 1. 为什么微调改变不了窗口大小

一个 decoder-only 模型能看多长，由位置编码和 KV cache 决定，不由权重里的“习惯”决定。微调能做的是改变**它写出什么**，不能改变**它能装下什么**。历史超过窗口时，必须有人驱逐或压缩——现在做这件事的是 `governor.rs` 和 `session.rs`。你在提示词里教它“记得前面”，它仍然只看得到投影进窗口的那部分。

真正能改变容量的三条路，都不是 SFT：

- **循环/压缩记忆**：把前一段的隐状态带进下一段（Transformer-XL、Compressive Transformer、Recurrent Memory Transformer）。要改结构 + 预训练。
- **外部检索记忆**：把历史放进可寻址存储，模型学会“查”（Memorizing Transformers 这条线）。本质上还是 RAG，你的 `recall` 已经是它的确定性版本。
- **把状态压进少量位置或权重**：gist token、ICAE 这类软提示压缩，或 test-time training / memory layers 这类可写参数。

这三条的共同点：需要**预训练**，不是拿现成权重加 LoRA 就能得到。以你这台机器（RTX 3060 Laptop，6 GB 显存）来说，只够在 1 亿参数以下、几亿 token 的规模上把**机制**跑通——能看到“状态确实被带过去了”，但产出的模型干不了真实工作。

一句话：**“不需要上下文的模型”今天不是一个训练任务，是一个研究项目。**

---

## 2. 三条能真做的路线

按性价比排序，第一条是你现在就该试的。

### A. 把压缩器蒸馏成小模型（推荐先做这个）

**目标**：把一个 0.6B–1.5B 的模型训到能在本地写出和现在同水平的 `SEGMENT_MEMO`，替代每到第三次封段就要发一次的前沿模型调用。

为什么这条可行：任务极窄（一段对话 → 120 词 memo）、格式固定、有明确评分标准，而且**你已经有老师模型写出的真实答案**。这不是“训一个 agent”，是“训一个压缩函数”。

- 数据：`record.memo`（老师写的） + `segment.entries`（输入）。导出器见本目录 `export_pairs.py`。
- 算力：3060 6 GB 可以 QLoRA 训 0.6B（`--max-length 3072`）或 1.5B（`--max-length 2048`）。
- 判据：见 §5，能过就是能过。
- 风险：数据量。你现在只有个位数，见 §3。

### B. 学策略，而不是学记忆

**目标**：用一个小模型或分类器替换 `detail_share` 和召回阈值这类手写常量，学“这一段该封了”“这段该召回”。

为什么值得：`governor.rs` 现在是四个手调数字（0.8/0.6/0.4/0.2），`session.rs` 的召回靠几个阈值常量。这些是策略，可以用结果好坏来训。

难点：信号。你需要“同一段历史、不同压缩决策 → 下游答对/答错”的对照数据，而 store 现在只留结果，不留反事实。要先做 §4 里那件事（把每次调用的输入留下），才谈得上训。

### C. 原生记忆的玩具验证

**目标**：在一个 30M–100M 的小模型上，把“循环记忆”跑通，证明机制成立。

产出：一条曲线和一个 demo，不是能用的助手。适合当研究兴趣，不适合当产品路线。如果想做，从 Recurrent Memory Transformer 的结构改起，在 6 GB 上用 2k–4k 长度的小语料预训练。

---

## 3. 已经做了什么（本目录，真跑过的）

三个脚本，都是 Python（这一层是数据与训练，不碰 Rust 内核）：

```
export_pairs.py   从 Keelson 会话库导出 (输入, memo) 对
check_memos.py    不依赖模型地量 memo 保住了多少精确信息
train_qlora.py    6 GB 显存能跑的 QLoRA 训练脚本（含 --dry-run）
```

### 3.1 导出器跑出的真实数字

对 `~/.keelson/sessions` 现有数据的统计（`python export_pairs.py`）：

```
snapshots scanned     10
segment files read    46
sessions with pairs   4
pairs                 7
  segment_memo        4
  session_summary     3
input tokens          6015
output tokens         6282
median input tokens   751
largest input tokens  1172
```

拆开看，46 个段文件里 36 个已封段、36 个都有 `record`，**但只有 6 个写了 memo**，而这 6 个里还有 2 个的 `entries` 已经被清空（内容吸收进摘要后原文被丢弃），所以能配成输入/输出对的只有 4 条。

两个结论，都影响后面的计划：

1. **memo 不是每次封段都写。** `driver.rs:41` 是 `SUMMARY_EVERY_SEALS = 3`，加上 amber 压力才提前；`driver.rs:365` 那一行决定节奏。想多拿数据就得调这个值，或者接受“每三段一条样本”。
2. **数据是易腐的。** 段落被吸收进滚动摘要后，原文 `entries` 会被清空，只留 memo。也就是说，**今天不导出，明天就没有输入了**。这条比任何训练参数都重要。

### 3.2 memo 保住精确信息的基线

`check_memos.py` 从原始对话里抽出精确字符串（文件路径、反引号标识符、数字），看它们有多少出现在 memo 里。当前 4 条真实 memo 的成绩：

```
pairs scored          4
  ident    kept  62.5%
  number   kept  43.9%
  path     kept  40.0%
```

这不是质量分。`SUMMARY_PROMPT` 要求保住“精确路径、标识符、命令、错误信息”，但没要求保住每一个数字，所以 number 这一项对老师也不公平。它的用法是**地板**：学生模型如果远低于这组数，说明它把 harness 依赖的细节丢了，不用等读者评测就能否掉。样本只有 4 条，这组数只能当量级看。

---

## 4. 要先把数据管道补上（一行代码的事，但决定成败）

现在 store 里没有**摘要调用的原始输入**。`driver.rs` 把 `[previous summary]` + `[newest segment record]` + `[newest segment transcript]` 拼好直接发给模型，只有结果（memo 和 summary 文本）落盘，输入没落盘。`Event::SummaryUpdated` 只带 `chars`。

这导致两件事做不了：

- 无法复现生产提示词，学生模型只能在不完全一样的输入上训练；
- 无法做事后对照（§2 的 B 路线完全没有反事实数据）。

最小改法：在 `driver.rs` 组装完 `input_text` 处（`driver.rs:888` 开始拼，`driver.rs:927` 拼完）把这段文本按 `turn-<n>-summary.txt` 落到会话的 `.keel/outputs/` 下，或者加一个 `Event::SummaryInput { chars, path }`。这样以后导出的每一对都是逐字节的生产输入。

这条不修，A 路线也能做（本目录的导出器就是绕过它工作的，用 transcript 重建了近似输入），但 B 和 C 都做不了。

---

## 5. 训练与评测

### 5.1 先装环境

```powershell
# 现在这台机器是 CPU 版 torch，训练前必须换
python -m pip install --force-reinstall torch --index-url https://download.pytorch.org/whl/cu121
python -m pip install transformers peft bitsandbytes accelerate
```

`bitsandbytes` 在 Windows 上要确认能加载（`python -c "import bitsandbytes"`）。加载不了就退回 `--rank 8` + fp16 全量 LoRA（不量化），显存会紧张，只够 0.6B。

### 5.2 训

```powershell
cd evals\context-memory
python export_pairs.py --output pairs.jsonl
python train_qlora.py --data pairs.jsonl --dry-run          # 只看渲染，不需要 GPU
python train_qlora.py --data pairs.jsonl --base Qwen/Qwen3-0.6B --max-length 3072 --out out/memo
```

第一次跑之前先把 `--epochs 0.1` 跑一遍，量出步速再决定总步数；不要用我给的默认轮数去做长时间训练，那个数没有在你的卡上验证过。

数据量现实：4 条样本训不出东西。目标规模是 2000–20000 条。两条来源：

- **真数据**：把这套 app 用在长任务上，让段自然封（配合 §4 的落盘），导出真实对。质量最高，速度最慢。
- **合成数据**：用同一个 provider 批量生成“长对话 → memo”。可以造（把真实 store 的段作为种子，拼出 3–10 倍长度的会话），但要注意分布别偏移到“模型生成的对话”，否则学生在真实任务上会失真。

### 5.3 评测：唯一算数的那个

不要用 perplexity，也不要用“看起来像不像”。用读者模型：

```
对每一条测试段，准备三份上下文：
  oracle   完整 transcript（上界）
  teacher  现有 provider 写的 memo（基线）
  student  训出来的模型写的 memo
让一个固定的、比学生强的模型（同一个 provider，temperature 0）回答：
  只出现在该段被折叠部分的问题（文件路径、改了哪个函数、哪个命令、失败原因）
比：答对率、以及三者的 input token 数
```

判据：**student 的答对率 ≥ teacher 的 95%，且 token 成本低一个数量级**，才算这条路线成立。低于这个，就把 memo 留给 provider，只在小任务上用学生。

`check_memos.py` 的细节保留率是这条评测的廉价前置筛选。

---

## 6. 接入点（不改内核）

`Summarizer` 是内核里对外的一个 trait（`keel-runtime/src/summarizer.rs:87`），`TurnDriver` 通过 `with_summarizer(Arc<dyn Summarizer>)` 接受任意实现（`driver.rs:338`）。所以训好的模型有两种接法：

1. **直接替换**：写一个 `LocalSummarizer`，加载 0.6B + LoRA，`summarize()` 里按 `SUMMARY_PROMPT` 拼提示词、生成、返回 `Summarized`。注意 `split_segment_memo`（`summarizer.rs:47`）靠 `SEGMENT_MEMO:` 这个前缀把 memo 和摘要分开，学生必须保留这个格式，否则整段文本会被当成摘要。
2. **只替换 memo**：学生只写 memo 行，滚动摘要仍交给 provider。这需要一个新的 `Summarizer` 实现同时产出两部分（memo 由学生写，摘要用 `apply_fallback_summary` 的确定性渲染或另发一次 provider 调用），大约 50 行。

先做 2，再做 1。第 1 种一旦学生写不出合格的摘要，会把整段历史压缩质量拉低，而这种退化在界面上看不出来。

---

## 7. 我没做的

- **没有训练任何模型。** 这台机器的 torch 是 `2.6.0+cpu`，`torch.cuda.is_available()` 为 False，所以 `train_qlora.py` 只跑过 `--dry-run` 和 `py_compile`，训练路径从未执行过。脚本里的显存假设、`bitsandbytes` 在 Windows 下的行为、吞吐都是按 6 GB 推算的，不是量出来的。
- **没有做读者评测。** 需要 API key 和一批标注问题，本目录里没有。
- **样本量不足以支撑任何结论。** 4 条 memo、3 条 session summary。上面的百分比是量级，不是结果。
- **没有验证 §4 那处改动**（把摘要输入落盘），也没改内核任何一行。
- `session_summary` 那类样本是近似构造的：生产时是“旧摘要 + 最新一段”增量重写，导出时只能给“全部覆盖段落”，两者不等价。只用它做补充数据。
