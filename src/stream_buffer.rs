//! Byte-accurate bounded producer/consumer bridge for terminal output.

use std::collections::VecDeque;
use std::sync::{Condvar, Mutex};
use std::time::Duration;

#[cfg_attr(not(test), allow(dead_code))]
struct Inner {
    queue: VecDeque<Vec<u8>>,
    used: usize,
    inflight: usize,
    closed: bool,
}

#[cfg_attr(not(test), allow(dead_code))]
pub struct OutputBuffer {
    limit: usize,
    inner: Mutex<Inner>,
    cv: Condvar,
}

#[cfg_attr(not(test), allow(dead_code))]
impl OutputBuffer {
    pub fn new(limit: usize) -> Self {
        Self {
            limit,
            inner: Mutex::new(Inner {
                queue: VecDeque::new(),
                used: 0,
                inflight: 0,
                closed: false,
            }),
            cv: Condvar::new(),
        }
    }

    pub fn used(&self) -> usize {
        self.inner.lock().map(|g| g.used).unwrap_or(0)
    }

    pub fn put(&self, data: &[u8]) {
        let mut pos = 0;
        let Ok(mut guard) = self.inner.lock() else {
            return;
        };
        while pos < data.len() && !guard.closed {
            let available = self.limit.saturating_sub(guard.used);
            if available == 0 {
                let Ok((g, _)) = self.cv.wait_timeout(guard, Duration::from_millis(250)) else {
                    return;
                };
                guard = g;
                continue;
            }
            let take = available.min(65536).min(data.len() - pos);
            guard.queue.push_back(data[pos..pos + take].to_vec());
            guard.used += take;
            pos += take;
        }
    }

    pub fn take(&self, size: usize) -> Vec<u8> {
        let Ok(mut guard) = self.inner.lock() else {
            return Vec::new();
        };
        let mut output = Vec::new();
        while !guard.queue.is_empty() && output.len() < size {
            let Some(mut first) = guard.queue.pop_front() else {
                break;
            };
            let available = size - output.len();
            if first.len() <= available {
                output.extend_from_slice(&first);
            } else {
                output.extend_from_slice(&first[..available]);
                first.drain(..available);
                guard.queue.push_front(first);
            }
        }
        guard.inflight += output.len();
        output
    }

    pub fn ack(&self, count: usize) {
        if let Ok(mut guard) = self.inner.lock()
            && count > 0
            && count <= guard.inflight
        {
            guard.inflight -= count;
            guard.used -= count;
            self.cv.notify_all();
        }
    }

    pub fn close(&self) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.closed = true;
            guard.queue.clear();
            guard.used = 0;
            guard.inflight = 0;
            self.cv.notify_all();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::OutputBuffer;
    use std::sync::Arc;
    use std::thread;
    use std::time::Duration;

    #[test]
    fn stream_preserves_split_unicode_and_ack_accounting() {
        let buffer = OutputBuffer::new(64);
        let value = "世🌍".as_bytes();
        for &byte in value {
            buffer.put(&[byte]);
        }
        let chunk = buffer.take(64);
        assert_eq!(chunk, value);
        assert_eq!(buffer.used(), value.len());
        buffer.ack(value.len() + 10); // invalid ack ignored
        assert_eq!(buffer.used(), value.len());
        buffer.ack(value.len());
        assert_eq!(buffer.used(), 0);
    }

    #[test]
    fn large_write_blocks_at_limit_and_close_releases() {
        let buffer = Arc::new(OutputBuffer::new(16));
        let b2 = Arc::clone(&buffer);
        let handle = thread::spawn(move || {
            b2.put(&[b'x'; 100]);
        });
        thread::sleep(Duration::from_millis(50));
        assert!(buffer.used() <= 16);
        buffer.close();
        handle.join().unwrap();
    }
}
