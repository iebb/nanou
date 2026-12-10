//! Bound the H.264 relay backlog without sending delta frames whose references were dropped.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

const MAX_FRAMES: usize = 5;
pub const MAX_FRAME_BYTES: usize = 8 * 1024 * 1024;
const MIB: usize = 1024 * 1024;
const GO_QUEUE_BYTES: usize = 4 * MIB;
const GO_PLUS_QUEUE_BYTES: usize = 16 * MIB;
// Linux reports about 119 MiB on Go and 341 MiB on Go+ after reservations.
const GO_PLUS_MIN_TOTAL_KIB: usize = 256 * 1024;
pub const LINUX_QUEUE_BYTES: usize = MAX_FRAMES * MAX_FRAME_BYTES;
pub const MAX_AGE: Duration = Duration::from_millis(175);

pub fn device_queue_bytes(meminfo: &str) -> usize {
    let mut total = 0;
    let mut available = None;
    for line in meminfo.lines() {
        let Some((label, value)) = line.split_once(':') else { continue };
        let kib = || value.split_whitespace().next()?.parse::<usize>().ok();
        match label {
            "MemTotal" => total = kib().unwrap_or(0),
            "MemAvailable" => available = kib(),
            _ => {}
        }
    }
    let Some(available) = available.filter(|_| total != 0) else { return GO_QUEUE_BYTES };
    let available = available.min(total);
    if total >= GO_PLUS_MIN_TOTAL_KIB {
        ((available / 8).saturating_mul(1024)).clamp(4 * MIB, GO_PLUS_QUEUE_BYTES)
    } else {
        ((available / 16).saturating_mul(1024)).clamp(2 * MIB, GO_QUEUE_BYTES)
    }
}

pub struct Frame {
    pub packet: Vec<u8>,
    pub arrived: Instant,
    pub duration: Duration,
}

impl Frame {
    fn keyframe(&self) -> bool {
        self.packet.first() == Some(&1)
    }

    fn stale(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.arrived) >= MAX_AGE
    }
}

pub struct VideoBuffer {
    frames: VecDeque<Frame>,
    queued_bytes: usize,
    max_bytes: usize,
    waiting_for_keyframe: bool,
}

impl VideoBuffer {
    pub fn new(max_bytes: usize) -> Self {
        Self { frames: VecDeque::with_capacity(MAX_FRAMES), queued_bytes: 0, max_bytes, waiting_for_keyframe: true }
    }

    pub fn push(&mut self, frame: Frame) -> bool {
        self.discard_stale(frame.arrived);
        // Leave a lone oversized keyframe ready to send, while dropping its dependent backlog.
        if self.queued_bytes > self.max_bytes && !frame.keyframe() {
            self.waiting_for_keyframe = true;
            return false;
        }
        if self.frames.len() == MAX_FRAMES || self.queued_bytes + frame.packet.len() > self.max_bytes {
            self.frames.clear();
            self.queued_bytes = 0;
            self.waiting_for_keyframe = true;
            if frame.packet.len() > MAX_FRAME_BYTES { return false; }
        }
        if self.waiting_for_keyframe {
            if !frame.keyframe() { return false; }
            self.waiting_for_keyframe = false;
        }
        self.queued_bytes += frame.packet.len();
        self.frames.push_back(frame);
        true
    }

    pub fn pop(&mut self, now: Instant) -> Option<Frame> {
        self.discard_stale(now);
        self.take_front()
    }

    pub fn set_max_bytes(&mut self, max_bytes: usize, now: Instant) {
        self.max_bytes = max_bytes;
        let mut dropped = false;
        while self.queued_bytes > max_bytes
            && !(self.frames.len() == 1 && self.frames.front().is_some_and(Frame::keyframe))
        {
            self.take_front();
            dropped = true;
        }
        if dropped {
            self.skip_to_keyframe(now);
        }
    }

    fn take_front(&mut self) -> Option<Frame> {
        let frame = self.frames.pop_front()?;
        self.queued_bytes -= frame.packet.len();
        Some(frame)
    }

    fn discard_stale(&mut self, now: Instant) {
        if self.frames.front().is_some_and(|frame| frame.stale(now)) {
            self.skip_to_keyframe(now);
        }
    }

    /// A dropped or incomplete frame invalidates later frames in the same GOP.
    pub fn skip_to_keyframe(&mut self, now: Instant) {
        while self.frames.front().is_some_and(|frame| !frame.keyframe() || frame.stale(now)) {
            self.take_front();
        }
        self.waiting_for_keyframe = self.frames.is_empty();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(arrived: Instant, keyframe: bool) -> Frame {
        Frame { packet: vec![u8::from(keyframe)], arrived, duration: Duration::from_millis(16) }
    }

    #[test]
    fn first_frame_must_be_a_keyframe() {
        let now = Instant::now();
        let mut queue = VideoBuffer::new(GO_QUEUE_BYTES);
        assert!(!queue.push(frame(now, false)));
        assert!(queue.push(frame(now, true)));
        assert!(queue.push(frame(now, false)));
        assert!(queue.pop(now).unwrap().keyframe());
        assert!(!queue.pop(now).unwrap().keyframe());
    }

    #[test]
    fn overflow_flushes_dependents_and_resumes_on_keyframe() {
        let now = Instant::now();
        let mut queue = VideoBuffer::new(LINUX_QUEUE_BYTES);
        assert!(queue.push(frame(now, true)));
        for _ in 1..MAX_FRAMES { assert!(queue.push(frame(now, false))); }
        assert!(!queue.push(frame(now, false)));
        assert!(queue.pop(now).is_none());
        assert!(!queue.push(frame(now, false)));
        assert!(queue.push(frame(now, true)));
        assert!(queue.pop(now).unwrap().keyframe());
    }

    #[test]
    fn drops_fresh_deltas_if_their_keyframe_expired() {
        let now = Instant::now();
        let later = now + MAX_AGE;
        let mut queue = VideoBuffer::new(GO_QUEUE_BYTES);
        queue.push(frame(now, true));
        queue.push(frame(now + Duration::from_millis(30), false));
        queue.push(frame(now + Duration::from_millis(60), true));
        queue.push(frame(now + Duration::from_millis(90), false));
        assert!(queue.pop(later).unwrap().keyframe());
        assert!(!queue.pop(later).unwrap().keyframe());
    }

    #[test]
    fn interrupted_frame_discards_remaining_deltas() {
        let now = Instant::now();
        let mut queue = VideoBuffer::new(GO_QUEUE_BYTES);
        queue.push(frame(now, true));
        assert!(queue.pop(now).unwrap().keyframe());
        queue.push(frame(now, false));
        queue.skip_to_keyframe(now);
        assert!(queue.pop(now).is_none());
        assert!(!queue.push(frame(now, false)));
        assert!(queue.push(frame(now, true)));
    }

    #[test]
    fn byte_limit_drops_dependent_frames_and_recovers() {
        let now = Instant::now();
        let mut queue = VideoBuffer::new(4);
        let mut large = frame(now, true);
        large.packet.resize(4, 0);
        assert!(queue.push(large));
        assert!(!queue.push(frame(now, false)));
        assert!(queue.pop(now).is_none());
        assert!(queue.push(frame(now, true)));
        assert_eq!(queue.pop(now).unwrap().packet.len(), 1);
        assert_eq!(queue.queued_bytes, 0);
    }

    #[test]
    fn device_budget_adapts_to_total_and_available_memory() {
        assert_eq!(device_queue_bytes(""), GO_QUEUE_BYTES);
        assert_eq!(device_queue_bytes("MemTotal: 121856 kB\nMemAvailable: 65536 kB"), GO_QUEUE_BYTES);
        assert_eq!(device_queue_bytes("MemTotal: 121856 kB\nMemAvailable: 49152 kB"), 3 * MIB);
        assert_eq!(device_queue_bytes("MemTotal: 121856 kB\nMemAvailable: 16384 kB"), 2 * MIB);
        assert_eq!(device_queue_bytes("MemTotal: 349436 kB\nMemAvailable: 255132 kB"), GO_PLUS_QUEUE_BYTES);
        assert_eq!(device_queue_bytes("MemTotal: 349436 kB\nMemAvailable: 98304 kB"), 12 * MIB);
        assert_eq!(device_queue_bytes("MemTotal: 349436 kB\nMemAvailable: 16384 kB"), 4 * MIB);
        assert_eq!(device_queue_bytes("MemTotal: 349436 kB"), GO_QUEUE_BYTES);
    }

    #[test]
    fn shrinking_keeps_only_decodable_frames_within_budget() {
        let now = Instant::now();
        let mut queue = VideoBuffer::new(4);
        for keyframe in [true, false, true, false] {
            assert!(queue.push(frame(now, keyframe)));
        }
        queue.set_max_bytes(3, now);
        assert_eq!(queue.queued_bytes, 2);
        assert!(queue.pop(now).unwrap().keyframe());
        assert!(!queue.pop(now).unwrap().keyframe());
    }

    #[test]
    fn oversized_keyframe_survives_shrinking_and_pending_deltas() {
        let now = Instant::now();
        let mut queue = VideoBuffer::new(4);
        let mut keyframe = frame(now, true);
        keyframe.packet.resize(6, 0);
        assert!(queue.push(keyframe));
        queue.set_max_bytes(2, now);
        assert!(!queue.push(frame(now, false)));
        assert_eq!(queue.pop(now).unwrap().packet.len(), 6);
        assert!(!queue.push(frame(now, false)));
        assert!(queue.push(frame(now, true)));
        assert!(queue.push(frame(now, false)));
    }
}
