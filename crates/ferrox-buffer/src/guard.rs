use std::{
    ops::{Deref, DerefMut},
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
};

use ferrox_core::Page;
use parking_lot::{ArcRwLockReadGuard, ArcRwLockWriteGuard, RawRwLock};

use crate::frame::Frame;

pub struct PageGuard {
    pub frame: ArcRwLockReadGuard<RawRwLock, Frame>,
    pin_count: Arc<AtomicU32>,
}

impl PageGuard {
    pub fn new(frame: ArcRwLockReadGuard<RawRwLock, Frame>) -> Self {
        let pin_count = Arc::clone(&frame.pin_count);
        Self { frame, pin_count }
    }
}

impl Deref for PageGuard {
    type Target = Page;

    fn deref(&self) -> &Self::Target {
        &self.frame.page
    }
}

impl Drop for PageGuard {
    fn drop(&mut self) {
        self.pin_count.fetch_sub(1, Ordering::Release);
    }
}

pub struct PageGuardMut {
    pub frame: ArcRwLockWriteGuard<RawRwLock, Frame>,
    pin_count: Arc<AtomicU32>,
}

impl PageGuardMut {
    pub fn new(frame: ArcRwLockWriteGuard<RawRwLock, Frame>) -> Self {
        let pin_count = Arc::clone(&frame.pin_count);
        Self { frame, pin_count }
    }
}

impl Deref for PageGuardMut {
    type Target = Page;

    fn deref(&self) -> &Self::Target {
        &self.frame.page
    }
}

impl DerefMut for PageGuardMut {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.frame.dirty = true;
        &mut self.frame.page
    }
}

impl Drop for PageGuardMut {
    fn drop(&mut self) {
        self.pin_count.fetch_sub(1, Ordering::Release);
    }
}
