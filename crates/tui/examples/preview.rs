use ratatui::backend::TestBackend;
use ratatui::Terminal;
use taskcode_core::agent::{AgentEvent, FileChangeKind, ToolFileChange};
use taskcode_safety::Mode;
use taskcode_tui::{draw, App, CommandItem, EntryKind, ProviderEntry, StatusInfo, ThemeKind};

fn render(app: &App, w: u16, h: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
    terminal.draw(|f| draw(f, app)).unwrap();
    let buf = terminal.backend().buffer();
    (0..buf.area.height)
        .map(|y| {
            (0..buf.area.width)
                .map(|x| buf[(x, y)].symbol())
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn base() -> App {
    let status = StatusInfo {
        model: "taskcode-default".into(),
        mode: Mode::Ask,
        context_pct: 38,
        input_tokens: 18420,
        output_tokens: 3120,
        cost_usd: 0.0842,
        branch: Some("main".into()),
    };
    let mut app = App::new(ThemeKind::Dark, false, status);
    app.set_commands(vec![
        CommandItem::new("help", "show all commands and shortcuts", ""),
        CommandItem::new("model", "show or switch the model", "[name]"),
        CommandItem::new("mode", "set permission mode", "[mode]"),
    ]);
    app.set_files(vec!["src/main.rs".into(), "README.md".into()]);
    app
}

fn main() {
    println!("=== WELCOME ===");
    println!("{}", render(&base(), 100, 28));

    let mut app = base();
    app.push_entry(
        EntryKind::User,
        "Add a **markdown** renderer and show me `cargo test` output",
    );
    app.on_agent_event(AgentEvent::ToolStarted {
        name: "read".into(),
        summary: "crates/tui/src/ui.rs".into(),
        file: None,
    });
    app.on_agent_event(AgentEvent::ToolFinished {
        name: "read".into(),
        output: "line 1: pub fn draw()\nline 2: let palette = ...\nline 3: ...".into(),
        is_error: false,
    });
    app.on_agent_event(AgentEvent::ToolStarted {
        name: "bash".into(),
        summary: "cargo test --workspace".into(),
        file: None,
    });
    app.on_agent_event(AgentEvent::ToolFinished {
        name: "bash".into(),
        output: "test result: ok. 27 passed; 0 failed".into(),
        is_error: false,
    });
    app.on_agent_event(AgentEvent::ToolStarted {
        name: "write_file".into(),
        summary: "src/hello.rs".into(),
        file: Some(ToolFileChange {
            path: "src/hello.rs".into(),
            kind: FileChangeKind::Create,
            old: String::new(),
            new: "fn main() {\n    println!(\"hello from TASK CODE\");\n}\n".into(),
        }),
    });
    app.on_agent_event(AgentEvent::ToolFinished {
        name: "write_file".into(),
        output: "Wrote 47 bytes (3 lines) to src/hello.rs".into(),
        is_error: false,
    });
    app.on_agent_event(AgentEvent::TextDelta("# Done\n\nImplemented `markdown.rs` with **styled spans**.\n\n```rust\nfn main() {\n    println!(\"hello\");\n}\n```\n\n- Fast rendering\n- Clean diffs".into()));
    app.on_agent_event(AgentEvent::Idle);
    app.todos = vec![
        taskcode_tools::TodoItem {
            content: "Add renderer".into(),
            status: "completed".into(),
        },
        taskcode_tools::TodoItem {
            content: "Verify tests".into(),
            status: "in_progress".into(),
        },
        taskcode_tools::TodoItem {
            content: "Update docs".into(),
            status: "pending".into(),
        },
    ];
    app.show_todos = true;
    app.set_input("Looks great, can you add /help?");
    println!("=== CONVERSATION ===");
    println!("{}", render(&app, 110, 30));

    let (tx, _rx) = tokio::sync::oneshot::channel();
    app.on_agent_event(AgentEvent::ApprovalRequest {
        tool: "bash".into(),
        summary: "cargo fmt --all".into(),
        args: serde_json::json!({"command": "cargo fmt --all", "timeout_ms": 120000}),
        reason: Some("Formatting source files".into()),
        respond: tx,
    });
    println!("=== APPROVAL ===");
    println!("{}", render(&app, 100, 28));

    app.approval = None;
    app.set_input("/mo");
    println!("=== COMPLETION ===");
    println!("{}", render(&app, 100, 28));

    app.completion = None;
    app.open_help();
    println!("=== HELP ===");
    println!("{}", render(&app, 100, 28));

    // Provider manager: list and custom OpenAI-compatible setup form.
    app.close_overlay();
    app.open_provider_manager(vec![
        ProviderEntry {
            kind: "anthropic".into(),
            label: "Anthropic (Claude)".into(),
            description: "Claude models through the native Anthropic Messages API.".into(),
            base_url: "https://api.anthropic.com".into(),
            model: "taskcode-default".into(),
            default_model: "claude-sonnet-4-5".into(),
            api_key_env: "ANTHROPIC_API_KEY".into(),
            key_source: "env".into(),
            active: false,
            custom: false,
            requires_key: true,
            api_style: "anthropic".into(),
            context_tokens: 200_000,
            input_cost_per_mtok: 3.0,
            output_cost_per_mtok: 15.0,
        },
        ProviderEntry {
            kind: "openai".into(),
            label: "OpenAI".into(),
            description: "GPT models and any OpenAI-compatible endpoint.".into(),
            base_url: "https://api.openai.com/v1".into(),
            model: "gpt-4o".into(),
            default_model: "gpt-4o".into(),
            api_key_env: "OPENAI_API_KEY".into(),
            key_source: "saved".into(),
            active: true,
            custom: false,
            requires_key: true,
            api_style: "openai".into(),
            context_tokens: 128_000,
            input_cost_per_mtok: 2.5,
            output_cost_per_mtok: 10.0,
        },
        ProviderEntry {
            kind: "deepseek".into(),
            label: "DeepSeek".into(),
            description: "DeepSeek chat and reasoner models.".into(),
            base_url: "https://api.deepseek.com/v1".into(),
            model: "deepseek-chat".into(),
            default_model: "deepseek-chat".into(),
            api_key_env: "DEEPSEEK_API_KEY".into(),
            key_source: "".into(),
            active: false,
            custom: false,
            requires_key: true,
            api_style: "openai".into(),
            context_tokens: 64_000,
            input_cost_per_mtok: 0.27,
            output_cost_per_mtok: 1.1,
        },
        ProviderEntry {
            kind: "my-vllm".into(),
            label: "my-vllm".into(),
            description: "Custom OpenAI-compatible endpoint.".into(),
            base_url: "http://localhost:8000/v1".into(),
            model: "qwen2.5-coder".into(),
            default_model: "gpt-4o".into(),
            api_key_env: "LOCAL_VLLM_KEY".into(),
            key_source: "saved".into(),
            active: false,
            custom: true,
            requires_key: false,
            api_style: "openai".into(),
            context_tokens: 32_768,
            input_cost_per_mtok: 0.0,
            output_cost_per_mtok: 0.0,
        },
    ]);
    println!("=== PROVIDER ===");
    println!("{}", render(&app, 110, 30));
    app.provider_ui.open_add_custom();
    if let Some(form) = &mut app.provider_ui.form {
        form.fields[0] = "my-vllm".into();
        form.fields[1] = "http://localhost:8000/v1".into();
        form.fields[2] = "qwen2.5-coder".into();
        form.fields[3] = "sk-local-secret".into();
        form.set_focus(1);
    }
    println!("=== PROVIDER FORM ===");
    println!("{}", render(&app, 110, 30));
}
