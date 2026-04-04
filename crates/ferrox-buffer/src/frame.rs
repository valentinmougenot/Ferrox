use std::sync::{Arc, atomic::AtomicU32};

use ferrox_core::{Page, PageId};

pub struct Frame {
    pub page_id: Option<PageId>,
    pub page: Page,
    pub dirty: bool,
    pub pin_count: Arc<AtomicU32>,
}

impl Frame {
    pub fn new(page_id: PageId, page: Page) -> Self {
        Self {
            page_id: Some(page_id),
            page,
            dirty: false,
            pin_count: Arc::new(AtomicU32::new(0)),
        }
    }

    pub fn empty() -> Self {
        Self {
            page_id: None,
            page: Page::zeroed(),
            dirty: false,
            pin_count: Arc::new(AtomicU32::new(0)),
        }
    }
}
