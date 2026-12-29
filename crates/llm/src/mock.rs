use crate::provider::{LlmError, Provider};
use crate::types::*;
use async_trait::async_trait;
use std::collections::VecDeque;
use std::sync::Mutex;

/// Scripted provider for tests: each call pops the next completion and records the request.
pub struct MockProvider {
    model: String,
    responses: Mutex<VecDeque<Completion>>,
    pub requests: Mutex<Vec<CompletionRequest>>,
}

impl MockProvider {
    pub fn new(model: impl Into<String>) -> Self {
        Self {
            model: model.into(),
            responses: Mutex::new(VecDeque::new()),
            requests: Mutex::new(Vec::new()),
        }
    }

    pub fn with_responses(responses: Vec<Completion>) -> Self {
        let mock = Self::new("mock-model");
        *mock.responses.lock().expect("mock responses lock") = responses.into_iter().collect();
        mock
    }

    pub fn push(&self, completion: Completion) {
        self.responses
            .lock()
            .expect("mock responses lock")
            .push_back(completion);
    }

    pub fn push_text(&self, text: &str) {
        self.push(Completion {
            text: text.to_string(),
            stop_reason: Some(StopReason::EndTurn),
            ..Default::default()
        });
    }

    pub fn push_tool_call(&self, id: &str, name: &str, input: serde_json::Value) {
        self.push(Completion {
            text: String::new(),
            tool_calls: vec![ToolCall {
                id: id.to_string(),
                name: name.to_string(),
                input,
            }],
            stop_reason: Some(StopReason::ToolUse),
            ..Default::default()
        });
    }

    pub fn requests(&self) -> Vec<CompletionRequest> {
        self.requests.lock().expect("mock requests lock").clone()
    }
}

#[async_trait]
impl Provider for MockProvider {
    fn name(&self) -> &str {
        "mock"
    }

    fn model(&self) -> &str {
        &self.model
    }

    async fn stream(
        &self,
        req: &CompletionRequest,
        sink: &mut (dyn FnMut(StreamEvent) + Send),
    ) -> Result<Completion, LlmError> {
        self.requests
            .lock()
            .expect("mock requests lock")
            .push(req.clone());
        let completion = self
            .responses
            .lock()
            .expect("mock responses lock")
            .pop_front()
            .ok_or_else(|| {
                LlmError::Config("mock provider ran out of scripted responses".into())
            })?;
        if !completion.text.is_empty() {
            for chunk in completion.text.split_inclusive('\n') {
                sink(StreamEvent::TextDelta(chunk.to_string()));
            }
        }
        for call in &completion.tool_calls {
            sink(StreamEvent::ToolUseStart {
                id: call.id.clone(),
                name: call.name.clone(),
            });
        }
        let stop = completion
            .stop_reason
            .clone()
            .unwrap_or(StopReason::EndTurn);
        sink(StreamEvent::Done {
            stop_reason: stop,
            usage: completion.usage.clone(),
        });
        Ok(completion)
    }
}
