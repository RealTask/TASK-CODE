/// Incremental Server-Sent Events parser over arbitrary byte chunks.
/// Returns the payload of each complete event's `data:` field(s).
#[derive(Default)]
pub struct SseParser {
    buf: String,
}

impl SseParser {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, chunk: &[u8]) -> Vec<String> {
        self.buf.push_str(&String::from_utf8_lossy(chunk));
        self.drain(false)
    }

    pub fn finish(&mut self) -> Vec<String> {
        let mut out = self.drain(true);
        if !self.buf.trim().is_empty() {
            if let Some(data) = Self::block_data(&self.buf) {
                out.push(data);
            }
            self.buf.clear();
        }
        out
    }

    fn drain(&mut self, flush: bool) -> Vec<String> {
        let mut events = Vec::new();
        loop {
            let boundary = self
                .buf
                .find("\n\n")
                .map(|i| (i, 2))
                .or_else(|| self.buf.find("\r\n\r\n").map(|i| (i, 4)));
            let Some((idx, len)) = boundary else { break };
            let block: String = self.buf[..idx].to_string();
            self.buf.drain(..idx + len);
            if let Some(data) = Self::block_data(&block) {
                events.push(data);
            }
        }
        if flush {
            let rest = std::mem::take(&mut self.buf);
            if let Some(data) = Self::block_data(&rest) {
                events.push(data);
            }
        }
        events
    }

    fn block_data(block: &str) -> Option<String> {
        let mut parts = Vec::new();
        for line in block.lines() {
            let line = line.trim_end_matches('\r');
            if let Some(rest) = line.strip_prefix("data:") {
                parts.push(rest.strip_prefix(' ').unwrap_or(rest));
            }
        }
        if parts.is_empty() {
            None
        } else {
            Some(parts.join("\n"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_events_split_across_chunks() {
        let mut p = SseParser::new();
        assert!(p.push(b"event: message\ndata: {\"a\":").is_empty());
        let evs = p.push(b"1}\n\ndata: [DONE]\n\n");
        assert_eq!(evs, vec!["{\"a\":1}".to_string(), "[DONE]".to_string()]);
    }

    #[test]
    fn handles_crlf_and_multiline_data() {
        let mut p = SseParser::new();
        let evs = p.push(b"data: line1\r\ndata: line2\r\n\r\n");
        assert_eq!(evs, vec!["line1\nline2".to_string()]);
        assert!(p.finish().is_empty());
    }
}
