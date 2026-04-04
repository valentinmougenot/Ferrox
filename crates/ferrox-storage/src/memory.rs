use std::{collections::HashMap, sync::RwLock};

use ferrox_core::{Page, PageId};

use crate::{PageStoreError, error::Result, traits::PageStore};

pub struct InMemoryPageStore {
    pages: RwLock<HashMap<PageId, Page>>,
    free_list: RwLock<Vec<PageId>>,
    next_id: RwLock<u64>,
}

impl InMemoryPageStore {
    pub fn new() -> Self {
        Self {
            pages: RwLock::new(HashMap::new()),
            free_list: RwLock::new(Vec::new()),
            next_id: RwLock::new(0),
        }
    }
}

impl PageStore for InMemoryPageStore {
    fn read_page(&self, page_id: PageId) -> Result<Page> {
        let pages = self.pages.read().unwrap();
        pages
            .get(&page_id)
            .cloned()
            .ok_or(PageStoreError::PageNotFound(page_id))
    }

    fn write_page(&self, page_id: PageId, page: &mut Page) -> Result<()> {
        let mut pages = self.pages.write().unwrap();
        pages.insert(page_id, page.clone());
        Ok(())
    }

    fn allocate_page(&self) -> Result<PageId> {
        let mut free_list = self.free_list.write().unwrap();
        let id = if let Some(page_id) = free_list.pop() {
            page_id
        } else {
            let mut next_id = self.next_id.write().unwrap();
            let id = PageId(*next_id);
            *next_id += 1;
            id
        };

        let mut pages = self.pages.write().unwrap();
        pages.insert(id, Page::zeroed());
        Ok(id)
    }

    fn free_page(&self, page_id: PageId) -> Result<()> {
        let mut free_list = self.free_list.write().unwrap();
        if free_list.contains(&page_id) {
            return Err(PageStoreError::PageAlreadyFree(page_id));
        }
        let mut pages = self.pages.write().unwrap();
        pages
            .remove(&page_id)
            .ok_or(PageStoreError::PageNotFound(page_id))?;
        free_list.push(page_id);
        Ok(())
    }

    fn flush(&self) -> Result<()> {
        Ok(())
    }

    fn page_count(&self) -> u64 {
        let pages = self.pages.read().unwrap();
        pages.len() as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_allocate_increments_page_count() {
        let store = InMemoryPageStore::new();
        assert_eq!(store.page_count(), 0);
        store.allocate_page().unwrap();
        assert_eq!(store.page_count(), 1);
    }

    #[test]
    fn test_write_then_read() {
        let store = InMemoryPageStore::new();
        let page_id = store.allocate_page().unwrap();
        let mut page = Page::zeroed();
        page.0[24] = 42;
        store.write_page(page_id, &mut page).unwrap();
        let read_back = store.read_page(page_id).unwrap();
        assert_eq!(read_back.0[24], 42);
    }

    #[test]
    fn test_read_nonexistent_page() {
        let store = InMemoryPageStore::new();
        let err = store.read_page(PageId(42)).unwrap_err();
        assert!(matches!(err, PageStoreError::PageNotFound(_)));
    }

    #[test]
    fn test_free_then_reallocate() {
        let store = InMemoryPageStore::new();
        let page_id = store.allocate_page().unwrap();
        store.free_page(page_id).unwrap();
        let _ = store.allocate_page().unwrap();
    }

    #[test]
    fn test_free_nonexistent_page() {
        let store = InMemoryPageStore::new();
        let err = store.free_page(PageId(42)).unwrap_err();
        assert!(matches!(err, PageStoreError::PageNotFound(_)));
    }

    #[test]
    fn test_free_already_free_page() {
        let store = InMemoryPageStore::new();
        let page_id = store.allocate_page().unwrap();
        store.free_page(page_id).unwrap();
        let err = store.free_page(page_id).unwrap_err();
        assert!(matches!(err, PageStoreError::PageAlreadyFree(_)));
    }

    #[test]
    fn test_concurrent_reads_writes() {
        use std::sync::Arc;
        use std::thread;

        let store = Arc::new(InMemoryPageStore::new());
        let mut handles = vec![];

        for _ in 0..8 {
            let store = Arc::clone(&store);
            handles.push(thread::spawn(move || {
                let page_id = store.allocate_page().unwrap();
                let mut page = Page::zeroed();
                page.0[24] = 42;
                store.write_page(page_id, &mut page).unwrap();
                let read_back = store.read_page(page_id).unwrap();
                assert_eq!(read_back.0[24], 42);
            }));
        }

        for handle in handles {
            handle.join().unwrap();
        }
    }
}
