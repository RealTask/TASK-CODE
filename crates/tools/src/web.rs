use crate::{
    object_schema, prop, req_str, truncate_output, Tool, ToolContext, ToolError, ToolOutput,
    ToolResult,
};
use async_trait::async_trait;
use serde_json::{json, Map, Value};
use taskcode_safety::{redact_secrets, Permission};

const MAX_FETCH_CHARS: usize = 20_000;

fn strip_html(html: &str) -> String {
    let mut out = String::with_capacity(html.len() / 2);
    let mut in_tag = false;
    let mut skip_until: Option<String> = None;
    let lower = html.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if let Some(tag) = &skip_until {
            if lower[i..].starts_with(tag.as_str()) {
                i += tag.len();
                skip_until = None;
                continue;
            }
            i += 1;
            continue;
        }
        let c = bytes[i] as char;
        if c == '<' {
            for (open, close) in [
                ("<script", "</script>"),
                ("<style", "</style>"),
                ("<noscript", "</noscript>"),
            ] {
                if lower[i..].starts_with(open) {
                    skip_until = Some(close.to_string());
                    break;
                }
            }
            if skip_until.is_some() {
                i += 1;
                continue;
            }
            in_tag = true;
            i += 1;
            continue;
        }
        if c == '>' && in_tag {
            in_tag = false;
            out.push(' ');
            i += 1;
            continue;
        }
        if !in_tag {
            out.push(html.as_bytes().get(i).map(|b| *b as char).unwrap_or(' '));
        }
        i += 1;
    }
    let decoded = out
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'");
    decoded
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

pub struct WebFetchTool;

#[async_trait]
impl Tool for WebFetchTool {
    fn name(&self) -> &'static str {
        "web_fetch"
    }

    fn description(&self) -> &'static str {
        "Fetch a URL over HTTP(S) and return its text content (HTML is reduced to text)."
    }

    fn schema(&self) -> Value {
        let mut props = Map::new();
        props.insert("url".into(), prop("string", "HTTP or HTTPS URL to fetch"));
        object_schema(props, &["url"])
    }

    fn permission(&self, _args: &Value) -> Permission {
        Permission::Ask
    }

    async fn run(&self, args: Value, ctx: &ToolContext) -> ToolResult {
        let url = req_str(&args, "url")?;
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return Err(ToolError::msg("url must start with http:// or https://"));
        }
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(25))
            .user_agent("taskcode/0.1")
            .build()
            .map_err(|e| ToolError::msg(format!("http client error: {e}")))?;
        let resp = client
            .get(url)
            .send()
            .await
            .map_err(|e| ToolError::msg(format!("fetch failed: {e}")))?;
        let status = resp.status();
        if !status.is_success() {
            return Ok(ToolOutput::error(format!(
                "HTTP {} for {url}",
                status.as_u16()
            )));
        }
        let content_type = resp
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        let body = resp
            .text()
            .await
            .map_err(|e| ToolError::msg(format!("read body failed: {e}")))?;
        let text = if content_type.contains("html") {
            strip_html(&body)
        } else {
            body
        };
        let redacted = redact_secrets(&text);
        let capped = truncate_output(&redacted, MAX_FETCH_CHARS.min(ctx.output_limit.max(4000)));
        Ok(ToolOutput::ok(capped))
    }
}

pub struct WebSearchTool;

#[async_trait]
impl Tool for WebSearchTool {
    fn name(&self) -> &'static str {
        "web_search"
    }

    fn description(&self) -> &'static str {
        "Search the web using the provider configured under [web_search] (Brave or Tavily)."
    }

    fn schema(&self) -> Value {
        let mut props = Map::new();
        props.insert("query".into(), prop("string", "Search query"));
        props.insert(
            "count".into(),
            prop("integer", "Number of results (default 5)"),
        );
        object_schema(props, &["query"])
    }

    fn permission(&self, _args: &Value) -> Permission {
        Permission::Ask
    }

    async fn run(&self, args: Value, ctx: &ToolContext) -> ToolResult {
        let query = req_str(&args, "query")?;
        let count = args
            .get("count")
            .and_then(|v| v.as_u64())
            .unwrap_or(5)
            .clamp(1, 20);
        let Some(cfg) = &ctx.web_search else {
            return Err(ToolError::msg(
                "web_search is not configured: add a [web_search] section with provider and api_key_env to config.toml",
            ));
        };
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(25))
            .user_agent("taskcode/0.1")
            .build()
            .map_err(|e| ToolError::msg(format!("http client error: {e}")))?;
        let provider = cfg.provider.to_ascii_lowercase();
        let results: Vec<(String, String, String)> = match provider.as_str() {
            "brave" => {
                let base = cfg
                    .base_url
                    .clone()
                    .unwrap_or_else(|| "https://api.search.brave.com".into());
                let resp = client
                    .get(format!("{}/res/v1/web/search", base.trim_end_matches('/')))
                    .header("X-Subscription-Token", &cfg.api_key)
                    .header("Accept", "application/json")
                    .query(&[("q", query), ("count", &count.to_string())])
                    .send()
                    .await
                    .map_err(|e| ToolError::msg(format!("search request failed: {e}")))?;
                if !resp.status().is_success() {
                    return Ok(ToolOutput::error(format!(
                        "search API returned HTTP {}",
                        resp.status().as_u16()
                    )));
                }
                let v: Value = resp
                    .json()
                    .await
                    .map_err(|e| ToolError::msg(format!("bad search response: {e}")))?;
                v.pointer("/web/results")
                    .and_then(|r| r.as_array())
                    .map(|arr| {
                        arr.iter()
                            .map(|r| {
                                (
                                    r.get("title")
                                        .and_then(|x| x.as_str())
                                        .unwrap_or("")
                                        .to_string(),
                                    r.get("url")
                                        .and_then(|x| x.as_str())
                                        .unwrap_or("")
                                        .to_string(),
                                    r.get("description")
                                        .and_then(|x| x.as_str())
                                        .unwrap_or("")
                                        .to_string(),
                                )
                            })
                            .collect()
                    })
                    .unwrap_or_default()
            }
            "tavily" => {
                let base = cfg
                    .base_url
                    .clone()
                    .unwrap_or_else(|| "https://api.tavily.com".into());
                let resp = client
                    .post(format!("{}/search", base.trim_end_matches('/')))
                    .json(&json!({"api_key": cfg.api_key, "query": query, "max_results": count}))
                    .send()
                    .await
                    .map_err(|e| ToolError::msg(format!("search request failed: {e}")))?;
                if !resp.status().is_success() {
                    return Ok(ToolOutput::error(format!(
                        "search API returned HTTP {}",
                        resp.status().as_u16()
                    )));
                }
                let v: Value = resp
                    .json()
                    .await
                    .map_err(|e| ToolError::msg(format!("bad search response: {e}")))?;
                v.get("results")
                    .and_then(|r| r.as_array())
                    .map(|arr| {
                        arr.iter()
                            .map(|r| {
                                (
                                    r.get("title")
                                        .and_then(|x| x.as_str())
                                        .unwrap_or("")
                                        .to_string(),
                                    r.get("url")
                                        .and_then(|x| x.as_str())
                                        .unwrap_or("")
                                        .to_string(),
                                    r.get("content")
                                        .and_then(|x| x.as_str())
                                        .unwrap_or("")
                                        .to_string(),
                                )
                            })
                            .collect()
                    })
                    .unwrap_or_default()
            }
            other => {
                return Err(ToolError::msg(format!(
                    "unsupported web_search provider `{other}` (use brave or tavily)"
                )))
            }
        };
        if results.is_empty() {
            return Ok(ToolOutput::ok(format!("No results for `{query}`.")));
        }
        let mut out = String::new();
        for (i, (title, url, snippet)) in results.iter().enumerate() {
            out.push_str(&format!(
                "{}. {}\n   {}\n   {}\n",
                i + 1,
                title,
                url,
                snippet
            ));
        }
        Ok(ToolOutput::ok(truncate_output(&out, ctx.output_limit)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_tags_scripts_and_entities() {
        let html = "<html><head><style>p{color:red}</style></head><body><h1>Hello &amp; welcome</h1><script>alert(1)</script><p>Some   text</p></body></html>";
        let text = strip_html(html);
        assert!(text.contains("Hello & welcome"));
        assert!(text.contains("Some text"));
        assert!(!text.contains("alert"));
        assert!(!text.contains("color:red"));
    }
}
