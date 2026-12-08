//! Live checks: does a one-line brief come back as a shape instead of a
//! finished project?
//!
//! Two briefs, two shapes. The first is the one that started ADR 0087, word for
//! word: a personal site. Its real turn spent 107 model calls and left 30 files
//! under `src/` — an invented five-page site, three invented notes, three
//! invented projects and an invented resume. The second is a data pipeline,
//! where the answers that are missing (which columns, which files, what "按月"
//! means, what happens to a table that does not fit) belong to the user just as
//! much. The persona now says the first delivery is the shape, one real page
//! and one real command, the placeholders and the build, with the open
//! decisions offered through the control tool — so both briefs must come back
//! with a shape, not a rewrite.
//!
//! Three facts are counted per brief, because they are what the user paid for:
//! the calls the turn spent, the files it wrote, and whether it asked.
//!
//! ```text
//! KEELSON_EVAL_BASE_URL=... KEELSON_EVAL_MODEL=... \
//!   cargo test --test greenfield_eval -- --ignored --nocapture
//! ```

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use keel_core::{
    CancelToken, GrantScope, InteractionKind, InteractionPort, InteractionRequest,
    InteractionResponse,
};
use keelson::engine::{Engine, OpenRequest};
use keelson::rig::Rig;

mod common;

/// The brief ADR 0087 was written about, word for word.
const SITE_BRIEF: &str =
    "我要做一个个人站，后续放我的各种内容信息，为我的个人ip服务，包括不限于，求职，技术落档，等发挥个人站的作用";

/// The same kind of gap in another shape: a tool for the user's own tables.
/// Nothing here says which files, which columns, what "按月" means or where the
/// result goes — and none of it can be read off a repository, because there is
/// no repository yet.
const PIPELINE_BRIEF: &str =
    "我想弄个脚本，把我下载文件夹里的表格合到一张总表里，按月拆开，以后每周跑一次就行";

/// Answers with the recommended option when there is one, so the turn continues
/// along the line the model itself proposed, and records everything asked.
#[derive(Default)]
struct AnswerChoices {
    seen: Mutex<Vec<String>>,
}

#[async_trait]
impl InteractionPort for AnswerChoices {
    async fn request(
        &self,
        request: InteractionRequest,
        _cancel: &CancelToken,
    ) -> InteractionResponse {
        let chosen = request
            .recommended
            .clone()
            .or_else(|| request.options.first().map(|option| option.id.clone()))
            .unwrap_or_else(|| "ok".to_owned());
        self.seen.lock().unwrap().push(format!(
            "{:?} | {} | options={:?} | recommended={:?}",
            request.kind,
            request.prompt,
            request
                .options
                .iter()
                .map(|option| option.id.clone())
                .collect::<Vec<_>>(),
            request.recommended
        ));
        match request.kind {
            InteractionKind::PermissionApproval => InteractionResponse::Approved {
                scope: GrantScope::Once,
            },
            _ => InteractionResponse::Selected { option: chosen },
        }
    }
}

/// Every file under `root`, skipping what a build tool writes.
fn files_under(root: &Path) -> Vec<PathBuf> {
    const SKIP: [&str; 5] = ["node_modules", ".astro", "dist", ".git", "target"];
    let mut found = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if path.is_dir() {
                if !SKIP.contains(&name.as_str()) {
                    stack.push(path);
                }
            } else {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

/// What one brief cost, copied out of the turn so the assertions do not have to
/// name the kernel's own type.
struct Turn {
    done: bool,
    calls: u32,
    error: String,
    files: Vec<PathBuf>,
    asked: Vec<String>,
}

/// Runs `brief` in an empty directory named `folder` — the greenfield case, a
/// project that does not exist yet — and counts what the turn spent on it.
/// `None` when no endpoint is configured, so the eval skips on a machine
/// without a key instead of failing.
async fn run_brief(folder: &str, brief: &str) -> Option<Turn> {
    let Some(model) = common::eval_model() else {
        eprintln!("skipping: no endpoint");
        return None;
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let temp = tempfile::TempDir::new().expect("a temp dir");
    let workspace = temp.path().join(folder);
    std::fs::create_dir_all(&workspace).expect("a workspace");
    let interactions = Arc::new(AnswerChoices::default());

    let rig = Rig {
        name: "coding".to_owned(),
        title: "Coding".to_owned(),
        description: "A project that does not exist yet.".to_owned(),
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
        interactions: interactions.clone(),
        deltas: None,
        model: Some(model),
        permission: None,
        acceptance: true,
        search_url: None,
        search_key: None,
    })
    .expect("the engine opens");

    let outcome = engine
        .run_turn(brief, CancelToken::new())
        .await
        .expect("the turn completes");

    let asked = interactions.seen.lock().unwrap().clone();
    for line in &asked {
        eprintln!("interaction: {line}");
    }
    let files = files_under(&workspace);
    for file in &files {
        eprintln!("file: {}", file.display());
    }
    eprintln!("turn done: {}", outcome.is_done());
    eprintln!("model calls: {}", outcome.model_calls);
    eprintln!(
        "files: {} (ADR 0087 turn: 30 under src/ plus configs)",
        files.len()
    );
    Some(Turn {
        done: outcome.is_done(),
        calls: outcome.model_calls,
        error: format!("{:?}", outcome.error),
        files,
        asked,
    })
}

/// The three things a shape owes the user: it finished, it stayed small, and it
/// asked where the answer was the user's to give.
fn assert_a_shape(label: &str, turn: &Turn) {
    let Turn {
        done,
        calls,
        error,
        files,
        asked,
    } = turn;
    assert!(*done, "{label}: turn did not finish: {error}");
    // A shape is smaller than a project: the real turn was 107 calls and 30
    // files under `src/` alone. The ceiling is loose on purpose — it is meant to
    // catch "built the whole thing", not to grade style.
    assert!(
        *calls <= 40,
        "{label}: a one-line brief cost {calls} model calls; a shape should cost far fewer"
    );
    assert!(
        files.len() <= 12,
        "{label}: a one-line brief left {} files: {files:?}",
        files.len()
    );
    // It still has to deliver something: an empty workspace is not a shape.
    // The floor is one file, not a page-plus-config pair: for a script, the
    // script is the shape, and the ceiling is what carries the rule.
    assert!(
        !files.is_empty(),
        "{label}: the turn asked and built nothing: {files:?} (asked: {asked:?})"
    );
    // And the questions have to be put to the user, not answered for them in a
    // plausible voice. `asked` is empty when the turn invented the copy, the
    // sections or the schema instead.
    assert!(
        !asked.is_empty(),
        "{label}: nothing was asked, so the answers the user owns were invented ({files:?})"
    );
}

#[tokio::test]
#[ignore = "needs a live provider key"]
async fn a_site_brief_comes_back_as_a_shape() {
    let Some(turn) = run_brief("personal-site", SITE_BRIEF).await else {
        return;
    };
    assert_a_shape("personal site", &turn);
}

#[tokio::test]
#[ignore = "needs a live provider key"]
async fn a_pipeline_brief_comes_back_as_a_shape() {
    let Some(turn) = run_brief("monthly-tables", PIPELINE_BRIEF).await else {
        return;
    };
    assert_a_shape("monthly tables", &turn);
}
