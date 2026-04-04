use std::{fs::File, os::unix::fs::FileExt, path::Path, sync::Mutex};

use ferrox_core::{PAGE_SIZE, Page, PageHeader, PageId, PageType};

use crate::{PageStoreError, error::Result, traits::PageStore};

struct Meta {
    page_count: u64,
    free_list: Vec<PageId>,
}

pub struct FilePageStore {
    file: File,
    meta: Mutex<Meta>,
}

impl FilePageStore {
    pub fn new(path: impl AsRef<Path>) -> Result<Self> {
        let file = File::options()
            .create(true)
            .read(true)
            .write(true)
            .open(path)?;
        if file.metadata()?.len() > 0 {
            let mut buf = [0; PAGE_SIZE];
            file.read_at(&mut buf, 0)?;
            let page = Page(Box::new(buf));
            let checksum = u32::from_le_bytes(page.0[0..4].try_into().unwrap());
            let expected_checksum = crc32fast::hash(&page.0[4..]);
            if checksum != expected_checksum {
                return Err(PageStoreError::ChecksumMismatch(
                    PageId(0),
                    checksum,
                    expected_checksum,
                ));
            }
            let (page_count, free_list) = page.read_meta();

            Ok(Self {
                file,
                meta: Mutex::new(Meta {
                    page_count,
                    free_list,
                }),
            })
        } else {
            let mut page = Page::zeroed();

            let header = PageHeader {
                checksum: 0,
                page_id: PageId(0),
                page_type: PageType::Meta,
                flags: 0,
                free_space: 0,
                lsn: 0,
            };
            page.write_header(&header);

            let meta = Meta {
                page_count: 1,
                free_list: Vec::new(),
            };
            page.write_meta(meta.page_count, &meta.free_list);
            let checksum = crc32fast::hash(&page.0[4..]);
            page.0[0..4].copy_from_slice(&checksum.to_le_bytes());

            file.write_at(&*page.0, 0)?;

            Ok(Self {
                file,
                meta: Mutex::new(meta),
            })
        }
    }
}

impl PageStore for FilePageStore {
    fn read_page(&self, page_id: PageId) -> Result<Page> {
        let offset = page_id.0 * PAGE_SIZE as u64;
        let mut buf = [0; PAGE_SIZE];
        self.file.read_at(&mut buf, offset)?;
        let page = Page(Box::new(buf));

        let checksum = u32::from_le_bytes(page.0[0..4].try_into().unwrap());
        let expected_checksum = crc32fast::hash(&page.0[4..]);
        if checksum != expected_checksum {
            return Err(PageStoreError::ChecksumMismatch(
                page_id,
                checksum,
                expected_checksum,
            ));
        }

        Ok(page)
    }

    fn write_page(&self, page_id: PageId, page: &mut Page) -> Result<()> {
        let offset = page_id.0 * PAGE_SIZE as u64;
        let checksum = crc32fast::hash(&page.0[4..]);
        page.0[0..4].copy_from_slice(&checksum.to_le_bytes());
        self.file.write_at(&*page.0, offset)?;
        Ok(())
    }

    fn allocate_page(&self) -> Result<PageId> {
        let mut meta = self.meta.lock().unwrap();
        if let Some(page_id) = meta.free_list.pop() {
            let mut page = self.read_page(PageId(0))?;
            page.write_meta(meta.page_count, &meta.free_list);
            self.write_page(PageId(0), &mut page)?;
            return Ok(page_id);
        }

        let page_id = PageId(meta.page_count);
        meta.page_count += 1;
        let mut page = Page::zeroed();

        let header = PageHeader {
            checksum: 0,
            page_id: page_id,
            page_type: PageType::FreeSpace,
            flags: 0,
            free_space: 0,
            lsn: 0,
        };
        page.write_header(&header);

        self.write_page(page_id, &mut page)?;

        let mut meta_page = self.read_page(PageId(0))?;
        meta_page.write_meta(meta.page_count, &meta.free_list);
        self.write_page(PageId(0), &mut meta_page)?;

        Ok(page_id)
    }

    fn free_page(&self, page_id: PageId) -> Result<()> {
        let mut meta = self.meta.lock().unwrap();
        if meta.free_list.contains(&page_id) {
            Err(PageStoreError::PageAlreadyFree(page_id))
        } else if page_id.0 >= meta.page_count {
            Err(PageStoreError::PageNotFound(page_id))
        } else {
            let mut page = self.read_page(page_id)?;
            let mut header = page.read_header();
            header.page_type = PageType::FreeSpace;
            page.write_header(&header);
            self.write_page(page_id, &mut page)?;
            meta.free_list.push(page_id);

            let mut meta_page = self.read_page(PageId(0))?;
            meta_page.write_meta(meta.page_count, &meta.free_list);
            self.write_page(PageId(0), &mut meta_page)?;

            Ok(())
        }
    }

    fn flush(&self) -> Result<()> {
        self.file.sync_all()?;
        Ok(())
    }

    fn page_count(&self) -> u64 {
        self.meta.lock().unwrap().page_count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_creates_new_file() {
        let tmp = tempfile::NamedTempFile::new().unwrap();
        let store = FilePageStore::new(tmp.path()).unwrap();
        assert_eq!(store.page_count(), 1);
    }

    #[test]
    fn test_reopens_existing_file() {
        let tmp = tempfile::NamedTempFile::new().unwrap();
        let store = FilePageStore::new(tmp.path()).unwrap();
        store.allocate_page().unwrap();
        assert_eq!(store.page_count(), 2);
        store.flush().unwrap();
        drop(store);
        let store = FilePageStore::new(tmp.path()).unwrap();
        assert_eq!(store.page_count(), 2);
    }

    #[test]
    fn test_write_then_read() {
        let tmp = tempfile::NamedTempFile::new().unwrap();
        let store = FilePageStore::new(tmp.path()).unwrap();
        let mut buf = [0; PAGE_SIZE];
        buf[42] = 183;
        let mut page = Page(Box::new(buf));
        store.write_page(PageId(0), &mut page).unwrap();
        let read_page = store.read_page(PageId(0)).unwrap();
        assert_eq!(read_page.0[42], 183);
    }

    #[test]
    fn test_read_nonexistent_page() {
        let tmp = tempfile::NamedTempFile::new().unwrap();
        let store = FilePageStore::new(tmp.path()).unwrap();
        let err = store.read_page(PageId(42)).unwrap_err();
        assert!(matches!(
            err,
            PageStoreError::ChecksumMismatch(_, _, _) | PageStoreError::Io(_)
        ));
    }

    #[test]
    fn test_free_then_reallocate() {
        let tmp = tempfile::NamedTempFile::new().unwrap();
        let store = FilePageStore::new(tmp.path()).unwrap();
        let page_id = store.allocate_page().unwrap();
        store.free_page(page_id).unwrap();
        let new_page_id = store.allocate_page().unwrap();
        assert_eq!(new_page_id, page_id);
    }

    #[test]
    fn test_free_already_free_page() {
        let tmp = tempfile::NamedTempFile::new().unwrap();
        let store = FilePageStore::new(tmp.path()).unwrap();
        let page_id = store.allocate_page().unwrap();
        store.free_page(page_id).unwrap();
        let err = store.free_page(page_id).unwrap_err();
        assert!(matches!(err, PageStoreError::PageAlreadyFree(_)));
    }

    #[test]
    fn test_checksum_mismatch() {
        let tmp = tempfile::NamedTempFile::new().unwrap();
        let store = FilePageStore::new(tmp.path()).unwrap();
        let page_id = store.allocate_page().unwrap();

        let offset = page_id.0 * PAGE_SIZE as u64;
        use std::os::unix::fs::FileExt;
        store.file.write_at(&[0xFF], offset + 100).unwrap();

        let err = store.read_page(page_id).unwrap_err();
        assert!(matches!(err, PageStoreError::ChecksumMismatch(_, _, _)));
    }

    #[test]
    fn test_free_list_persists_after_reopen() {
        let tmp = tempfile::NamedTempFile::new().unwrap();
        let store = FilePageStore::new(tmp.path()).unwrap();
        let page_id = store.allocate_page().unwrap();
        store.free_page(page_id).unwrap();
        assert!(store.meta.lock().unwrap().free_list.contains(&page_id));
        store.flush().unwrap();
        drop(store);
        let store = FilePageStore::new(tmp.path()).unwrap();
        assert!(store.meta.lock().unwrap().free_list.contains(&page_id));
    }

    #[test]
    fn test_concurrent_reads_writes() {
        use std::sync::Arc;
        use std::thread;

        let tmp = tempfile::NamedTempFile::new().unwrap();
        let store = Arc::new(FilePageStore::new(tmp.path()).unwrap());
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
