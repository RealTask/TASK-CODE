use crate::provider::{api_model, http_client, LlmError, Provider};
use crate::stream::SseParser;
use crate::types::*;
use async_trait::async_trait;
use futures_util::StreamExt;
use serde_json::{json, Value};
use std::collections::BTreeMap;

const DEFAULT_BASE: &str = "https://api.anthropic.com";
const API_VERSION: &str = "2023-06-01";

pub struct AnthropicProvider {
    client: reqwest::Client,
    api_key: String,
    model: String,
    api_model: String,
    base_url: String,
}

impl AnthropicProvider {
    pub fn new(
        api_key: impl Into<String>,
        model: impl Into<String>,
        base_url: Option<String>,
    ) -> Result<Self, LlmError> {
        let model = model.into();
        let api_model = api_model("anthropic", &model);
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

    fn build_body(&self, req: &CompletionRequest) -> Value {
        let mut body = json!({
            "model": if req.model.is_empty() { &self.api_model } else { &req.model },
            "max_tokens": req.max_tokens,
            "stream": true,
            "system": [{"type": "text", "text": req.system, "cache_control": {"type": "ephemeral"}}],
            "messages": convert_messages(&req.messages),
        });
        if !req.tools.is_empty() {
            let tools: Vec<Value> = req
                .tools
                .iter()
                .map(|t| json!({"name": t.name, "description": t.description, "input_schema": t.input_schema}))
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
    let mut out: Vec<(String, Vec<Value>)> = Vec::new();
    for msg in messages {
        let role = match msg.role {
            Role::User => "user",
            Role::Assistant => "assistant",
            Role::System => continue,
        };
        let blocks: Vec<Value> = msg
            .content
            .iter()
            .map(|b| match b {
                ContentBlock::Text { text } => json!({"type": "text", "text": text}),
                ContentBlock::ToolUse { id, name, input } => json!({"type": "tool_use", "id": id, "name": name, "input": input}),
                ContentBlock::ToolResult { tool_use_id, content, is_error } => {
                    json!({"type": "tool_result", "tool_use_id": tool_use_id, "content": content, "is_error": is_error})
                }
            })
            .collect();
        if let Some(last) = out.last_mut() {
            if last.0 == role {
                last.1.extend(blocks);
                continue;
            }
        }
        out.push((role.to_string(), blocks));
    }
    out.into_iter()
        .map(|(role, content)| json!({"role": role, "content": content}))
        .collect()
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
impl Provider for AnthropicProvider {
    fn name(&self) -> &str {
        "anthropic"
    }

    fn model(&self) -> &str {
        &self.model
    }

    async fn stream(
        &self,
        req: &CompletionRequest,
        sink: &mut (dyn FnMut(StreamEvent) + Send),
    ) -> Result<Completion, LlmError> {
        let url = format!("{}/v1/messages", self.base_url);
        let resp = self
            .client
            .post(&url)
            .header("x-api-key", &self.api_key)
            .header("anthropic-version", API_VERSION)
            .header("content-type", "application/json")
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
        let mut partial_json: BTreeMap<u64, String> = BTreeMap::new();
        let mut pending_tools: BTreeMap<u64, (String, String)> = BTreeMap::new();
        let mut stop_reason: Option<StopReason> = None;
        let mut saw_error: Option<LlmError> = None;

        while let Some(chunk) = stream.next().await {
            let bytes = chunk.map_err(|e| LlmError::Network(e.to_string()))?;
            for data in parser.push(&bytes) {
                if data.trim() == "[DONE]" {
                    continue;
                }
                let Ok(ev) = serde_json::from_str::<Value>(&data) else {
                    continue;
                };
                match ev.get("type").and_then(|t| t.as_str()).unwrap_or("") {
                    "message_start" => {
                        if let Some(u) = ev
                            .pointer("/message/usage/input_tokens")
                            .and_then(|v| v.as_u64())
                        {
                            completion.usage.input_tokens = u as u32;
                        }
                    }
                    "content_block_start" => {
                        let idx = ev.get("index").and_then(|v| v.as_u64()).unwrap_or(0);
                        let block = ev.get("content_block");
                        if block.and_then(|b| b.get("type")).and_then(|t| t.as_str())
                            == Some("tool_use")
                        {
                            let id = block
                                .and_then(|b| b.get("id"))
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string();
                            let name = block
                                .and_then(|b| b.get("name"))
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string();
                            partial_json.insert(idx, String::new());
                            pending_tools.insert(idx, (id.clone(), name.clone()));
                            sink(StreamEvent::ToolUseStart { id, name });
                        }
                    }
                    "content_block_delta" => {
                        let idx = ev.get("index").and_then(|v| v.as_u64()).unwrap_or(0);
                        let delta = ev.get("delta");
                        match delta
                            .and_then(|d| d.get("type"))
                            .and_then(|t| t.as_str())
                            .unwrap_or("")
                        {
                            "text_delta" => {
                                if let Some(t) =
                                    delta.and_then(|d| d.get("text")).and_then(|v| v.as_str())
                                {
                                    completion.text.push_str(t);
                                    sink(StreamEvent::TextDelta(t.to_string()));
                                }
                            }
                            "input_json_delta" => {
                                if let Some(p) = delta
                                    .and_then(|d| d.get("partial_json"))
                                    .and_then(|v| v.as_str())
                                {
                                    partial_json.entry(idx).or_default().push_str(p);
                                }
                            }
                            _ => {}
                        }
                    }
                    "content_block_stop" => {
                        let idx = ev.get("index").and_then(|v| v.as_u64()).unwrap_or(0);
                        if let Some((id, name)) = pending_tools.remove(&idx) {
                            let raw = partial_json.remove(&idx).unwrap_or_default();
                            let input = if raw.trim().is_empty() {
                                json!({})
                            } else {
                                serde_json::from_str(&raw).map_err(|e| {
                                    LlmError::Parse(format!("tool `{name}` input: {e}"))
                                })?
                            };
                            completion.tool_calls.push(ToolCall { id, name, input });
                        }
                    }
                    "message_delta" => {
                        if let Some(u) = ev.pointer("/usage/output_tokens").and_then(|v| v.as_u64())
                        {
                            completion.usage.output_tokens = u as u32;
                        }
                        if let Some(r) = ev.pointer("/delta/stop_reason").and_then(|v| v.as_str()) {
                            stop_reason = Some(match r {
                                "end_turn" | "stop_sequence" => StopReason::EndTurn,
                                "tool_use" => StopReason::ToolUse,
                                "max_tokens" => StopReason::MaxTokens,
                                other => StopReason::Other(other.to_string()),
                            });
                        }
                    }
                    "error" => {
                        let message = ev
                            .pointer("/error/message")
                            .and_then(|m| m.as_str())
                            .unwrap_or("stream error")
                            .to_string();
                        saw_error = Some(LlmError::Api {
                            status: 500,
                            message,
                        });
                    }
                    _ => {}
                }
            }
        }
        for data in parser.finish() {
            let _ = data;
        }
        if let Some(err) = saw_error {
            return Err(err);
        }
        completion.stop_reason = Some(stop_reason.clone().unwrap_or(
            if completion.tool_calls.is_empty() {
                StopReason::EndTurn
            } else {
                StopReason::ToolUse
            },
        ));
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
    fn converts_tool_results_into_user_blocks_and_merges_roles() {
        let msgs = vec![
            Message::user_text("read a"),
            Message::assistant_blocks(vec![
                ContentBlock::text("sure"),
                ContentBlock::ToolUse {
                    id: "1".into(),
                    name: "read_file".into(),
                    input: json!({"path":"a"}),
                },
            ]),
            Message::user_blocks(vec![ContentBlock::ToolResult {
                tool_use_id: "1".into(),
                content: "hello".into(),
                is_error: false,
            }]),
            Message::user_text("thanks"),
        ];
        let out = convert_messages(&msgs);
        assert_eq!(out.len(), 3);
        assert_eq!(out[1]["content"].as_array().unwrap().len(), 2);
        assert_eq!(out[2]["content"].as_array().unwrap().len(), 2);
        assert_eq!(out[2]["content"][0]["type"], "tool_result");
    }

    #[test]
    fn builds_request_body_with_tools_and_caching() {
        let p = AnthropicProvider::new("k", "test-model", None).unwrap();
        let mut req = CompletionRequest::new("test-model", "sys", vec![Message::user_text("hi")]);
        req.tools.push(ToolSpec {
            name: "t".into(),
            description: "d".into(),
            input_schema: json!({"type":"object"}),
        });
        let body = p.build_body(&req);
        assert_eq!(body["stream"], true);
        assert_eq!(body["system"][0]["cache_control"]["type"], "ephemeral");
        assert_eq!(body["tools"][0]["name"], "t");
        assert_eq!(body["messages"][0]["role"], "user");
    }

    #[test]
    fn extracts_api_error_message() {
        let err = parse_error(
            400,
            r#"{"type":"error","error":{"type":"invalid_request_error","message":"bad model"}}"#,
        );
        assert!(
            matches!(err, LlmError::Api { status: 400, ref message } if message == "bad model")
        );
    }
}
