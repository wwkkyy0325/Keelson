//! Live check: does a turn that looks something up keep what it found in its
//! answer?
//!
//! This is the shape ADR 0089 was written about. The brief asks for four
//! numbers that exist only in four files, so the turn has to read them, one
//! tool call per file, and every round in between is a round that carried a
//! tool call. Before ADR 0089 the answer was the latest text-only round: the
//! findings were spent in rounds the kernel threw away, and what came back was
//! the closing paragraph alone — or, on a turn that ended on a tool call,
//! nothing at all.
//!
//! Two things are counted, because they are what the user notices: whether the
//! numbers reached the answer, and whether the answer still holds the rounds
//! the model wrote on the way (measured against the transcript, which is every
//! text delta of the turn).
//!
//! `a_turn_keeps_the_notes_it_wrote_between_reads` asks for those notes
//! outright. Its brief rules the codes out of the closing paragraph, so a body
//! that keeps only that paragraph cannot hold them, and the revision count
//! separates the two kernels by itself: one write per turn before ADR 0089, one
//! per round after it.
//!
//! ```text
//! DEEPSEEK_API_KEY=... cargo test --test answer_eval -- --ignored --nocapture
//! ```

use std::path::Path;
use std::sync::Arc;

use async_trait::async_trait;
use keel_core::{
    CancelToken, GrantScope, InteractionKind, InteractionPort, InteractionRequest,
    InteractionResponse,
};
use keelson::engine::{Engine, OpenRequest};
use keelson::rig::Rig;

mod common;

/// Four lists, one number each, so no single read is enough.
const LISTS: [(&str, &str, u32); 4] = [
    ("清单-A.txt", "SN-1043", 7),
    ("清单-B.txt", "SN-2087", 12),
    ("清单-C.txt", "SN-3311", 5),
    ("清单-D.txt", "SN-4155", 21),
];

const BRIEF: &str = "workspace 里放了四个清单文件，请告诉我每个文件的编号，并算出四个数量加起来是多少";

#[tokio::test]
#[ignore = "needs a live provider key"]
async fn a_lookup_turn_keeps_what_it_found() {
    let Some(model) = common::eval_model() else {
        eprintln!("skipping: set DEEPSEEK_API_KEY or KEELSON_EVAL_BASE_URL");
        return;
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let temp = tempfile::TempDir::new().expect("a temp dir");
    let workspace = temp.path().join("lists");
    std::fs::create_dir_all(&workspace).expect("a workspace");
    let mut total = 0u32;
    for (name, code, count) in LISTS {
        total += count;
        std::fs::write(workspace.join(name), format!("编号：{code}\n数量：{count}\n"))
            .expect("a list");
    }

    let rig = Rig {
        name: "coding".to_owned(),
        title: "Coding".to_owned(),
        description: "Four lists to add up.".to_owned(),
        profile: root.join("profiles/coding.toml"),
        extra_roots: Vec::new(),
        path: root.join("tests/fixtures/coding-rig.toml"),
    };
    let state_dir = temp.path().join("state");
    let store_path = state_dir.join("session.json");
    let engine = Engine::open(OpenRequest {
        rig,
        workspace: workspace.clone(),
        state_dir,
        store_path,
        interactions: Arc::new(ApprovePermissions),
        deltas: None,
        model: Some(model),
        permission: None,
        acceptance: false,
        search_url: None,
        search_key: None,
    })
    .expect("the engine opens");

    let outcome = engine
        .run_turn(BRIEF, CancelToken::new())
        .await
        .expect("the turn completes");

    let answer = outcome.answer.body.clone();
    eprintln!("turn done: {}", outcome.is_done());
    eprintln!("model calls: {}", outcome.model_calls);
    eprintln!("answer chars: {}", answer.chars().count());
    eprintln!("transcript chars: {}", outcome.text.chars().count());
    eprintln!("--- answer ---\n{answer}\n--------------");

    assert!(outcome.is_done(), "turn did not finish: {:?}", outcome.error);
    assert!(!answer.trim().is_empty(), "the turn stored no answer at all");

    // The numbers are in the files, not in the brief: they can only be in the
    // answer if the rounds that read them survived.
    for (name, code, _) in LISTS {
        assert!(
            answer.contains(code),
            "the answer lost {code} from {name}: {answer}"
        );
    }
    assert!(
        answer.contains(&total.to_string()),
        "the answer lost the sum {total}: {answer}"
    );

    // And the body still holds what the model wrote between the reads. The
    // transcript is every text delta, so a body that kept only the last round
    // falls well under it.
    let squash = |text: &str| -> String {
        text.chars()
            .filter(|character| !character.is_whitespace())
            .collect()
    };
    let body = squash(&answer).chars().count();
    let transcript = squash(&outcome.text).chars().count();
    assert!(
        body * 10 >= transcript * 9,
        "the answer kept {body} of the {transcript} characters the turn wrote"
    );
}

/// The notes a turn writes between reads are the same case, asked for rather
/// than left to the model: one line as each file is read, and a closing
/// paragraph that repeats no code. The codes can then only reach the answer
/// through the rounds that carried a tool call, which is the round the old
/// kernel dropped.
const NOTES_BRIEF: &str = "workspace 里有四个清单文件，清单-A.txt 到 清单-D.txt。\
请逐个读取，不要一次读多个：每读完一个文件，先写一行笔记“读到 <编号>，数量 <数量>”，\
再去读下一个。全部读完后，最后一段只写合计数字，不要重复任何编号。";

#[tokio::test]
#[ignore = "needs a live provider key"]
async fn a_turn_keeps_the_notes_it_wrote_between_reads() {
    let Some(model) = common::eval_model() else {
        eprintln!("skipping: set DEEPSEEK_API_KEY or KEELSON_EVAL_BASE_URL");
        return;
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let temp = tempfile::TempDir::new().expect("a temp dir");
    let workspace = temp.path().join("notes");
    std::fs::create_dir_all(&workspace).expect("a workspace");
    let mut total = 0u32;
    for (name, code, count) in LISTS {
        total += count;
        std::fs::write(workspace.join(name), format!("编号：{code}\n数量：{count}\n"))
            .expect("a list");
    }

    let rig = Rig {
        name: "coding".to_owned(),
        title: "Coding".to_owned(),
        description: "Four lists to read one at a time.".to_owned(),
        profile: root.join("profiles/coding.toml"),
        extra_roots: Vec::new(),
        path: root.join("tests/fixtures/coding-rig.toml"),
    };
    let state_dir = temp.path().join("state");
    let store_path = state_dir.join("session.json");
    let engine = Engine::open(OpenRequest {
        rig,
        workspace: workspace.clone(),
        state_dir,
        store_path,
        interactions: Arc::new(ApprovePermissions),
        deltas: None,
        model: Some(model),
        permission: None,
        acceptance: false,
        search_url: None,
        search_key: None,
    })
    .expect("the engine opens");

    let outcome = engine
        .run_turn(NOTES_BRIEF, CancelToken::new())
        .await
        .expect("the turn completes");

    let answer = outcome.answer.body.clone();
    eprintln!("turn done: {}", outcome.is_done());
    eprintln!("model calls: {}", outcome.model_calls);
    eprintln!("body revisions: {}", outcome.answer.revision);
    eprintln!("answer chars: {}", answer.chars().count());
    eprintln!("--- answer ---\n{answer}\n--------------");

    assert!(outcome.is_done(), "turn did not finish: {answer}");
    for (name, code, _) in LISTS {
        assert!(
            answer.contains(code),
            "the answer lost the note about {code} in {name}: {answer}"
        );
    }
    assert!(
        answer.contains(&total.to_string()),
        "the answer lost the sum {total}: {answer}"
    );
    assert!(
        outcome.answer.revision >= 2,
        "the turn finished with {} body revision(s) over {} model calls: {answer}",
        outcome.answer.revision,
        outcome.model_calls
    );
}

/// Reading four files is the whole task; a permission is expected, a choice is
/// not.
struct ApprovePermissions;

#[async_trait]
impl InteractionPort for ApprovePermissions {
    async fn request(
        &self,
        request: InteractionRequest,
        _cancel: &CancelToken,
    ) -> InteractionResponse {
        match request.kind {
            InteractionKind::PermissionApproval => InteractionResponse::Approved {
                scope: GrantScope::Once,
            },
            _ => InteractionResponse::Rejected {
                reason: format!("{:?} was not expected: {}", request.kind, request.prompt),
            },
        }
    }
}
