use crate::agent::{Agent, AgentError, AgentEvent};
use crate::subagent;
use std::time::Duration;
use taskcode_llm::Message;
use taskcode_tools::misc::detect_test_command;
use taskcode_tools::shell::run_shell;

/// Commands that repeat work until a condition is met or a limit is hit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoopCommand {
    Loop { interval: Duration, prompt: String },
    Goal { prompt: String, check: String },
    Fix,
    ReviewLoop,
}

/// Parse `30s`, `5m`, `1h` or `500ms` into a duration.
pub fn parse_duration(input: &str) -> Option<Duration> {
    let s = input.trim().to_ascii_lowercase();
    let (num, unit) = if let Some(n) = s.strip_suffix("ms") {
        (n, "ms")
    } else if let Some(n) = s.strip_suffix('s') {
        (n, "s")
    } else if let Some(n) = s.strip_suffix('m') {
        (n, "m")
    } else {
        (s.strip_suffix('h')?, "h")
    };
    let value: u64 = num.trim().parse().ok()?;
    if value == 0 {
        return None;
    }
    Some(match unit {
        "ms" => Duration::from_millis(value),
        "s" => Duration::from_secs(value),
        "m" => Duration::from_secs(value * 60),
        "h" => Duration::from_secs(value * 3600),
        _ => return None,
    })
}

/// Parse `/loop`, `/goal`, `/fix` and `/review-loop` command lines.
pub fn parse_loop_command(input: &str) -> Option<LoopCommand> {
    let trimmed = input.trim();
    let (cmd, rest) = trimmed
        .split_once(char::is_whitespace)
        .unwrap_or((trimmed, ""));
    let rest = rest.trim();
    match cmd {
        "/loop" => {
            let (interval_str, prompt) = rest.split_once(char::is_whitespace)?;
            let interval = parse_duration(interval_str)?;
            let prompt = prompt.trim();
            if prompt.is_empty() {
                return None;
            }
            Some(LoopCommand::Loop {
                interval,
                prompt: prompt.to_string(),
            })
        }
        "/goal" => parse_goal(rest),
        "/fix" => Some(LoopCommand::Fix),
        "/review-loop" => Some(LoopCommand::ReviewLoop),
        _ => None,
    }
}

fn parse_goal(rest: &str) -> Option<LoopCommand> {
    let (prompt, check) = if let Some((before, after)) = rest.split_once("--check") {
        let check = after.trim().trim_start_matches('=').trim();
        let check = if (check.starts_with('"') && check.ends_with('"') && check.len() >= 2)
            || (check.starts_with('\'') && check.ends_with('\'') && check.len() >= 2)
        {
            check[1..check.len() - 1].to_string()
        } else {
            check.to_string()
        };
        (before.trim(), check)
    } else {
        return None;
    };
    if prompt.is_empty() || check.is_empty() {
        return None;
    }
    Some(LoopCommand::Goal {
        prompt: prompt.to_string(),
        check,
    })
}

impl Agent {
    /// `/loop <interval> <prompt>`: repeat the prompt on a timer, up to `max_rounds`.
    pub async fn run_loop_command(
        &mut self,
        interval: Duration,
        prompt: &str,
        max_rounds: u32,
    ) -> Result<String, AgentError> {
        let max_rounds = max_rounds.max(1);
        for round in 1..=max_rounds {
            if self.cancel.is_cancelled() {
                return Err(AgentError::Cancelled);
            }
            self.emit(AgentEvent::Info(format!(
                "loop round {round}/{max_rounds} (cost so far ${:.4})",
                self.budget.cost_usd
            )));
            let text = self.run_prompt(prompt).await?;
            if round == max_rounds {
                return Ok(text);
            }
            tokio::select! {
                _ = tokio::time::sleep(interval) => {}
                _ = self.cancel.cancelled() => return Err(AgentError::Cancelled),
            }
        }
        unreachable!("loop always returns inside the round loop")
    }

    /// `/goal <prompt> --check "<command>"`: repeat until the check exits 0 or the round limit is hit.
    pub async fn run_goal(
        &mut self,
        prompt: &str,
        check_cmd: &str,
        max_rounds: u32,
    ) -> Result<String, AgentError> {
        let max_rounds = max_rounds.max(1);
        let mut last_failure = String::new();
        for round in 1..=max_rounds {
            if self.cancel.is_cancelled() {
                return Err(AgentError::Cancelled);
            }
            self.emit(AgentEvent::Info(format!(
                "goal round {round}/{max_rounds} (check: {check_cmd}, cost so far ${:.4})",
                self.budget.cost_usd
            )));
            let round_prompt = if round == 1 {
                prompt.to_string()
            } else {
                format!(
                    "{prompt}\n\nThe check `{check_cmd}` still fails. Output:\n{}\n\nFix the cause and try again.",
                    taskcode_tools::truncate_output(&last_failure, 6000)
                )
            };
            let _ = self.run_prompt(&round_prompt).await?;
            let (code, output) = run_shell(&self.ctx, check_cmd, 120_000)
                .await
                .map_err(|e| AgentError::Other(e.to_string()))?;
            if code == Some(0) {
                self.emit(AgentEvent::Info(format!(
                    "goal check passed in round {round}"
                )));
                return Ok(self.last_text.clone());
            }
            last_failure = output;
        }
        Err(AgentError::Limit(crate::budget::LimitExceeded {
            kind: crate::budget::LimitKind::Turns,
            message: format!(
                "goal check `{check_cmd}` did not pass after {max_rounds} rounds. Last output:\n{}",
                taskcode_tools::truncate_output(&last_failure, 3000)
            ),
        }))
    }

    /// `/fix`: run tests, let the agent fix failures, repeat until green or the round limit.
    pub async fn run_fix(&mut self, max_rounds: u32) -> Result<String, AgentError> {
        let max_rounds = max_rounds.max(1);
        let command = detect_test_command(&self.root).ok_or_else(|| {
            AgentError::Other("could not detect a test command for this project".into())
        })?;
        let mut last_output = String::new();
        for round in 1..=max_rounds {
            if self.cancel.is_cancelled() {
                return Err(AgentError::Cancelled);
            }
            let (code, output) = run_shell(&self.ctx, &command, 300_000)
                .await
                .map_err(|e| AgentError::Other(e.to_string()))?;
            if code == Some(0) {
                self.emit(AgentEvent::Info(format!(
                    "tests pass (`{command}`) after {} round(s)",
                    round - 1
                )));
                return Ok(format!("Tests pass (`{command}`)."));
            }
            last_output = output;
            self.emit(AgentEvent::Info(format!(
                "fix round {round}/{max_rounds}: tests failed, asking the model to fix"
            )));
            let prompt = format!(
                "The test command `{command}` failed. Fix the underlying cause without deleting or weakening tests.\n\nOutput:\n{}",
                taskcode_tools::truncate_output(&last_output, 8000)
            );
            let _ = self.run_prompt(&prompt).await?;
        }
        Err(AgentError::Limit(crate::budget::LimitExceeded {
            kind: crate::budget::LimitKind::Turns,
            message: format!(
                "tests still fail after {max_rounds} fix rounds. Last output:\n{}",
                taskcode_tools::truncate_output(&last_output, 3000)
            ),
        }))
    }

    /// `/review-loop`: a read-only subagent reviews the diff; the main agent fixes findings, at most 3 rounds.
    pub async fn run_review_loop(&mut self, max_rounds: u32) -> Result<String, AgentError> {
        let max_rounds = max_rounds.clamp(1, 3);
        let mut last_review = String::new();
        for round in 1..=max_rounds {
            if self.cancel.is_cancelled() {
                return Err(AgentError::Cancelled);
            }
            self.emit(AgentEvent::Info(format!(
                "review round {round}/{max_rounds}"
            )));
            let diff = self.collect_diff().await;
            if diff.trim().is_empty() {
                return Ok("Nothing to review: no diff found.".into());
            }
            let review = subagent::run_subagent(
                self.provider.clone(),
                self.ctx.clone(),
                &format!(
                    "Review the following changes for correctness, bugs, security and missing tests. List concrete issues with file and fix. If there are no real issues, reply with exactly LGTM.\n\n{diff}"
                ),
                6,
            )
            .await
            .map_err(AgentError::Other)?;
            if review.trim().eq_ignore_ascii_case("LGTM")
                || review.trim().to_ascii_lowercase().starts_with("lgtm")
            {
                self.emit(AgentEvent::Info("review passed".into()));
                return Ok(review);
            }
            last_review = review.clone();
            let prompt = format!("A reviewer found these issues in your changes:\n\n{review}\n\nFix them, then verify. Do not argue with valid findings.");
            let _ = self.run_prompt(&prompt).await?;
        }
        Ok(format!(
            "Review loop finished after {max_rounds} rounds. Last review:\n{last_review}"
        ))
    }

    async fn collect_diff(&self) -> String {
        let mut parts = Vec::new();
        for args in [vec!["diff"], vec!["diff", "--staged"]] {
            if let Ok(out) = tokio::process::Command::new("git")
                .arg("-C")
                .arg(&self.root)
                .args(&args)
                .output()
                .await
            {
                let text = String::from_utf8_lossy(&out.stdout);
                if !text.trim().is_empty() {
                    parts.push(text.to_string());
                }
            }
        }
        if parts.is_empty() {
            // Fall back to the recent conversation when there is no git diff.
            let recent: Vec<Message> = self.messages.iter().rev().take(6).cloned().collect();
            let mut recent = recent;
            recent.reverse();
            parts.push(crate::context::render_transcript(&recent));
        }
        taskcode_tools::truncate_output(&parts.join("\n"), 40_000)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_durations() {
        assert_eq!(parse_duration("30s"), Some(Duration::from_secs(30)));
        assert_eq!(parse_duration("5m"), Some(Duration::from_secs(300)));
        assert_eq!(parse_duration("2h"), Some(Duration::from_secs(7200)));
        assert_eq!(parse_duration("250ms"), Some(Duration::from_millis(250)));
        assert_eq!(parse_duration("0s"), None);
        assert_eq!(parse_duration("soon"), None);
    }

    #[test]
    fn parses_loop_commands() {
        assert_eq!(
            parse_loop_command("/loop 30s check the build"),
            Some(LoopCommand::Loop {
                interval: Duration::from_secs(30),
                prompt: "check the build".into()
            })
        );
        assert_eq!(
            parse_loop_command("/goal make tests pass --check \"cargo test\""),
            Some(LoopCommand::Goal {
                prompt: "make tests pass".into(),
                check: "cargo test".into()
            })
        );
        assert_eq!(parse_loop_command("/fix"), Some(LoopCommand::Fix));
        assert_eq!(
            parse_loop_command("/review-loop"),
            Some(LoopCommand::ReviewLoop)
        );
        assert_eq!(parse_loop_command("/goal do it"), None);
        assert_eq!(parse_loop_command("/loop bad thing"), None);
        assert_eq!(parse_loop_command("/unknown"), None);
    }
}
