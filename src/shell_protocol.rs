//! Bounded parser for private shell prompt markers, preserving terminal bytes.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;

pub struct PromptParser {
    prefix: Vec<u8>,
    pending: Vec<u8>,
}

impl PromptParser {
    pub fn new(token: &str) -> Self {
        Self {
            prefix: format!("\x1b]777;ports;{token};ready;").into_bytes(),
            pending: Vec::new(),
        }
    }

    pub fn feed(&mut self, data: &[u8]) -> (Vec<u8>, Vec<String>) {
        self.pending.extend_from_slice(data);
        let mut out = Vec::new();
        let mut events = Vec::new();

        while !self.pending.is_empty() {
            if let Some(start) = self
                .pending
                .windows(self.prefix.len())
                .position(|w| w == self.prefix.as_slice())
            {
                out.extend_from_slice(&self.pending[..start]);
                self.pending.drain(..start);

                if let Some(rel_end) = self.pending[self.prefix.len()..]
                    .iter()
                    .position(|&b| b == 0x07)
                {
                    let end = self.prefix.len() + rel_end;
                    let encoded = &self.pending[self.prefix.len()..end];
                    let cwd = STANDARD
                        .decode(encoded)
                        .ok()
                        .and_then(|bytes| String::from_utf8(bytes).ok())
                        .unwrap_or_default();
                    events.push(cwd);
                    self.pending.drain(..=end);
                } else {
                    if self.pending.len() > 8192 {
                        out.push(self.pending.remove(0));
                        continue;
                    }
                    break;
                }
            } else {
                let mut keep = 0;
                let max_n = self.prefix.len().min(self.pending.len());
                for n in 1..=max_n {
                    if self.pending.ends_with(&self.prefix[..n]) {
                        keep = n;
                    }
                }
                let stop = self.pending.len() - keep;
                out.extend_from_slice(&self.pending[..stop]);
                self.pending.drain(..stop);
                break;
            }
        }

        (out, events)
    }
}

#[cfg(test)]
mod tests {
    use super::PromptParser;

    #[test]
    fn prompt_marker_split_and_unicode() {
        let mut parser = PromptParser::new("nonce");
        let marker = b"\x1b]777;ports;nonce;ready;L3RtcA==\x07";
        let mut data = "hello 世界".as_bytes().to_vec();
        data.extend_from_slice(marker);
        data.extend_from_slice(b"prompt>");

        let mut output = Vec::new();
        let mut events = Vec::new();
        for &byte in &data {
            let (clean, ready) = parser.feed(&[byte]);
            output.extend_from_slice(&clean);
            events.extend(ready);
        }
        assert_eq!(output, "hello 世界prompt>".as_bytes());
        assert_eq!(events, vec!["/tmp"]);
    }

    #[test]
    fn wrong_nonce_is_terminal_output() {
        let data = b"\x1b]777;ports;wrong;ready;\x07";
        let (clean, events) = PromptParser::new("right").feed(data);
        assert_eq!(clean, data);
        assert!(events.is_empty());
    }

    #[test]
    fn two_markers_in_one_read() {
        let marker = b"\x1b]777;ports;n;ready;\x07";
        let mut payload = marker.to_vec();
        payload.push(b'a');
        payload.extend_from_slice(marker);
        let (output, events) = PromptParser::new("n").feed(&payload);
        assert_eq!(output, b"a");
        assert_eq!(events, vec!["", ""]);
    }
}
