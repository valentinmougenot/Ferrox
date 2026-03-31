use ferrox_core::PageId;

mod file;
mod memory;
mod traits;

#[derive(Debug, thiserror::Error)]
pub enum PageStoreError {
    #[error("page {0:?} not found")]
    PageNotFound(PageId),

    #[error("page {0:?} has invalid checksum (expected {1:#010x}, got {2:#010x})")]
    ChecksumMismatch(PageId, u32, u32),

    #[error("store is full - cannot allocate new page")]
    StoreFull,

    #[error("page {0:?} has already been free")]
    PageAlreadyFree(PageId),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, PageStoreError>;
