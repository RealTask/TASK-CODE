use crate::provider::{api_model, http_client, LlmError, Provider};
use crate::stream::SseParser;
use crate::types::*;
use async_trait::async_trait;
use futures_util::StreamExt;
use serde_json::{json, Value};
use std::collections::BTreeMap;

const DEFAULT_BASE: &str = "https://api.openai.com/v1";

pub struct OpenAiProvider {
    client: reqwest::Client,
    api_key: String,
    model: String,
    api_model: String,
    base_url: String,
}

impl OpenAiProvider {
    pub fn new(
        api_key: impl Into<String>,
        model: impl Into<String>,
        base_url: Option<String>,
    ) -> Result<Self, LlmError> {
        let model = model.into();
        let api_model = api_model("openai", &model);
        Ok(Self {
            client: http_client()?,
            api_key: api_key.into(),
            model,
            api_model,
            base_url: base_url
                .unwrap_or_else(|| DEFAULT_BASE.to_string())
                .trim_end_matches('/')
                .to_string(),
        })
    }

    /// Override the API model identifier while keeping the configured display name.
    pub fn with_api_model(mut self, api_model: impl Into<String>) -> Self {
        self.api_model = api_model.into();
        self
    }

    fn build_body(&self, req: &CompletionRequest) -> Value {
        let mut messages = vec![json!({"role": "system", "content": req.system})];
        messages.extend(convert_messages(&req.messages));
        let mut body = json!({
            "model": if req.model.is_empty() { &self.api_model } else { &req.model },
            "messages": messages,
            "stream": true,
            "stream_options": {"include_usage": true},
            "max_tokens": req.max_tokens,
        });
        if !req.tools.is_empty() {
            let tools: Vec<Value> = req
                .tools
                .iter()
                .map(|t| json!({"type": "function", "function": {"name": t.name, "description": t.description, "parameters": t.input_schema}}))
                .collect();
            body["tools"] = json!(tools);
        }
        if let Some(temp) = req.temperature {
            body["temperature"] = json!(temp);
        }
        body
    }
}

fn convert_messages(messages: &[Message]) -> Vec<Value> {
    let mut out = Vec::new();
    for msg in messages {
        match msg.role {
            Role::System => continue,
            Role::User => {
                let mut texts = Vec::new();
                for block in &msg.content {
                    match block {
                        ContentBlock::Text { text } => texts.push(text.clone()),
                        ContentBlock::ToolResult {
                            tool_use_id,
                            content,
                            ..
                        } => {
                            out.push(json!({"role": "tool", "tool_call_id": tool_use_id, "content": content}));
                        }
                        ContentBlock::ToolUse { .. } => {}
                    }
                }
                if !texts.is_empty() {
                    out.push(json!({"role": "user", "content": texts.join("\n")}));
                }
            }
            Role::Assistant => {
                let text = msg.text();
                let calls: Vec<Value> = msg
                    .content
                    .iter()
                    .filter_map(|b| match b {
                        ContentBlock::ToolUse { id, name, input } => Some(json!({
                            "id": id,
                            "type": "function",
                            "function": {"name": name, "arguments": input.to_string()},
                        })),
                        _ => None,
                    })
                    .collect();
                let mut entry = json!({"role": "assistant", "content": if text.is_empty() { Value::Null } else { Value::String(text) }});
                if !calls.is_empty() {
                    entry["tool_calls"] = json!(calls);
                }
                out.push(entry);
            }
        }
    }
    out
}

fn map_finish_reason(reason: &str) -> StopReason {
    match reason {
        "stop" => StopReason::EndTurn,
        "tool_calls" | "function_call" => StopReason::ToolUse,
        "length" => StopReason::MaxTokens,
        other => StopReason::Other(other.to_string()),
    }
}

fn parse_error(status: u16, body: &str) -> LlmError {
    let message = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| {
            v.pointer("/error/message")
                .and_then(|m| m.as_str())
                .map(|s| s.to_string())
        })
        .unwrap_or_else(|| body.chars().take(400).collect());
    LlmError::Api { status, message }
}

#[async_trait]
impl Provider for OpenAiProvider {
    fn name(&self) -> &str {
        "openai"
    }

    fn model(&self) -> &str {
        &self.model
    }

    async fn stream(
        &self,
        req: &CompletionRequest,
        sink: &mut (dyn FnMut(StreamEvent) + Send),
    ) -> Result<Completion, LlmError> {
        let url = format!("{}/chat/completions", self.base_url);
        let mut request = self
            .client
            .post(&url)
            .header("content-type", "application/json");
        // Local OpenAI-compatible servers often run without an API key.
        if !self.api_key.trim().is_empty() {
            request = request.bearer_auth(&self.api_key);
        }
        let resp = request
            .json(&self.build_body(req))
            .send()
            .await
            .map_err(|e| LlmError::Network(e.to_string()))?;

        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(parse_error(status.as_u16(), &body));
        }

        let mut parser = SseParser::new();
        let mut stream = resp.bytes_stream();
        let mut completion = Completion::default();
        let mut calls: BTreeMap<u64, (String, String, String)> = BTreeMap::new();
        let mut finish: Option<StopReason> = None;
        let mut saw_error: Option<LlmError> = None;

        while let Some(chunk) = stream.next().await {
            let bytes = chunk.map_err(|e| LlmError::Network(e.to_string()))?;
            for data in parser.push(&bytes) {
                let data = data.trim();
                if data.is_empty() {
                    continue;
                }
                if data == "[DONE]" {
                    continue;
                }
                let Ok(ev) = serde_json::from_str::<Value>(data) else {
                    continue;
                };
                if let Some(err) = ev.get("error") {
                    let message = err
                        .get("message")
                        .and_then(|m| m.as_str())
                        .unwrap_or("stream error")
                        .to_string();
                    saw_error = Some(LlmError::Api {
                        status: 500,
                        message,
                    });
                    continue;
                }
                if let Some(usage) = ev.get("usage").filter(|u| !u.is_null()) {
                    completion.usage.input_tokens = usage
                        .get("prompt_tokens")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0) as u32;
                    completion.usage.output_tokens = usage
                        .get("completion_tokens")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0) as u32;
                }
                let Some(choice) = ev.pointer("/choices/0") else {
                    continue;
                };
                if let Some(delta) = choice.get("delta") {
                    if let Some(text) = delta.get("content").and_then(|v| v.as_str()) {
                        if !text.is_empty() {
                            completion.text.push_str(text);
                            sink(StreamEvent::TextDelta(text.to_string()));
                        }
                    }
                    if let Some(tool_calls) = delta.get("tool_calls").and_then(|v| v.as_array()) {
                        for tc in tool_calls {
                            let idx = tc.get("index").and_then(|v| v.as_u64()).unwrap_or(0);
                            let entry = calls
                                .entry(idx)
                                .or_insert_with(|| (String::new(), String::new(), String::new()));
                            if let Some(id) = tc.get("id").and_then(|v| v.as_str()) {
                                if !id.is_empty() {
                                    entry.0 = id.to_string();
                                }
                            }
                            if let Some(func) = tc.get("function") {
                                if let Some(name) = func.get("name").and_then(|v| v.as_str()) {
                                    if !name.is_empty() && entry.1.is_empty() {
                                        entry.1 = name.to_string();
                                        sink(StreamEvent::ToolUseStart {
                                            id: entry.0.clone(),
                                            name: name.to_string(),
                                        });
                                    }
                                }
                                if let Some(args) = func.get("arguments").and_then(|v| v.as_str()) {
                                    entry.2.push_str(args);
                                }
                            }
                        }
                    }
                }
                if let Some(reason) = choice.get("finish_reason").and_then(|v| v.as_str()) {
                    finish = Some(map_finish_reason(reason));
                }
            }
        }
        let _ = parser.finish();
        if let Some(err) = saw_error {
            return Err(err);
        }
        for (idx, (id, name, raw_args)) in calls {
            let id = if id.is_empty() {
                format!("call_{idx}")
            } else {
                id
            };
            let input = if raw_args.trim().is_empty() {
                json!({})
            } else {
                serde_json::from_str(&raw_args)
                    .map_err(|e| LlmError::Parse(format!("tool `{name}` arguments: {e}")))?
            };
            completion.tool_calls.push(ToolCall { id, name, input });
        }
        completion.stop_reason = Some(finish.unwrap_or(if completion.tool_calls.is_empty() {
            StopReason::EndTurn
        } else {
            StopReason::ToolUse
        }));
        sink(StreamEvent::Done {
            stop_reason: completion
                .stop_reason
                .clone()
                .unwrap_or(StopReason::EndTurn),
            usage: completion.usage.clone(),
        });
        Ok(completion)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_assistant_tool_calls_and_tool_results() {
        let msgs = vec![
            Message::user_text("read a"),
            Message::assistant_blocks(vec![ContentBlock::ToolUse {
                id: "c1".into(),
                name: "read_file".into(),
                input: json!({"path":"a"}),
            }]),
            Message::user_blocks(vec![ContentBlock::ToolResult {
                tool_use_id: "c1".into(),
                content: "hi".into(),
                is_error: false,
            }]),
        ];
        let out = convert_messages(&msgs);
        assert_eq!(out[0]["role"], "user");
        assert_eq!(out[1]["tool_calls"][0]["function"]["name"], "read_file");
        assert_eq!(out[2]["role"], "tool");
        assert_eq!(out[2]["tool_call_id"], "c1");
    }

    #[test]
    fn maps_finish_reasons() {
        assert_eq!(map_finish_reason("tool_calls"), StopReason::ToolUse);
        assert_eq!(map_finish_reason("length"), StopReason::MaxTokens);
        assert_eq!(map_finish_reason("stop"), StopReason::EndTurn);
    }
}
