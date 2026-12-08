//! The rig files expose the tools their output contract needs.
//!
//! No provider is called: the engine builds its effective tool set and loads
//! the persona when it opens. This is the wiring check the live evals cannot
//! run without a key.

use std::path::Path;

use std::sync::Arc;

use async_trait::async_trait;
use keel_core::{
    CancelToken, GrantScope, InteractionKind, InteractionPort, InteractionRequest,
    InteractionResponse,
};
use keelson::engine::{Engine, ModelOverride, OpenRequest};
use keelson::rig::Rig;

/// The probes never ask anything; the port exists because the engine takes
/// one at open.
struct NoInteractions;

#[async_trait]
impl InteractionPort for NoInteractions {
    async fn request(
        &self,
        request: InteractionRequest,
        _cancel: &CancelToken,
    ) -> InteractionResponse {
        match request.kind {
            InteractionKind::PermissionApproval => InteractionResponse::Approved {
                scope: GrantScope::Once,
            },
            _ => InteractionResponse::Selected {
                option: request
                    .options
                    .first()
                    .map(|option| option.id.clone())
                    .unwrap_or_else(|| "ok".to_owned()),
            },
        }
    }
}

fn open(rig_name: &str, profile: &str, workspace: &Path) -> Engine {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let rig = Rig {
        name: rig_name.to_owned(),
        title: rig_name.to_owned(),
        description: String::new(),
        profile: root.join(profile),
        extra_roots: Vec::new(),
        path: root.join("rigs").join(format!("{rig_name}.toml")),
    };
    Engine::open(OpenRequest {
        rig,
        workspace: workspace.to_path_buf(),
        state_dir: workspace.join("state"),
        store_path: workspace.join("state/session.json"),
        interactions: Arc::new(NoInteractions),
        deltas: None,
        // Only the host is read, to keep `web_search` in the visible set; no
        // request is made.
        model: Some(ModelOverride {
            provider: "openai-compatible".to_owned(),
            model: "unused".to_owned(),
            base_url: Some("https://api.deepseek.com".to_owned()),
            api_key: "unused".to_owned(),
            context_window: None,
        }),
        permission: None,
        acceptance: true,
        search_url: None,
        search_key: None,
    })
    .expect("the engine opens")
}

#[test]
fn the_office_rig_exposes_document_tools() {
    let temp = tempfile::TempDir::new().expect("a temp dir");
    let engine = open("office", "profiles/office-live.toml", temp.path());
    let tools = &engine.config().visible_tool_names;

    for needed in [
        "read_file",
        "write_file",
        "edit_file",
        "multi_edit",
        "code_search",
        "list_dir",
        "glob",
        "move_file",
        "delete_file",
        "list_trash",
        "restore_file",
        "shell",
        "todo",
        "search_history",
        "web_search",
        "web_fetch",
        "list_windows",
        "screen_capture",
        "view_image",
        "launch_app",
        "wait_for_window",
    ] {
        assert!(
            tools.iter().any(|tool| tool == needed),
            "office is missing `{needed}`: {tools:?}"
        );
    }
    // The accessibility tree is Windows-only; the engine strips the tool from
    // the visible set elsewhere, so the expectation is platform-bound.
    #[cfg(windows)]
    assert!(
        tools.iter().any(|tool| tool == "list_controls"),
        "office is missing `list_controls`: {tools:?}"
    );
    for code_only in ["git_diff", "apply_edits"] {
        assert!(
            !tools.iter().any(|tool| tool == code_only),
            "`{code_only}` belongs to the coding rig: {tools:?}"
        );
    }
    assert!(
        engine.config().system_prompt.contains("office assistant"),
        "the office persona was not loaded"
    );
}

#[test]
fn the_coding_rig_reads_a_greenfield_brief_as_a_shape() {
    let temp = tempfile::TempDir::new().expect("a temp dir");
    let engine = open("coding-live", "profiles/coding-live.toml", temp.path());

    // A one-line brief for something that does not exist yet ("a personal
    // site") is a shape, not a spec. The persona names the rule, the control
    // tool that carries the open decisions, and where the rule stops: inside a
    // repository, the tree settles the answer and asking is the waste.
    let persona = &engine.config().system_prompt;
    for required in [
        "A brief names a shape, not a spec:",
        "one `keel_interact` call",
        "None of this applies inside a repository that already decides",
    ] {
        assert!(
            persona.contains(required),
            "the coding persona lost `{required}`: the contract is not loaded"
        );
    }
}

#[test]
fn the_figure_rig_exposes_render_and_probe() {
    let temp = tempfile::TempDir::new().expect("a temp dir");
    let engine = open("figure", "profiles/figure-live.toml", temp.path());
    let tools = &engine.config().visible_tool_names;

    for needed in [
        "read_file",
        "write_file",
        "edit_file",
        "multi_edit",
        "list_dir",
        "glob",
        "code_search",
        "shell",
        "todo",
        "search_history",
        "web_search",
        "web_fetch",
        "view_image",
        "render_scene",
        "render_film",
        "probe_media",
    ] {
        assert!(
            tools.iter().any(|tool| tool == needed),
            "figure is missing `{needed}`: {tools:?}"
        );
    }
    for elsewhere in ["screen_capture", "launch_app", "git_diff", "apply_edits"] {
        assert!(
            !tools.iter().any(|tool| tool == elsewhere),
            "`{elsewhere}` does not belong to the figure rig: {tools:?}"
        );
    }
    assert!(
        engine.config().system_prompt.contains("cut-out"),
        "the figure persona did not load its contract"
    );
}

#[test]
fn the_research_rig_exposes_search_and_cites_sources() {
    let temp = tempfile::TempDir::new().expect("a temp dir");
    let engine = open("research", "profiles/research-live.toml", temp.path());
    let tools = &engine.config().visible_tool_names;

    for needed in [
        "web_search",
        "web_fetch",
        "code_search",
        "read_file",
        "write_file",
        "edit_file",
        "list_dir",
        "glob",
        "shell",
        "todo",
        "search_history",
        "list_windows",
        "screen_capture",
        "view_image",
        "launch_app",
        "wait_for_window",
    ] {
        assert!(
            tools.iter().any(|tool| tool == needed),
            "research is missing `{needed}`: {tools:?}"
        );
    }
    // Windows-only tool; see the office probe.
    #[cfg(windows)]
    assert!(
        tools.iter().any(|tool| tool == "list_controls"),
        "research is missing `list_controls`: {tools:?}"
    );
    // Research creates notes; reorganising the user's files is office work.
    for office_only in [
        "move_file",
        "delete_file",
        "multi_edit",
        "git_diff",
        "apply_edits",
    ] {
        assert!(
            !tools.iter().any(|tool| tool == office_only),
            "`{office_only}` does not belong to the research rig: {tools:?}"
        );
    }
    assert!(
        engine.config().system_prompt.contains("Sources"),
        "the research persona did not load its evidence contract"
    );
}

#[test]
fn the_ui_rig_exposes_code_tools_and_eyes() {
    let temp = tempfile::TempDir::new().expect("a temp dir");
    let engine = open("ui", "profiles/ui-live.toml", temp.path());
    let tools = &engine.config().visible_tool_names;

    // The interface lives in a repository: a layout change is still an edit.
    for needed in [
        "read_file",
        "write_file",
        "edit_file",
        "multi_edit",
        "apply_edits",
        "list_trash",
        "restore_file",
        "code_search",
        "glob",
        "git_diff",
        "shell",
        "todo",
        "search_history",
    ] {
        assert!(
            tools.iter().any(|tool| tool == needed),
            "ui is missing `{needed}`: {tools:?}"
        );
    }
    // What the rig adds is the way to see the result.
    for needed in [
        "view_image",
        "render_scene",
        "screen_capture",
        "list_windows",
        "launch_app",
        "wait_for_window",
    ] {
        assert!(
            tools.iter().any(|tool| tool == needed),
            "ui is missing `{needed}`: {tools:?}"
        );
    }
    // Only the film pipeline needs the film tools.
    for film_only in [
        "render_film",
        "probe_media",
        "new_episode",
        "archive_episode",
    ] {
        assert!(
            !tools.iter().any(|tool| tool == film_only),
            "`{film_only}` does not belong to the ui rig: {tools:?}"
        );
    }
    let persona = &engine.config().system_prompt;
    for required in ["token file", "390", "prefers-reduced-motion"] {
        assert!(
            persona.contains(required),
            "the ui persona lost `{required}`: the contract is not loaded"
        );
    }
}
