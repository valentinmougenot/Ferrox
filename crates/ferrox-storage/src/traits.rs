use crate::error::Result;
use ferrox_core::{Page, PageId};

pub trait PageStore: Send + Sync {
    fn read_page(&self, page_id: PageId) -> Result<Page>;
    fn write_page(&self, page_id: PageId, page: &mut Page) -> Result<()>;
    fn allocate_page(&self) -> Result<PageId>;
    fn free_page(&self, page_id: PageId) -> Result<()>;
    fn flush(&self) -> Result<()>;
    fn page_count(&self) -> u64;
}
