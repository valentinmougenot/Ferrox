use ferrox_core::PageId;

#[derive(Debug, thiserror::Error)]
pub enum BufferError {
    #[error("buffer pool is full — all frames pinned")]
    BufferPoolFull,

    #[error("page {0:?} not found")]
    PageNotFound(PageId),

    #[error("frame is not pinned")]
    FrameNotPinned,

    #[error("storage error: {0}")]
    Storage(#[from] ferrox_storage::PageStoreError),
}

pub type Result<T> = std::result::Result<T, BufferError>;
