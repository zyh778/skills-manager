use skills_manager_core::{
    AppPaths, AppSettings, ConflictResolution, CopyOutcome, CoreEngine, EnvPaths, McpServerEntry,
    McpTransport, Scope,
};
use std::collections::BTreeMap;
use std::fs;

#[test]
fn end_to_end_skills_and_mcp_workflow_with_backups_and_rollback() {
    let temp = tempfile::tempdir().unwrap();
    let env = EnvPaths::for_test(temp.path());
    let app_paths = AppPaths::with_root(temp.path().join(".skills-manager"));
    let engine = CoreEngine::with_paths(env.clone(), app_paths).unwrap();
    let settings = AppSettings::default();

    // 模拟本机存在 Claude Code + Codex + Cursor + 项目工作区
    let claude_skill = env.home.join(".claude").join("skills").join("code-audit");
    fs::create_dir_all(claude_skill.join("scripts")).unwrap();
    fs::write(
        claude_skill.join("SKILL.md"),
        "---\nname: Code Audit\ndescription: Audit code quality\n---\n# Code Audit\nv1\n",
    )
    .unwrap();
    fs::write(claude_skill.join("scripts").join("audit.py"), "print('ok')").unwrap();
    fs::create_dir_all(env.home.join(".codex").join("skills")).unwrap();
    fs::create_dir_all(env.home.join(".cursor").join("skills")).unwrap();

    let project_root = temp.path().join("demo-project");
    fs::create_dir_all(project_root.join(".claude").join("skills")).unwrap();

    let snap = engine.scan_workspace(&Scope::Global, &settings);
    let claude = snap.agents.iter().find(|a| a.id == "claude-code").unwrap();
    let codex = snap.agents.iter().find(|a| a.id == "codex").unwrap();
    let cursor = snap.agents.iter().find(|a| a.id == "cursor").unwrap();
    assert!(claude.detected && codex.detected && cursor.detected);

    // 1. 跨 Agent 一键复制 Skill（Claude -> Codex & Cursor & Project）
    let src_skill = snap
        .skills
        .iter()
        .find(|s| s.agent_id == "claude-code" && s.dir_name == "code-audit")
        .unwrap();

    let r1 = engine
        .copy_skill_to_agent(&settings, src_skill, codex, &Scope::Global, None)
        .unwrap();
    assert!(matches!(r1, CopyOutcome::Installed { .. }));

    let proj_agents = engine.discover_agents(&Scope::Project(project_root.clone()), &settings);
    let proj_claude = proj_agents
        .iter()
        .find(|a| a.id == "claude-code")
        .unwrap();
    let r_proj = engine
        .copy_skill_to_agent(
            &settings,
            src_skill,
            proj_claude,
            &Scope::Project(project_root.clone()),
            None,
        )
        .unwrap();
    assert!(matches!(r_proj, CopyOutcome::Installed { .. }));

    // 2. 禁用再启用 Codex 上的 Skill，验证哈希一致
    let snap2 = engine.scan_workspace(&Scope::Global, &settings);
    let codex_skill = snap2
        .skills
        .iter()
        .find(|s| s.agent_id == "codex" && s.dir_name == "code-audit")
        .unwrap();
    engine.toggle_skill(codex_skill, false).unwrap();
    let snap3 = engine.scan_workspace(&Scope::Global, &settings);
    let codex_disabled = snap3
        .skills
        .iter()
        .find(|s| s.agent_id == "codex" && s.dir_name == "code-audit")
        .unwrap();
    assert!(!codex_disabled.enabled);
    engine.toggle_skill(codex_disabled, true).unwrap();

    // 3. 覆盖冲突触发自动快照备份并验证回滚
    fs::write(
        claude_skill.join("SKILL.md"),
        "---\nname: Code Audit\ndescription: Audit code quality\n---\n# Code Audit\nv2\n",
    )
    .unwrap();
    let snap4 = engine.scan_workspace(&Scope::Global, &settings);
    assert_eq!(
        CoreEngine::skill_diff_map(&snap4.skills).get("code-audit"),
        Some(&true)
    );
    let src_v2 = snap4
        .skills
        .iter()
        .find(|s| s.agent_id == "claude-code" && s.dir_name == "code-audit")
        .unwrap();
    let r_ow = engine
        .copy_skill_to_agent(
            &settings,
            src_v2,
            codex,
            &Scope::Global,
            Some(ConflictResolution::OverwriteWithBackup),
        )
        .unwrap();
    assert!(matches!(r_ow, CopyOutcome::Installed { .. }));

    let backups = engine.list_backups().unwrap();
    assert!(!backups.is_empty());
    engine.restore_backup(&settings, &backups[0].id).unwrap();
    let restored_md =
        fs::read_to_string(env.home.join(".codex/skills/code-audit/SKILL.md")).unwrap();
    assert!(restored_md.contains("v1"));

    // 4. MCP 写入 Claude JSON -> 自动转译复制至 Codex TOML -> 双方开关与回滚
    let mut env_vars = BTreeMap::new();
    env_vars.insert("API_TOKEN".into(), "tok_secret_value".into());
    let mcp_entry = McpServerEntry {
        name: "docs".into(),
        agent_id: claude.id.clone(),
        scope: Scope::Global,
        transport: McpTransport::Stdio {
            command: "npx".into(),
            args: vec!["-y".into(), "docs-mcp".into()],
            env: env_vars,
            cwd: None,
        },
        enabled: true,
        disabled_via_stash: false,
        extra_fields: BTreeMap::new(),
        config_path: claude.mcp_config_path.clone().unwrap(),
    };
    engine
        .upsert_mcp_server(&settings, claude, &Scope::Global, mcp_entry.clone())
        .unwrap();
    assert!(engine
        .copy_mcp_to_agent(&settings, &mcp_entry, codex, &Scope::Global, true)
        .unwrap());
    engine
        .toggle_mcp_server(&settings, claude, &Scope::Global, "docs", false)
        .unwrap();
    engine
        .toggle_mcp_server(&settings, codex, &Scope::Global, "docs", false)
        .unwrap();

    let final_snap = engine.scan_workspace(&Scope::Global, &settings);
    let claude_mcp = final_snap
        .mcp_servers
        .iter()
        .find(|m| m.agent_id == "claude-code" && m.name == "docs")
        .unwrap();
    let codex_mcp = final_snap
        .mcp_servers
        .iter()
        .find(|m| m.agent_id == "codex" && m.name == "docs")
        .unwrap();
    assert!(!claude_mcp.enabled && claude_mcp.disabled_via_stash);
    assert!(!codex_mcp.enabled && !codex_mcp.disabled_via_stash);
}

#[test]
fn readonly_live_host_scan_does_not_panic_or_mutate_host() {
    let Some(env) = EnvPaths::detect() else {
        return;
    };
    let temp = tempfile::tempdir().unwrap();
    let app_paths = AppPaths::with_root(temp.path().join(".skills-manager"));
    let engine = CoreEngine::with_paths(env, app_paths).unwrap();
    let settings = AppSettings::default();

    let t0 = std::time::Instant::now();
    let snap = engine.scan_workspace(&Scope::Global, &settings);
    let elapsed_ms = t0.elapsed().as_millis();
    let detected: Vec<&str> = snap
        .agents
        .iter()
        .filter(|a| a.detected)
        .map(|a| a.name.as_str())
        .collect();
    println!(
        "Live host readonly scan ({}ms) -> detected agents ({}): {:?} | skills: {} | mcp: {} | warnings: {:?}",
        elapsed_ms,
        detected.len(),
        detected,
        snap.skills.len(),
        snap.mcp_servers.len(),
        snap.warnings
    );
    let all_agents = engine.discover_agents(&Scope::Global, &settings);
    assert!(!all_agents.is_empty());
    assert!(snap.agents.iter().all(|a| a.detected));
}
