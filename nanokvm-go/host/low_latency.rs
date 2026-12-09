//! Bound the H.264 relay backlog without sending delta frames whose references were dropped.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

const MAX_FRAMES: usize = 5;
pub const MAX_FRAME_BYTES: usize = 8 * 1024 * 1024;
pub const DEVICE_QUEUE_BYTES: usize = MAX_FRAME_BYTES;
pub const LINUX_QUEUE_BYTES: usize = MAX_FRAMES * MAX_FRAME_BYTES;
pub const MAX_AGE: Duration = Duration::from_millis(175);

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
        if self.frames.len() == MAX_FRAMES || self.queued_bytes + frame.packet.len() > self.max_bytes {
            self.frames.clear();
            self.queued_bytes = 0;
            self.waiting_for_keyframe = true;
            if frame.packet.len() > self.max_bytes { return false; }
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
        let mut queue = VideoBuffer::new(DEVICE_QUEUE_BYTES);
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
        let mut queue = VideoBuffer::new(DEVICE_QUEUE_BYTES);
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
        let mut queue = VideoBuffer::new(DEVICE_QUEUE_BYTES);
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
}
