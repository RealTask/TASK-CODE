use crate::args::SessionsCmd;
use anyhow::{bail, Context, Result};
use std::path::Path;
use taskcode_core::session::Session;

/// Format Unix seconds as `YYYY-MM-DD HH:MM` in UTC without extra dependencies.
fn format_timestamp(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3600;
    let minute = (rem % 3600) / 60;
    // Howard Hinnant's civil_from_days algorithm.
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = y + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02} {hour:02}:{minute:02}")
}

fn valid_session_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

pub fn run(root: &Path, cmd: &SessionsCmd) -> Result<i32> {
    match cmd {
        SessionsCmd::List { json } => {
            let sessions = Session::list(root);
            if *json {
                let items: Vec<serde_json::Value> = sessions
                    .iter()
                    .map(|session| {
                        serde_json::json!({
                            "id": session.id,
                            "updated_at": session.updated_at,
                            "updated": format_timestamp(session.updated_at),
                            "model": session.model,
                            "messages": session.messages,
                        })
                    })
                    .collect();
                println!("{}", serde_json::to_string_pretty(&items)?);
            } else if sessions.is_empty() {
                println!("No saved sessions in this project.");
            } else {
                println!("{:<22} {:>6}  {:<18} UPDATED (UTC)", "ID", "MSGS", "MODEL");
                for session in &sessions {
                    println!(
                        "{:<22} {:>6}  {:<18} {}",
                        session.id,
                        session.messages,
                        session.model,
                        format_timestamp(session.updated_at)
                    );
                }
            }
            Ok(0)
        }
        SessionsCmd::Show { id, json } => {
            if !valid_session_id(id) {
                bail!("invalid session id `{id}`");
            }
            let path = Session::path_for(root, id);
            if !path.exists() {
                bail!("session `{id}` not found (try `taskcode sessions list`)");
            }
            let session = Session::load(&path).with_context(|| format!("load session {id}"))?;
            if *json {
                let value = serde_json::json!({
                    "meta": session.meta,
                    "messages": session.messages,
                });
                println!("{}", serde_json::to_string_pretty(&value)?);
            } else {
                println!("session {}", session.meta.id);
                println!("model    {}", session.meta.model);
                println!("mode     {}", session.meta.mode);
                println!("cwd      {}", session.meta.cwd);
                println!(
                    "updated  {} (UTC)",
                    format_timestamp(session.meta.updated_at)
                );
                println!("messages {}", session.messages.len());
                println!();
                print!(
                    "{}",
                    taskcode_core::context::render_transcript(&session.messages)
                );
            }
            Ok(0)
        }
        SessionsCmd::Delete { id } => {
            if !valid_session_id(id) {
                bail!("invalid session id `{id}`");
            }
            let path = Session::path_for(root, id);
            if !path.exists() {
                bail!("session `{id}` not found (try `taskcode sessions list`)");
            }
            std::fs::remove_file(&path).with_context(|| format!("delete {}", path.display()))?;
            println!("Deleted session {id}");
            Ok(0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_utc_timestamps() {
        assert_eq!(format_timestamp(0), "1970-01-01 00:00");
        assert_eq!(format_timestamp(1_700_000_000), "2023-11-14 22:13");
    }

    #[test]
    fn rejects_path_traversal_ids() {
        assert!(valid_session_id("1798577899-1234"));
        assert!(!valid_session_id("../secret"));
        assert!(!valid_session_id("a/b"));
        assert!(!valid_session_id(""));
    }
}
