//! Three.js Cache, with a typed value for each kind of asset.

use std::collections::HashMap;

/// Opt-in asset cache. Disabling hides existing entries without deleting them.
/// FileLoader uses the shared [file cache](super::FILE_CACHE).
pub struct Cache<T> {
    /// Whether lookups and inserts are active. Off by default.
    pub enabled: bool,
    files: HashMap<String, T>,
}

impl<T> Default for Cache<T> {
    fn default() -> Self {
        Self {
            enabled: false,
            files: HashMap::new(),
        }
    }
}

impl<T> Cache<T> {
    /// An empty, disabled cache.
    pub fn new() -> Self {
        Self::default()
    }

    /// Store or replace an asset. Keys include the loader prefix, e.g. "file:a.bin".
    pub fn add(&mut self, key: impl Into<String>, file: T) {
        if self.enabled {
            let key = key.into();
            if !is_blob_url(&key) {
                self.files.insert(key, file);
            }
        }
    }

    /// Borrow a cached asset, if caching is enabled and the URL is reusable.
    pub fn get(&self, key: &str) -> Option<&T> {
        if !self.enabled || is_blob_url(key) {
            return None;
        }
        self.files.get(key)
    }

    /// Evict one entry, even while the cache is disabled.
    pub fn remove(&mut self, key: &str) {
        self.files.remove(key);
    }

    /// Evict all entries without changing the enabled flag.
    pub fn clear(&mut self) {
        self.files.clear();
    }
}

fn is_blob_url(key: &str) -> bool {
    // Three strips the type up to the first colon before calling new URL().
    // Only the scheme matters. Match URL preprocessing without parsing the
    // payload or mistaking a filename containing "blob:" for a URL.
    let url = key.split_once(':').map_or(key, |(_, url)| url);
    url.trim_start_matches(|c: char| c <= ' ')
        .bytes()
        .filter(|b| !matches!(b, b'\t' | b'\n' | b'\r'))
        .take(5)
        .map(|b| b.to_ascii_lowercase())
        .eq(b"blob:".iter().copied())
}
