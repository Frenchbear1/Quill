use serde::{Deserialize, Serialize};

/// Attribute bits sent to the UI (kept compact on purpose).
pub const A_HIDDEN: u8 = 1;
pub const A_SYSTEM: u8 = 2;
pub const A_READONLY: u8 = 4;
pub const A_LINK: u8 = 8;
/// Online-only (OneDrive etc.): reading it would download it.
pub const A_CLOUD: u8 = 16;

/// One directory entry. Field names are single letters so a 100k-file
/// folder stays small when it crosses the IPC bridge.
#[derive(Debug, Clone, Serialize, Default)]
pub struct Entry {
    /// file name
    pub n: String,
    /// is directory
    pub d: bool,
    /// size in bytes (0 for folders)
    pub s: u64,
    /// modified, unix ms
    pub m: i64,
    /// created, unix ms
    pub c: i64,
    /// attribute bits
    pub a: u8,
    /// parent folder (only set for search results)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub p: Option<String>,
    /// a short note, e.g. why it's recommended (virtual folders only)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub r: Option<String>,
    /// when it was opened or added, unix ms (virtual folders only)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub t: Option<i64>,
    /// best page/slide for a content search hit
    #[serde(skip_serializing_if = "Option::is_none")]
    pub g: Option<u32>,
    /// how many pages/parts matched
    #[serde(skip_serializing_if = "Option::is_none")]
    pub h: Option<u32>,
    /// pages with matches
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pg: Option<Vec<u32>>,
    /// content search: the matching part (for fetching its snippet later)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub x: Option<i64>,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum SortKey {
    #[default]
    Name,
    Modified,
    Created,
    Size,
    Type,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListOpts {
    #[serde(default)]
    pub sort: SortKey,
    #[serde(default)]
    pub desc: bool,
    #[serde(default = "yes")]
    pub folders_first: bool,
    #[serde(default)]
    pub show_hidden: bool,
    #[serde(default)]
    pub dirs_only: bool,
}

fn yes() -> bool {
    true
}

impl Default for ListOpts {
    fn default() -> Self {
        Self {
            sort: SortKey::Name,
            desc: false,
            folders_first: true,
            show_hidden: false,
            dirs_only: false,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Batch {
    /// generation of the listing this batch belongs to
    pub gen: u64,
    /// total number of entries in the listing
    pub total: usize,
    /// offset of the first entry in this batch
    pub offset: usize,
    pub entries: Vec<Entry>,
    pub done: bool,
}
