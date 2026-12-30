use crate::openai::OpenAiProvider;
use crate::provider::{api_model, LlmError, Provider};
use crate::types::{Completion, CompletionRequest, StreamEvent};
use async_trait::async_trait;

/// Ollama exposes an OpenAI-compatible endpoint at `/v1`; this wrapper adds a
/// placeholder key and defaults to the local daemon address.
pub struct OllamaProvider {
    inner: OpenAiProvider,
    model: String,
}

impl OllamaProvider {
    pub fn new(model: impl Into<String>, base_url: Option<String>) -> Result<Self, LlmError> {
        let model = model.into();
        let base = base_url.unwrap_or_else(|| "http://localhost:11434/v1".to_string());
        Ok(Self {
            inner: OpenAiProvider::new("ollama", model.clone(), Some(base))?
                .with_api_model(api_model("ollama", &model)),
            model,
        })
    }
}

#[async_trait]
impl Provider for OllamaProvider {
    fn name(&self) -> &str {
        "ollama"
    }

    fn model(&self) -> &str {
        &self.model
    }

    async fn stream(
        &self,
        req: &CompletionRequest,
        sink: &mut (dyn FnMut(StreamEvent) + Send),
    ) -> Result<Completion, LlmError> {
        self.inner.stream(req, sink).await
    }
}
