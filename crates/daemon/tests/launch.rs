#![allow(clippy::unwrap_used, clippy::expect_used)]
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use store::{DataRoot, Project, ProjectTool, SessionMeta};
use tempfile::TempDir;
use wick_daemon::{LaunchParams, SessionLaunch};

const SESSION_URL: &str = "http://127.0.0.1:3000/api/sessions/ses_1";

fn tool(name: &str, enabled: bool) -> ProjectTool {
    ProjectTool {
        name: name.to_string(),
        url: String::new(),
        enabled,
        kind: Default::default(),
    }
}

struct Fixture {
    _dir: TempDir,
    data_root: DataRoot,
    config_root: PathBuf,
    global_skills: PathBuf,
    project: Project,
    launch: SessionLaunch,
}

fn fixture() -> Fixture {
    fixture_with_env(BTreeMap::new())
}

fn fixture_with_env(env: BTreeMap<String, String>) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let data_root = DataRoot::new(dir.path().join("data"));
    let config_root = dir.path().join("config");
    let global_skills = dir.path().join("home/.agents/skills");
    let project = Project {
        id: "proj_1".into(),
        name: "Test Project".into(),
        root: dir.path().join("project"),
        tools: vec![
            tool("photocraft", true),
            tool("docs", false),
            tool("craft", true),
        ],
        env,
        default_model: None,
        default_reasoning_effort: None,
        ..Default::default()
    };
    let meta = SessionMeta {
        id: "ses_1".into(),
        project_id: "proj_1".into(),
        model: "claude-opus-5".into(),
        thought_level: Some("high".into()),
        resume_token: Some("conv-9".into()),
        ..SessionMeta::default()
    };
    let launch = SessionLaunch::build(LaunchParams {
        data_root: &data_root,
        project: &project,
        meta: &meta,
        image_input: false,
        config_root: Some(&config_root),
        global_skills: Some(&global_skills),
        base_url: "http://127.0.0.1:3000/",
        proxy_token: "tok-session",
        supervision: Arc::new(AtomicBool::new(true)),
    });
    Fixture {
        _dir: dir,
        data_root,
        config_root,
        global_skills,
        project,
        launch,
    }
}

#[test]
fn one_launch_feeds_the_harness_and_the_toolbox() {
    let fixture = fixture();
    let wiring = fixture.launch.wiring();
    assert_wiring(&fixture, &wiring);
    assert_toolbox(&fixture);
    let command = wiring.mcp_command.expect("the daemon names its own binary");
    assert_eq!(
        mcp_argv_tool_names(&command, &fixture),
        Some("craft,photocraft"),
        "the argv carries the same enabled tools as the Toolbox"
    );
}

#[test]
fn plugin_skill_roots_reach_the_toolbox_and_the_argv() {
    let mut fixture = fixture();
    let root = fixture.project.root.join("plugin-skills");
    fixture.launch = fixture.launch.with_plugin_skills(vec![root.clone()]);
    assert_eq!(
        fixture.launch.tool_config().plugin_skills,
        vec![root.clone()]
    );
    let argv = fixture.launch.mcp_argv(std::path::Path::new("wick"));
    let at = argv
        .iter()
        .position(|arg| arg == "--plugin-skills")
        .unwrap();
    assert_eq!(argv[at + 1], root.display().to_string());
}

#[test]
fn user_project_env_reaches_wick_project_env() {
    let fixture = fixture_with_env(BTreeMap::from([("TOKEN".to_string(), "abc".to_string())]));
    let wiring = fixture.launch.wiring();
    let carried = wiring
        .env
        .iter()
        .find(|(name, _)| name == "WICK_PROJECT_ENV")
        .map(|(_, value)| value.as_str());
    assert_eq!(carried, Some(r#"{"TOKEN":"abc"}"#));
}

fn assert_wiring(fixture: &Fixture, wiring: &harness::HarnessWiring) {
    let env: Vec<(String, String)> = [
        ("WICK_SESSION_URL", SESSION_URL),
        ("WICK_IMAGE_INPUT", "0"),
        ("WICK_REVIEWER", "0"),
        ("WICK_SUBAGENT_ROLE", ""),
    ]
    .map(|(key, value)| (key.to_string(), value.to_string()))
    .to_vec();
    assert_eq!(wiring.proxy_url, "http://127.0.0.1:3000/proxy/tok-session");
    assert_eq!(wiring.env, env);
    assert_eq!(wiring.model.as_deref(), Some("claude-opus-5"));
    assert_eq!(wiring.thought_level.as_deref(), Some("high"));
    assert_eq!(wiring.resume_token.as_deref(), Some("conv-9"));
    assert_eq!(
        wiring.workdir,
        Some(fixture.data_root.session_dir("ses_1").join("agent-work"))
    );
}

fn assert_toolbox(fixture: &Fixture) {
    let config = fixture.launch.tool_config();
    let policy = config.tool_policy.expect("a launch carries a policy");
    assert_eq!(
        policy.enabled_mcp().collect::<Vec<_>>(),
        ["craft", "photocraft"]
    );
    assert_eq!(config.session_url.as_deref(), Some(SESSION_URL));
    assert!(!config.image_input);
    assert!(!config.reviewer);
    assert_eq!(config.subagent_role, None);
    assert_eq!(config.root, fixture.project.root);
    assert_eq!(
        config.spill_dir,
        fixture.data_root.session_spill_dir("ses_1")
    );
    assert_eq!(config.env_file, Some(fixture.config_root.join("env")));
    assert_eq!(
        config.tool_keys_file,
        Some(fixture.config_root.join("tool-keys.json"))
    );
    assert_eq!(config.mcp_file, Some(fixture.config_root.join("mcp.json")));
    assert_eq!(
        config.prompts_dir,
        Some(fixture.config_root.join("prompts"))
    );
    assert_eq!(config.global_skills, Some(fixture.global_skills.clone()));
}

fn mcp_argv_tool_names<'a>(command: &'a [String], fixture: &Fixture) -> Option<&'a str> {
    assert_eq!(
        &command[..3],
        [
            command[0].as_str(),
            "--config-root",
            fixture.config_root.to_str().unwrap()
        ]
    );
    assert!(command.contains(&"mcp".to_string()));
    assert!(command.contains(&"--root".to_string()));
    assert!(command.contains(&"--spill".to_string()));
    assert!(command.contains(&"--global-skills".to_string()));
    command
        .iter()
        .position(|arg| arg == "--project-tools")
        .and_then(|at| command.get(at + 1).map(String::as_str))
}

#[test]
fn a_launch_without_a_config_root_names_no_config_files() {
    let dir = tempfile::tempdir().unwrap();
    let data_root = DataRoot::new(dir.path().join("data"));
    let project = Project {
        id: "proj_1".into(),
        name: "Test Project".into(),
        root: PathBuf::from("/tmp/test"),
        tools: Vec::new(),
        env: Default::default(),
        default_model: None,
        default_reasoning_effort: None,
        ..Default::default()
    };
    let meta = SessionMeta {
        id: "ses_1".into(),
        ..SessionMeta::default()
    };
    let launch = SessionLaunch::build(LaunchParams {
        data_root: &data_root,
        project: &project,
        meta: &meta,
        image_input: true,
        config_root: None,
        global_skills: None,
        base_url: "http://localhost:8080",
        proxy_token: "tok",
        supervision: Arc::new(AtomicBool::new(true)),
    });

    let config = launch.tool_config();
    assert_eq!(config.env_file, None);
    assert_eq!(config.tool_keys_file, None);
    assert_eq!(config.mcp_file, None);
    assert_eq!(config.prompts_dir, None);
    assert_eq!(config.tool_policy, Some(Default::default()));
    let command = launch.wiring().mcp_command.expect("daemon binary");
    assert_eq!(command[1], "mcp", "no --config-root pair comes first");
    assert_eq!(
        command.iter().position(|arg| arg == "--project-tools"),
        Some(command.len() - 2)
    );
}
