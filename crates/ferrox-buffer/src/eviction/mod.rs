use crate::frame::Frame;

mod lru;

pub trait Eviction {
    fn evict(&self, pin_counts: &[u32]) -> Option<usize>;
    fn notify_access(&self, frame_index: usize);
    fn notify_load(&self, frame_index: usize);
}
