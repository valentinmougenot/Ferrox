use std::{
    collections::HashMap,
    sync::{Arc, atomic::Ordering},
};

use ferrox_core::PageId;
use ferrox_storage::PageStore;
use parking_lot::{Mutex, RwLock};

use crate::{
    error::{BufferError, Result},
    eviction::Eviction,
    frame::Frame,
    guard::{PageGuard, PageGuardMut},
};

pub struct BufferPool<S: PageStore, E: Eviction> {
    frames: Vec<Arc<RwLock<Frame>>>,
    page_table: Mutex<HashMap<PageId, usize>>,
    store: S,
    eviction: E,
}

impl<S: PageStore, E: Eviction> BufferPool<S, E> {
    pub fn new(capacity: usize, store: S, eviction: E) -> Self {
        Self {
            frames: (0..capacity)
                .map(|_| Arc::new(RwLock::new(Frame::empty())))
                .collect(),
            page_table: Mutex::new(HashMap::with_capacity(capacity)),
            store,
            eviction,
        }
    }

    pub fn pin_page(&self, page_id: PageId) -> Result<PageGuard> {
        let page_table = self.page_table.lock();

        if let Some(pos) = page_table.get(&page_id) {
            let pos = *pos;
            drop(page_table);
            let frame = self.frames[pos].write_arc();
            frame.pin_count.fetch_add(1, Ordering::Relaxed);
            drop(frame);
            self.eviction.notify_access(pos);
            let frame = self.frames[pos].read_arc();
            return Ok(PageGuard::new(frame));
        }
        drop(page_table);

        let mut evict_pos = self
            .frames
            .iter()
            .position(|f| f.read_arc().page_id.is_none());

        if evict_pos.is_none() {
            evict_pos = self.eviction.evict(
                &self
                    .frames
                    .iter()
                    .map(|f| f.read_arc().pin_count.load(Ordering::Acquire))
                    .collect::<Vec<_>>(),
            );
            if evict_pos.is_none() {
                return Err(BufferError::BufferPoolFull);
            }
        }

        let evict_pos = evict_pos.unwrap();
        let mut frame = self.frames[evict_pos].write_arc();
        {
            let page_table = self.page_table.lock();
            if let Some(pos) = page_table.get(&page_id) {
                let pos = *pos;
                drop(page_table);
                let frame = self.frames[pos].write_arc();
                frame.pin_count.fetch_add(1, Ordering::Relaxed);
                drop(frame);
                self.eviction.notify_access(pos);
                let frame = self.frames[pos].read_arc();
                return Ok(PageGuard::new(frame));
            }
        }

        if let Some(frame_page_id) = frame.page_id {
            if frame.dirty {
                self.store.write_page(frame_page_id, &mut frame.page)?;
            }
            self.page_table.lock().remove(&frame_page_id);
        }
        let page = self.store.read_page(page_id)?;
        let new_frame = Frame::new(page_id, page);
        new_frame.pin_count.fetch_add(1, Ordering::Relaxed);
        *frame = new_frame;
        drop(frame);
        self.page_table.lock().insert(page_id, evict_pos);

        self.eviction.notify_load(evict_pos);
        let frame = self.frames[evict_pos].read_arc();
        Ok(PageGuard::new(frame))
    }

    pub fn pin_page_mut(&self, page_id: PageId) -> Result<PageGuardMut> {
        let page_table = self.page_table.lock();

        if let Some(pos) = page_table.get(&page_id) {
            let pos = *pos;
            drop(page_table);
            let mut frame = self.frames[pos].write_arc();
            frame.pin_count.fetch_add(1, Ordering::Relaxed);
            frame.dirty = true;
            self.eviction.notify_access(pos);
            return Ok(PageGuardMut::new(frame));
        }
        drop(page_table);

        let mut evict_pos = self
            .frames
            .iter()
            .position(|f| f.read_arc().page_id.is_none());

        if evict_pos.is_none() {
            evict_pos = self.eviction.evict(
                &self
                    .frames
                    .iter()
                    .map(|f| f.read_arc().pin_count.load(Ordering::Acquire))
                    .collect::<Vec<_>>(),
            );
            if evict_pos.is_none() {
                return Err(BufferError::BufferPoolFull);
            }
        }

        let evict_pos = evict_pos.unwrap();
        let mut frame = self.frames[evict_pos].write_arc();
        {
            let page_table = self.page_table.lock();
            if let Some(pos) = page_table.get(&page_id) {
                let pos = *pos;
                drop(page_table);
                let mut frame = self.frames[pos].write_arc();
                frame.pin_count.fetch_add(1, Ordering::Relaxed);
                frame.dirty = true;
                self.eviction.notify_access(pos);
                return Ok(PageGuardMut::new(frame));
            }
        }

        if let Some(frame_page_id) = frame.page_id {
            if frame.dirty {
                self.store.write_page(frame_page_id, &mut frame.page)?;
            }
            self.page_table.lock().remove(&frame_page_id);
        }
        let page = self.store.read_page(page_id)?;
        let mut new_frame = Frame::new(page_id, page);
        new_frame.pin_count.fetch_add(1, Ordering::Relaxed);
        new_frame.dirty = true;
        *frame = new_frame;
        self.page_table.lock().insert(page_id, evict_pos);

        self.eviction.notify_load(evict_pos);
        Ok(PageGuardMut::new(frame))
    }

    pub fn flush_all(&self) -> Result<()> {
        for frame in &self.frames {
            let mut frame = frame.write_arc();
            if let Some(page_id) = frame.page_id
                && frame.dirty
            {
                self.store.write_page(page_id, &mut frame.page)?;
                frame.dirty = false;
            }
        }

        Ok(())
    }
}
