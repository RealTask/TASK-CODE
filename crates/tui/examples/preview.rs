use ratatui::backend::TestBackend;
use ratatui::Terminal;
use taskcode_core::agent::AgentEvent;
use taskcode_safety::Mode;
use taskcode_tui::{draw, App, CommandItem, EntryKind, StatusInfo, ThemeKind};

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
        model: "claude-sonnet-4-5".into(),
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
    });
    app.on_agent_event(AgentEvent::ToolFinished {
        name: "read".into(),
        output: "line 1: pub fn draw()\nline 2: let palette = ...\nline 3: ...".into(),
        is_error: false,
    });
    app.on_agent_event(AgentEvent::ToolStarted {
        name: "bash".into(),
        summary: "cargo test --workspace".into(),
    });
    app.on_agent_event(AgentEvent::ToolFinished {
        name: "bash".into(),
        output: "test result: ok. 27 passed; 0 failed".into(),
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
}
