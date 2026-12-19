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

    // 3. 手动备份与覆盖冲突恢复验证（已移除自动快照，改用手动全量备份保护与恢复）
    let snap3_enabled = engine.scan_workspace(&Scope::Global, &settings);
    let backup_summary = engine
        .create_manual_backup(&snap3_enabled, "v1 backup")
        .unwrap();
    assert!(backup_summary.entry_id.is_some());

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

    let backups = engine.list_manual_backups().unwrap();
    assert_eq!(backups.len(), 1);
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
        managed: false,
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
        managed: false,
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
    // 已移除自动滚动快照，普通更新不应静默堆积自动快照
    assert!(engine.list_backups().unwrap().is_empty());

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

#[test]
fn managed_hub_full_lifecycle_dedupe_toggle_sync_relink_and_disable() {
    use skills_manager_core::safety::{create_dir_link, is_symlink, read_link_target};
    use skills_manager_core::{ManagedConflictChoice, ManagedMigrationResolutions, SkillOrigin};

    let temp = tempfile::tempdir().unwrap();
    let env = EnvPaths::for_test(temp.path());
    let app_paths = AppPaths::with_root(temp.path().join(".skills-manager"));
    let mut engine = CoreEngine::with_paths(env.clone(), app_paths).unwrap();
    let settings = AppSettings::default();

    // 1. 准备多 Agent 存量 Skills（含同内容去重项、冲突差异项、禁用项、插件只读项、外部开发软链）
    let shared_md = "---\nname: Shared Helper\ndescription: Same everywhere\n---\nSame body\n";
    for agent_dir in [".claude", ".codex"] {
        let dir = env.home.join(agent_dir).join("skills").join("shared-helper");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("SKILL.md"), shared_md).unwrap();
    }

    // 冲突 Skill：claude=v1，codex=v2
    let rev_claude = env.home.join(".claude").join("skills").join("reviewer");
    let rev_codex = env.home.join(".codex").join("skills").join("reviewer");
    fs::create_dir_all(&rev_claude).unwrap();
    fs::create_dir_all(&rev_codex).unwrap();
    fs::write(rev_claude.join("SKILL.md"), "---\nname: Reviewer\n---\nclaude v1\n").unwrap();
    fs::write(rev_codex.join("SKILL.md"), "---\nname: Reviewer\n---\ncodex v2\n").unwrap();

    // 外部开发仓库软链（应跳过不搬迁）
    let ext_dev = temp.path().join("my-dev-repo").join("dev-skill");
    fs::create_dir_all(&ext_dev).unwrap();
    fs::write(ext_dev.join("SKILL.md"), "---\nname: Dev Skill\n---\nExternal repo\n").unwrap();
    let claude_ext_link = env.home.join(".claude").join("skills").join("dev-skill");
    create_dir_link(&ext_dev, &claude_ext_link).unwrap();

    // 插件只读 Skill（应跳过不搬迁）
    let plugin_sk = env
        .home
        .join(".claude")
        .join("plugins")
        .join("demo-plug")
        .join("skills")
        .join("plug-only");
    fs::create_dir_all(&plugin_sk).unwrap();
    fs::write(plugin_sk.join("SKILL.md"), "# Plug Only\n").unwrap();

    // Cursor 上创建一个目录以便检测
    fs::create_dir_all(env.home.join(".cursor").join("skills")).unwrap();

    // 2. 准备多 Agent 存量 MCP（含相同项 + 禁用项 + 冲突项）
    fs::write(
        env.home.join(".claude.json"),
        r#"{
  "theme": "dark",
  "mcpServers": {
    "memory": { "command": "npx", "args": ["-y", "@mcp/memory"] },
    "search": { "type": "http", "url": "https://old.example/mcp" }
  }
}"#,
    )
    .unwrap();
    fs::write(
        env.home.join(".codex").join("config.toml"),
        "# Codex comment\nmodel = \"o3\"\n\n[mcp_servers.memory]\ncommand = \"npx\"\nargs = [\"-y\", \"@mcp/memory\"]\n\n[mcp_servers.search]\nurl = \"https://new.example/mcp\"\n\n[mcp_servers.paused]\ncommand = \"uvx\"\nargs = [\"paused-mcp\"]\nenabled = false\n",
    )
    .unwrap();

    // 3. 预检迁移计划：应精准检测 1 Skill 冲突 + 1 MCP 冲突，跳过 1 外部软链与 1 插件只读 Skill
    let plan = engine.plan_managed_migration(&settings).unwrap();
    assert!(!plan.already_enabled);
    assert_eq!(plan.skipped_external_symlinks, 1);
    assert_eq!(plan.skipped_readonly_plugins, 1);
    assert_eq!(plan.skill_conflicts.len(), 1);
    assert_eq!(plan.skill_conflicts[0].dir_name, "reviewer");
    assert_eq!(plan.mcp_conflicts.len(), 1);
    assert_eq!(plan.mcp_conflicts[0].name, "search");

    // 4. 选定保留 Codex 版本执行开启托管
    let mut res = ManagedMigrationResolutions::default();
    res.skills.insert(
        "reviewer".into(),
        ManagedConflictChoice::KeepAgent("codex".into()),
    );
    res.mcps.insert(
        "search".into(),
        ManagedConflictChoice::KeepAgent("codex".into()),
    );
    let report = engine.apply_managed_migration(&settings, &plan, &res).unwrap();
    assert!(report.backup_id.is_some());
    assert!(engine.is_managed_mode_enabled());
    assert!(report.skill_links_created >= 4);

    // 验证中心仓实体落盘 + Agent 目录为软链/Junction + 冲突已对齐到 Codex 版本
    assert!(engine
        .paths
        .managed_skills_dir()
        .join("shared-helper")
        .join("SKILL.md")
        .is_file());
    assert!(engine
        .paths
        .managed_skills_dir()
        .join("reviewer")
        .join("SKILL.md")
        .is_file());
    assert!(is_symlink(&rev_claude));
    assert!(is_symlink(&rev_codex));
    assert!(fs::read_to_string(rev_claude.join("SKILL.md"))
        .unwrap()
        .contains("codex v2"));
    // 外部开发软链仍指向原始外部仓库
    assert!(is_symlink(&claude_ext_link));
    assert!(!read_link_target(&claude_ext_link)
        .unwrap()
        .starts_with(engine.paths.managed_skills_dir()));

    // 验证 MCP 中心仓 JSON 与跨格式同步
    assert!(engine.paths.managed_mcp_dir().join("memory.json").is_file());
    assert!(engine.paths.managed_mcp_dir().join("search.json").is_file());
    assert!(engine.paths.managed_mcp_dir().join("paused.json").is_file());
    let claude_json = fs::read_to_string(env.home.join(".claude.json")).unwrap();
    assert!(claude_json.contains("\"theme\": \"dark\""));
    assert!(claude_json.contains("https://new.example/mcp"));
    let codex_toml = fs::read_to_string(env.home.join(".codex").join("config.toml")).unwrap();
    assert!(codex_toml.contains("# Codex comment"));
    assert!(!codex_toml.contains("[mcp_servers.paused]"));

    // 5. 测试 Skill 启停 = 删除/重建软链，且中心实体与其余 Agent 不受影响
    let snap = engine.scan_workspace(&Scope::Global, &settings);
    assert!(snap.managed.enabled);
    let claude_rev = snap
        .skills
        .iter()
        .find(|s| s.agent_id == "claude-code" && s.dir_name == "reviewer")
        .unwrap();
    assert!(matches!(claude_rev.origin, SkillOrigin::Managed { .. }));
    assert!(claude_rev.enabled);

    engine.toggle_skill(claude_rev, false).unwrap();
    assert!(!rev_claude.exists() && !is_symlink(&rev_claude));
    assert!(is_symlink(&rev_codex)); // Codex 软链不受影响
    assert!(engine
        .paths
        .managed_skills_dir()
        .join("reviewer")
        .join("SKILL.md")
        .is_file());

    let snap_off = engine.scan_workspace(&Scope::Global, &settings);
    let claude_rev_off = snap_off
        .skills
        .iter()
        .find(|s| s.agent_id == "claude-code" && s.dir_name == "reviewer")
        .unwrap();
    assert!(!claude_rev_off.enabled);
    engine.toggle_skill(claude_rev_off, true).unwrap();
    assert!(is_symlink(&rev_claude));

    // 6. 测试 MCP 单点编辑自动同步到所有已启用 Agent（且不误启已禁用的 Agent）
    let claude_agent = snap
        .agents
        .iter()
        .find(|a| a.id == "claude-code")
        .unwrap()
        .clone();
    let codex_agent = snap
        .agents
        .iter()
        .find(|a| a.id == "codex")
        .unwrap()
        .clone();
    let cursor_agent = snap
        .agents
        .iter()
        .find(|a| a.id == "cursor")
        .unwrap()
        .clone();

    let updated_mem = McpServerEntry {
        name: "memory".into(),
        agent_id: claude_agent.id.clone(),
        scope: Scope::Global,
        transport: McpTransport::Stdio {
            command: "npx".into(),
            args: vec!["-y".into(), "@mcp/memory@2.0.0".into()],
            env: BTreeMap::new(),
            cwd: None,
        },
        enabled: true,
        disabled_via_stash: false,
        managed: true,
        extra_fields: BTreeMap::new(),
        config_path: claude_agent.mcp_config_path.clone().unwrap(),
    };
    engine
        .upsert_mcp_server(&settings, &claude_agent, &Scope::Global, updated_mem)
        .unwrap();
    let codex_toml_after = fs::read_to_string(env.home.join(".codex").join("config.toml")).unwrap();
    assert!(codex_toml_after.contains("@mcp/memory@2.0.0"));

    // 禁用 Codex 的 memory -> 从 Codex TOML 移除，但扫描仍可见且中心仓完好
    engine
        .toggle_mcp_server(&settings, &codex_agent, &Scope::Global, "memory", false)
        .unwrap();
    let codex_toml_dis = fs::read_to_string(env.home.join(".codex").join("config.toml")).unwrap();
    assert!(!codex_toml_dis.contains("[mcp_servers.memory]"));
    let snap_m = engine.scan_workspace(&Scope::Global, &settings);
    let codex_mem = snap_m
        .mcp_servers
        .iter()
        .find(|m| m.agent_id == "codex" && m.name == "memory")
        .unwrap();
    assert!(!codex_mem.enabled && codex_mem.managed);

    // 7. 跨 Agent 安装到 Cursor -> 自动建软链而非复制实体；项目作用域保持真实实体目录
    let claude_shared = snap_m
        .skills
        .iter()
        .find(|s| s.agent_id == "claude-code" && s.dir_name == "shared-helper")
        .unwrap();
    let out_cur = engine
        .copy_skill_to_agent(&settings, claude_shared, &cursor_agent, &Scope::Global, None)
        .unwrap();
    assert!(matches!(out_cur, CopyOutcome::Installed { .. }));
    assert!(is_symlink(
        &env.home.join(".cursor").join("skills").join("shared-helper")
    ));

    let proj_root = temp.path().join("team-repo");
    fs::create_dir_all(proj_root.join(".claude").join("skills")).unwrap();
    let proj_claude = engine
        .discover_agents(&Scope::Project(proj_root.clone()), &settings)
        .into_iter()
        .find(|a| a.id == "claude-code")
        .unwrap();
    engine
        .copy_skill_to_agent(
            &settings,
            claude_shared,
            &proj_claude,
            &Scope::Project(proj_root.clone()),
            None,
        )
        .unwrap();
    let proj_sk_dir = proj_root.join(".claude").join("skills").join("shared-helper");
    assert!(proj_sk_dir.join("SKILL.md").is_file());
    assert!(!is_symlink(&proj_sk_dir));

    // 8. 切换自定义数据目录时，自动迁移中心仓并重指向所有软链/Junction
    let new_data_root = temp.path().join("moved-data-dir");
    skills_manager_core::migrate_data_dir(&engine.paths, &new_data_root).unwrap();
    engine.paths = AppPaths::with_root(new_data_root.clone());
    let relinked = skills_manager_core::managed::relink_all_managed_skills(&engine.paths).unwrap();
    assert!(relinked >= 4);
    assert!(read_link_target(&rev_claude)
        .unwrap()
        .to_string_lossy()
        .to_ascii_lowercase()
        .contains("moved-data-dir"));

    // 9. 关闭托管模式：自动备份并实体化还原所有 Skills 与禁用 MCP
    let disable_rep = engine.disable_managed_mode(&settings).unwrap();
    assert!(disable_rep.backup_id.is_some());
    assert!(!engine.is_managed_mode_enabled());
    assert!(!is_symlink(&rev_claude) && rev_claude.join("SKILL.md").is_file());
    assert!(!is_symlink(&rev_codex) && rev_codex.join("SKILL.md").is_file());
    // Codex 原生禁用项 memory & paused 均还原回 config.toml 的 enabled = false
    let codex_toml_final = fs::read_to_string(env.home.join(".codex").join("config.toml")).unwrap();
    assert!(codex_toml_final.contains("[mcp_servers.memory]"));
    assert!(codex_toml_final.contains("enabled = false"));
}

#[test]
fn managed_hub_conflict_resolution_split_all_preserves_variants() {
    use skills_manager_core::safety::is_symlink;
    use skills_manager_core::{ManagedConflictChoice, ManagedMigrationResolutions};

    let temp = tempfile::tempdir().unwrap();
    let env = EnvPaths::for_test(temp.path());
    let app_paths = AppPaths::with_root(temp.path().join(".skills-manager"));
    let engine = CoreEngine::with_paths(env.clone(), app_paths).unwrap();
    let settings = AppSettings::default();

    let s1 = env.home.join(".claude").join("skills").join("linter");
    let s2 = env.home.join(".codex").join("skills").join("linter");
    fs::create_dir_all(&s1).unwrap();
    fs::create_dir_all(&s2).unwrap();
    fs::write(s1.join("SKILL.md"), "---\nname: Linter\n---\nVariant A\n").unwrap();
    fs::write(s2.join("SKILL.md"), "---\nname: Linter\n---\nVariant B\n").unwrap();

    fs::write(
        env.home.join(".claude.json"),
        r#"{"mcpServers":{"api":{"type":"http","url":"https://a.example/mcp"}}}"#,
    )
    .unwrap();
    fs::write(
        env.home.join(".codex").join("config.toml"),
        "[mcp_servers.api]\nurl = \"https://b.example/mcp\"\n",
    )
    .unwrap();

    let plan = engine.plan_managed_migration(&settings).unwrap();
    assert_eq!(plan.skill_conflicts.len(), 1);
    assert_eq!(plan.mcp_conflicts.len(), 1);

    let mut res = ManagedMigrationResolutions::default();
    res.skills
        .insert("linter".into(), ManagedConflictChoice::SplitAll);
    res.mcps
        .insert("api".into(), ManagedConflictChoice::SplitAll);

    let rep = engine.apply_managed_migration(&settings, &plan, &res).unwrap();
    assert_eq!(rep.skills_canonical, 2);
    assert_eq!(rep.mcps_canonical, 2);

    // 两个变体均完整保留，零覆盖
    let snap = engine.scan_workspace(&Scope::Global, &settings);
    let claude_sk = snap
        .skills
        .iter()
        .find(|s| s.agent_id == "claude-code")
        .unwrap();
    let codex_sk = snap.skills.iter().find(|s| s.agent_id == "codex").unwrap();
    assert_ne!(claude_sk.dir_name, codex_sk.dir_name);
    assert!(is_symlink(&claude_sk.path));
    assert!(is_symlink(&codex_sk.path));
    assert!(fs::read_to_string(claude_sk.skill_md_path())
        .unwrap()
        .contains("Variant A"));
    assert!(fs::read_to_string(codex_sk.skill_md_path())
        .unwrap()
        .contains("Variant B"));

    let claude_mcp = snap
        .mcp_servers
        .iter()
        .find(|m| m.agent_id == "claude-code")
        .unwrap();
    let codex_mcp = snap
        .mcp_servers
        .iter()
        .find(|m| m.agent_id == "codex")
        .unwrap();
    assert_ne!(claude_mcp.name, codex_mcp.name);
    assert_eq!(claude_mcp.transport.summary(), "https://a.example/mcp");
    assert_eq!(codex_mcp.transport.summary(), "https://b.example/mcp");
}

#[test]
fn managed_hub_unified_all_agents_toggle_and_delete() {
    use skills_manager_core::safety::is_symlink;
    use skills_manager_core::ManagedMigrationResolutions;

    let temp = tempfile::tempdir().unwrap();
    let env = EnvPaths::for_test(temp.path());
    let app_paths = AppPaths::with_root(temp.path().join(".skills-manager"));
    let engine = CoreEngine::with_paths(env.clone(), app_paths).unwrap();
    let settings = AppSettings::default();

    // 初始化 3 个 Agent（Claude / Codex / Cursor），仅 Claude 有初始 Skill 与 MCP
    let sk_dir = env.home.join(".claude").join("skills").join("uni-skill");
    fs::create_dir_all(&sk_dir).unwrap();
    fs::write(sk_dir.join("SKILL.md"), "---\nname: Uni Skill\n---\nHello\n").unwrap();
    fs::create_dir_all(env.home.join(".codex").join("skills")).unwrap();
    fs::create_dir_all(env.home.join(".cursor").join("skills")).unwrap();
    fs::write(
        env.home.join(".claude.json"),
        r#"{"mcpServers":{"uni-mcp":{"command":"npx","args":["-y","uni-mcp"]}}}"#,
    )
    .unwrap();

    let plan = engine.plan_managed_migration(&settings).unwrap();
    engine
        .apply_managed_migration(&settings, &plan, &ManagedMigrationResolutions::default())
        .unwrap();

    // 1. 一键全端启用 Skill -> Claude / Codex / Cursor 全部自动建软链
    engine
        .set_skill_enabled_all_agents(&settings, &Scope::Global, "uni-skill", true)
        .unwrap();
    assert!(is_symlink(&env.home.join(".claude/skills/uni-skill")));
    assert!(is_symlink(&env.home.join(".codex/skills/uni-skill")));
    assert!(is_symlink(&env.home.join(".cursor/skills/uni-skill")));

    // 2. 一键全端禁用 Skill -> 所有 Agent 软链均移除，中心仓实体完好
    engine
        .set_skill_enabled_all_agents(&settings, &Scope::Global, "uni-skill", false)
        .unwrap();
    assert!(!is_symlink(&env.home.join(".claude/skills/uni-skill")));
    assert!(!is_symlink(&env.home.join(".codex/skills/uni-skill")));
    assert!(!is_symlink(&env.home.join(".cursor/skills/uni-skill")));
    assert!(engine
        .paths
        .managed_skills_dir()
        .join("uni-skill")
        .join("SKILL.md")
        .is_file());

    // 3. 一键全端启用 MCP -> Claude JSON + Codex TOML + Cursor JSON 全部自动写入
    engine
        .set_mcp_enabled_all_agents(&settings, &Scope::Global, "uni-mcp", true)
        .unwrap();
    assert!(fs::read_to_string(env.home.join(".codex/config.toml"))
        .unwrap()
        .contains("[mcp_servers.uni-mcp]"));
    assert!(fs::read_to_string(env.home.join(".cursor/mcp.json"))
        .unwrap()
        .contains("\"uni-mcp\""));

    // 4. 一键跨全端统一删除 Skill 与 MCP（清所有 Agent + 中心仓实体）
    engine
        .set_skill_enabled_all_agents(&settings, &Scope::Global, "uni-skill", true)
        .unwrap();
    engine
        .delete_skill_across_all_agents(&settings, &Scope::Global, "uni-skill", true)
        .unwrap();
    assert!(!engine.paths.managed_skills_dir().join("uni-skill").exists());
    assert!(!env.home.join(".claude/skills/uni-skill").exists());
    assert!(!env.home.join(".codex/skills/uni-skill").exists());
    assert!(!env.home.join(".cursor/skills/uni-skill").exists());

    engine
        .delete_mcp_across_all_agents(&settings, &Scope::Global, "uni-mcp", true)
        .unwrap();
    assert!(!engine.paths.managed_mcp_dir().join("uni-mcp.json").exists());
    assert!(!fs::read_to_string(env.home.join(".claude.json"))
        .unwrap()
        .contains("\"uni-mcp\""));
    assert!(!fs::read_to_string(env.home.join(".codex/config.toml"))
        .unwrap()
        .contains("[mcp_servers.uni-mcp]"));
    assert!(!fs::read_to_string(env.home.join(".cursor/mcp.json"))
        .unwrap()
        .contains("\"uni-mcp\""));
}

#[test]
fn managed_install_local_conflict_does_not_leak_orphan_into_hub() {
    use skills_manager_core::{CopyOutcome, ManagedMigrationResolutions};

    let temp = tempfile::tempdir().unwrap();
    let env = EnvPaths::for_test(temp.path());
    let app_paths = AppPaths::with_root(temp.path().join(".skills-manager"));
    let engine = CoreEngine::with_paths(env.clone(), app_paths).unwrap();
    let settings = AppSettings::default();

    fs::create_dir_all(env.home.join(".claude").join("skills")).unwrap();
    let plan = engine.plan_managed_migration(&settings).unwrap();
    engine
        .apply_managed_migration(&settings, &plan, &ManagedMigrationResolutions::default())
        .unwrap();

    // 在 Claude 目录外部写入一个未纳管的本地同名 Skill（v1）
    let local_skill = env.home.join(".claude").join("skills").join("orphan-check");
    fs::create_dir_all(&local_skill).unwrap();
    fs::write(local_skill.join("SKILL.md"), "---\nname: Local v1\n---\nv1").unwrap();

    // 准备待安装的外部源目录（v2）
    let incoming = temp.path().join("incoming").join("orphan-check");
    fs::create_dir_all(&incoming).unwrap();
    fs::write(incoming.join("SKILL.md"), "---\nname: Incoming v2\n---\nv2").unwrap();

    let claude = engine
        .discover_detected_agents(&Scope::Global, &settings)
        .into_iter()
        .find(|a| a.id == "claude-code")
        .unwrap();

    let out = engine
        .copy_skill_dir_to_agent(
            &settings,
            &incoming,
            "orphan-check",
            &claude,
            &Scope::Global,
            None,
        )
        .unwrap();
    assert!(matches!(out, CopyOutcome::Conflict { .. }));
    assert!(
        !engine.paths.managed_skills_dir().join("orphan-check").exists(),
        "conflict before user confirmation must not leak an orphan entity into managed hub"
    );
}

#[test]
fn managed_hub_manual_mcp_file_can_be_enabled_for_all_agents() {
    use skills_manager_core::{ManagedMcpFile, ManagedMigrationResolutions};

    let temp = tempfile::tempdir().unwrap();
    let env = EnvPaths::for_test(temp.path());
    let app_paths = AppPaths::with_root(temp.path().join(".skills-manager"));
    let engine = CoreEngine::with_paths(env.clone(), app_paths).unwrap();
    let settings = AppSettings::default();

    fs::create_dir_all(env.home.join(".claude").join("skills")).unwrap();
    fs::create_dir_all(env.home.join(".codex").join("skills")).unwrap();
    let plan = engine.plan_managed_migration(&settings).unwrap();
    engine
        .apply_managed_migration(&settings, &plan, &ManagedMigrationResolutions::default())
        .unwrap();

    // 用户手动放入 `<data_dir>/mcp/manual-hub.json`
    let manual_def = ManagedMcpFile {
        name: "manual-hub".into(),
        transport: McpTransport::Http {
            url: "https://manual.example.com/mcp".into(),
            headers: BTreeMap::new(),
        },
        updated_at: chrono::Utc::now(),
    };
    skills_manager_core::managed::save_managed_mcp_file(
        &engine.paths,
        "manual-hub.json",
        &manual_def,
    )
    .unwrap();

    let count = engine
        .set_mcp_enabled_all_agents(&settings, &Scope::Global, "manual-hub", true)
        .unwrap();
    assert_eq!(count, 2, "manual hub MCP file should enable across both detected agents");
    assert!(fs::read_to_string(env.home.join(".claude.json"))
        .unwrap()
        .contains("manual-hub"));
    assert!(fs::read_to_string(env.home.join(".codex/config.toml"))
        .unwrap()
        .contains("[mcp_servers.manual-hub]"));
}

#[test]
fn managed_create_template_for_multiple_agents_succeeds() {
    use skills_manager_core::safety::is_symlink;
    use skills_manager_core::ManagedMigrationResolutions;

    let temp = tempfile::tempdir().unwrap();
    let env = EnvPaths::for_test(temp.path());
    let app_paths = AppPaths::with_root(temp.path().join(".skills-manager"));
    let engine = CoreEngine::with_paths(env.clone(), app_paths).unwrap();
    let settings = AppSettings::default();

    fs::create_dir_all(env.home.join(".claude").join("skills")).unwrap();
    fs::create_dir_all(env.home.join(".codex").join("skills")).unwrap();
    let plan = engine.plan_managed_migration(&settings).unwrap();
    engine
        .apply_managed_migration(&settings, &plan, &ManagedMigrationResolutions::default())
        .unwrap();

    let agents = engine.discover_detected_agents(&Scope::Global, &settings);
    let claude = agents.iter().find(|a| a.id == "claude-code").unwrap();
    let codex = agents.iter().find(|a| a.id == "codex").unwrap();

    engine
        .create_skill_template_in_scope(&Scope::Global, claude, "multi-tpl", "Multi Tpl", "Desc")
        .unwrap();
    engine
        .create_skill_template_in_scope(&Scope::Global, codex, "multi-tpl", "Multi Tpl", "Desc")
        .unwrap();

    assert!(is_symlink(&env.home.join(".claude/skills/multi-tpl")));
    assert!(is_symlink(&env.home.join(".codex/skills/multi-tpl")));
}
