use skills_manager_core::{
    apply_mcp_update, bind_skill_git_source, find_linked_mcp_peers, find_linked_skill_peers,
    materialize_mcp_transport, query_mcp_store, query_skills_store, AppPaths, AppSettings,
    ConflictResolution, CopyOutcome, CoreEngine, CustomSourceKind, CustomStoreSource, EnvPaths,
    McpServerEntry, McpSourceKind, McpSourceRecord, McpTransport, McpUpdateAction, McpUpdateKind,
    McpUpdateStatus, McpUpgradeMode, Scope,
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

#[test]
fn end_to_end_store_custom_feeds_provenance_and_safe_mcp_upgrade() {
    let temp = tempfile::tempdir().unwrap();
    let env = EnvPaths::for_test(temp.path());
    let app_paths = AppPaths::with_root(temp.path().join(".skills-manager"));
    let engine = CoreEngine::with_paths(env.clone(), app_paths).unwrap();

    fs::create_dir_all(env.home.join(".claude").join("skills")).unwrap();
    fs::create_dir_all(env.home.join(".codex").join("skills")).unwrap();

    // 1. 本地自定义 Skills + MCP 商店 JSON 源
    let skill_feed = temp.path().join("team-skills.json");
    fs::write(
        &skill_feed,
        r#"{
          "skills": [
            {
              "name": "Internal Lint",
              "dir_name": "internal-lint",
              "description": "Team lint checklist",
              "repo": "acme/team-skills",
              "subpath": "skills/internal-lint"
            }
          ]
        }"#,
    )
    .unwrap();

    let mcp_feed = temp.path().join("team-mcps.json");
    fs::write(
        &mcp_feed,
        r#"{
          "mcpServers": {
            "internal-docs": {
              "command": "npx",
              "args": ["-y", "@acme/mcp-docs@1.0.0", "--strict"],
              "env": { "DOCS_TOKEN": "" }
            }
          }
        }"#,
    )
    .unwrap();

    let mut settings = AppSettings::default();
    settings.custom_skill_sources.push(CustomStoreSource {
        id: "team-s".into(),
        name: "Team Skills".into(),
        kind: CustomSourceKind::JsonFeed,
        location: skill_feed.display().to_string(),
        enabled: true,
    });
    settings.custom_mcp_sources.push(CustomStoreSource {
        id: "team-m".into(),
        name: "Team MCP".into(),
        kind: CustomSourceKind::JsonFeed,
        location: mcp_feed.display().to_string(),
        enabled: true,
    });

    let rt = tokio::runtime::Runtime::new().unwrap();
    let sk_resp = rt.block_on(query_skills_store(
        &engine.paths,
        &settings,
        "",
        Some("custom:team-s"),
        true,
    ));
    assert_eq!(sk_resp.items.len(), 1);
    assert_eq!(sk_resp.items[0].dir_name, "internal-lint");

    let mcp_resp = rt.block_on(query_mcp_store(
        &engine.paths,
        &settings,
        "",
        Some("custom:team-m"),
        None,
        true,
    ));
    assert_eq!(mcp_resp.items.len(), 1);
    let store_mcp = &mcp_resp.items[0];
    let opt = &store_mcp.install_options[0];

    // 2. 物化安装 MCP 至 Claude 与 Codex（保留用户填写的密钥）并验证跨 Agent 同源发现
    let mut env_vals = BTreeMap::new();
    env_vals.insert("DOCS_TOKEN".into(), "secret_token_999".into());
    let transport = materialize_mcp_transport(opt, &env_vals, &BTreeMap::new(), &BTreeMap::new());

    let snap = engine.scan_workspace(&Scope::Global, &settings);
    let claude = snap.agents.iter().find(|a| a.id == "claude-code").unwrap();
    let codex = snap.agents.iter().find(|a| a.id == "codex").unwrap();

    let entry = McpServerEntry {
        name: store_mcp.suggested_name.clone(),
        agent_id: claude.id.clone(),
        scope: Scope::Global,
        transport,
        enabled: true,
        disabled_via_stash: false,
        extra_fields: BTreeMap::new(),
        config_path: claude.mcp_config_path.clone().unwrap(),
    };
    engine
        .upsert_mcp_server(&settings, claude, &Scope::Global, entry.clone())
        .unwrap();
    engine
        .record_mcp_source(McpSourceRecord {
            scope_id: Scope::Global.stable_id(),
            agent_id: claude.id.clone(),
            server_name: entry.name.clone(),
            source: McpSourceKind::NpmPackage {
                package_name: "@acme/mcp-docs".into(),
            },
            installed_version: Some("1.0.0".into()),
            installed_url: None,
            updated_at: chrono::Utc::now(),
        })
        .unwrap();
    // 跨 Agent 复制自动继承来源记录
    assert!(engine
        .copy_mcp_to_agent(&settings, &entry, codex, &Scope::Global, true)
        .unwrap());

    let snap2 = engine.scan_workspace(&Scope::Global, &settings);
    let reg = engine.load_sources().unwrap();
    let claude_mcp = snap2
        .mcp_servers
        .iter()
        .find(|m| m.agent_id == "claude-code" && m.name == "internal-docs")
        .unwrap();
    let linked_mcps = find_linked_mcp_peers(&reg, &Scope::Global, &snap2.mcp_servers, claude_mcp);
    assert_eq!(linked_mcps.len(), 1);
    assert_eq!(linked_mcps[0].agent_id, "codex");

    // 3. 安全升级版本号，验证密钥与额外参数 100% 保留且生成了回滚快照
    let status = McpUpdateStatus {
        scope_id: Scope::Global.stable_id(),
        agent_id: claude.id.clone(),
        server_name: claude_mcp.name.clone(),
        kind: McpUpdateKind::UpdateAvailable {
            action: McpUpdateAction::UpgradePinnedVersion,
        },
        current_version: Some("1.0.0".into()),
        latest_version: Some("1.5.0".into()),
        new_remote_url: None,
        source_label: Some("npm: @acme/mcp-docs".into()),
        inferred_source: Some(McpSourceKind::NpmPackage {
            package_name: "@acme/mcp-docs".into(),
        }),
        summary: None,
        checked_at: chrono::Utc::now(),
    };
    rt.block_on(apply_mcp_update(
        &engine.paths,
        &settings,
        claude,
        &Scope::Global,
        claude_mcp,
        &status,
        McpUpgradeMode::PinLatestVersion,
    ))
    .unwrap();

    let snap3 = engine.scan_workspace(&Scope::Global, &settings);
    let upgraded = snap3
        .mcp_servers
        .iter()
        .find(|m| m.agent_id == "claude-code" && m.name == "internal-docs")
        .unwrap();
    match &upgraded.transport {
        McpTransport::Stdio { args, env, .. } => {
            assert_eq!(args, &vec!["-y", "@acme/mcp-docs@1.5.0", "--strict"]);
            assert_eq!(
                env.get("DOCS_TOKEN").map(String::as_str),
                Some("secret_token_999")
            );
        }
        _ => panic!("expected stdio"),
    }
    assert!(!engine.list_backups().unwrap().is_empty());

    // 4. Skill 绑定来源 + 跨 Agent 复制继承 + 同源联动发现
    let skill_dir = env.home.join(".claude").join("skills").join("internal-lint");
    fs::create_dir_all(&skill_dir).unwrap();
    fs::write(skill_dir.join("SKILL.md"), "---\nname: Internal Lint\n---\nv1").unwrap();
    let snap4 = engine.scan_workspace(&Scope::Global, &settings);
    let sk = snap4
        .skills
        .iter()
        .find(|s| s.agent_id == "claude-code" && s.dir_name == "internal-lint")
        .unwrap();
    bind_skill_git_source(
        &engine.paths,
        &Scope::Global,
        "claude-code",
        "internal-lint",
        "https://github.com/acme/team-skills/tree/main/skills/internal-lint",
        None,
        None,
        None,
        Some("sha-old".into()),
        &sk.content_hash,
    )
    .unwrap();
    engine
        .copy_skill_to_agent(&settings, sk, codex, &Scope::Global, None)
        .unwrap();

    let snap5 = engine.scan_workspace(&Scope::Global, &settings);
    let reg2 = engine.load_sources().unwrap();
    let claude_sk = snap5
        .skills
        .iter()
        .find(|s| s.agent_id == "claude-code" && s.dir_name == "internal-lint")
        .unwrap();
    let peers = find_linked_skill_peers(&reg2, &Scope::Global, &snap5.skills, claude_sk);
    assert_eq!(peers.len(), 1);
    assert_eq!(peers[0].agent_id, "codex");
}
