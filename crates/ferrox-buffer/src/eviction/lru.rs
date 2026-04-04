use std::collections::VecDeque;

use parking_lot::Mutex;

use crate::eviction::Eviction;

pub struct Lru {
    access_order: Mutex<VecDeque<usize>>,
}

impl Lru {
    fn new(capacity: usize) -> Self {
        Self {
            access_order: Mutex::new((0..capacity).collect()),
        }
    }
}

impl Eviction for Lru {
    fn evict(&self, pin_counts: &[u32]) -> Option<usize> {
        self.access_order
            .lock()
            .iter()
            .rev()
            .find(|&&i| pin_counts[i] == 0)
            .cloned()
    }

    fn notify_access(&self, frame_index: usize) {
        let mut access_order = self.access_order.lock();
        access_order.retain(|&o| o != frame_index);
        access_order.push_front(frame_index);
    }

    fn notify_load(&self, frame_index: usize) {
        self.notify_access(frame_index);
    }
}
