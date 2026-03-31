#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PageId(pub u64);

pub const PAGE_SIZE: usize = 8192;
pub const PAGE_HEADER_SIZE: usize = 24;
pub const PAGE_PAYLOAD_SIZE: usize = PAGE_SIZE - PAGE_HEADER_SIZE;

#[derive(Debug, Clone)]
pub struct Page(pub Box<[u8; PAGE_SIZE]>);

impl Page {
    pub fn zeroed() -> Self {
        Self(Box::new([0; PAGE_SIZE]))
    }

    pub fn read_header(&self) -> PageHeader {
        let raw = &self.0[0..PAGE_HEADER_SIZE];
        let checksum = u32::from_le_bytes(raw[0..4].try_into().unwrap());
        let page_id = PageId(u64::from_le_bytes(raw[4..12].try_into().unwrap()));
        let page_type = PageType::from(u8::from_le_bytes(raw[12..13].try_into().unwrap()));
        let flags = u8::from_le_bytes(raw[13..14].try_into().unwrap());
        let free_space = u16::from_le_bytes(raw[14..16].try_into().unwrap());
        let lsn = u64::from_le_bytes(raw[16..24].try_into().unwrap());

        PageHeader {
            checksum,
            page_id,
            page_type,
            flags,
            free_space,
            lsn,
        }
    }

    pub fn write_header(&mut self, header: &PageHeader) {
        self.0[0..4].copy_from_slice(&header.checksum.to_le_bytes());
        self.0[4..12].copy_from_slice(&header.page_id.0.to_le_bytes());
        self.0[12] = header.page_type as u8;
        self.0[13] = header.flags;
        self.0[14..16].copy_from_slice(&header.free_space.to_le_bytes());
        self.0[16..24].copy_from_slice(&header.lsn.to_le_bytes());
    }

    pub fn read_meta(&self) -> (u64, Vec<PageId>) {
        let payload = &self.0[PAGE_HEADER_SIZE..];
        let page_count = u64::from_le_bytes(payload[0..8].try_into().unwrap());
        let free_list_len = u64::from_le_bytes(payload[8..16].try_into().unwrap());
        let free_list = free_list_len as usize * 8;
        let free_list = payload[16..16 + free_list]
            .chunks_exact(8)
            .map(|chunk| PageId(u64::from_le_bytes(chunk.try_into().unwrap())))
            .collect();

        (page_count, free_list)
    }

    pub fn write_meta(&mut self, page_count: u64, free_list: &[PageId]) {
        assert!(free_list.len() * 8 <= PAGE_PAYLOAD_SIZE - 16);

        self.0[PAGE_HEADER_SIZE..PAGE_HEADER_SIZE + 8].copy_from_slice(&page_count.to_le_bytes());
        self.0[PAGE_HEADER_SIZE + 8..PAGE_HEADER_SIZE + 16]
            .copy_from_slice(&(free_list.len() as u64).to_le_bytes());
        let free_list_raw: Vec<_> = free_list.iter().flat_map(|p| p.0.to_le_bytes()).collect();
        self.0[PAGE_HEADER_SIZE + 16..PAGE_HEADER_SIZE + 16 + free_list_raw.len()]
            .copy_from_slice(&free_list_raw);
    }
}

#[repr(C)]
pub struct PageHeader {
    pub checksum: u32,
    pub page_id: PageId,
    pub page_type: PageType,
    pub flags: u8,
    pub free_space: u16,
    pub lsn: u64,
}

#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PageType {
    Meta = 0,
    BTreeInternal = 1,
    BTreeLeaf = 2,
    Heap = 3,
    Overflow = 4,
    FreeSpace = 255,
}

impl From<u8> for PageType {
    fn from(value: u8) -> Self {
        match value {
            0 => Self::Meta,
            1 => Self::BTreeInternal,
            2 => Self::BTreeLeaf,
            3 => Self::Heap,
            4 => Self::Overflow,
            255 => Self::FreeSpace,
            _ => Self::FreeSpace,
        }
    }
}
