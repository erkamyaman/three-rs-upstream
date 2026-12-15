//! FileLoader over the synchronous asset interface. No browser fetch or DOM.

use super::{AbortSignal, Cache, Loader, LoadingManager};
use crate::error::Error;
use std::cell::RefCell;
use std::io::{Error as IoError, ErrorKind};
use std::ops::{Deref, DerefMut};
use std::path::Path;
use std::rc::Rc;

thread_local! {
    /// FileLoader cache for this thread, initially off. Cache entries use
    /// "file:" followed by the resolved URL. All response types share a key.
    pub static FILE_CACHE: RefCell<Cache<Rc<FileData>>> = RefCell::new(Cache::new());
}

/// Supported local response formats. Document responses require a DOM.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResponseType {
    /// The default response, decoded as UTF-8.
    #[default]
    Text,
    /// Decode as JSON.
    Json,
    /// Raw bytes.
    ArrayBuffer,
    /// Raw bytes of a local blob.
    Blob,
}

/// Decoded result stored by the loader cache.
#[derive(Debug, PartialEq)]
pub enum FileData {
    /// UTF-8 text with replacement characters for malformed sequences.
    Text(String),
    /// Parsed JSON.
    Json(serde_json::Value),
    /// Bytes for an array buffer.
    ArrayBuffer(Vec<u8>),
    /// Blob payload, without an HTTP content type.
    Blob(Vec<u8>),
}

/// Read a local file or a preloaded wasm asset. The manager sees starts and
/// completions even for cache hits, and an error followed by completion on
/// failure. Loading is synchronous, so callbacks run before load returns.
#[derive(Default)]
pub struct FileLoader {
    /// Inherited settings, reachable through Deref.
    pub loader: Loader,
    /// Format requested for a cache miss.
    pub response_type: ResponseType,
    /// MIME hint for text responses. Local text decoding supports UTF-8.
    pub mime_type: String,
    signal: RefCell<Rc<AbortSignal>>,
}

impl Deref for FileLoader {
    type Target = Loader;
    fn deref(&self) -> &Loader {
        &self.loader
    }
}

impl DerefMut for FileLoader {
    fn deref_mut(&mut self) -> &mut Loader {
        &mut self.loader
    }
}

impl FileLoader {
    /// Construct a text loader using the shared default manager.
    pub fn new() -> Self {
        Self::default()
    }

    /// Use an explicit manager with the same file cache.
    pub fn with_manager(manager: LoadingManager) -> Self {
        Self {
            loader: Loader::with_manager(manager),
            response_type: ResponseType::default(),
            mime_type: String::new(),
            signal: RefCell::default(),
        }
    }

    super::loader::loader_setters!();

    /// Choose how to decode future cache misses.
    pub fn set_response_type(&mut self, value: ResponseType) -> &mut Self {
        self.response_type = value;
        self
    }

    /// Set the MIME hint for text responses.
    pub fn set_mime_type(&mut self, value: impl Into<String>) -> &mut Self {
        self.mime_type = value.into();
        self
    }

    /// Cancel this loader's outstanding request without affecting other loaders.
    pub fn abort(&self) -> &Self {
        self.signal.take().abort();
        self
    }

    /// Resolve the path, then return the cached object or read through crate::io.
    /// Cancellation from a start callback can prevent a read. An in-flight
    /// synchronous filesystem call cannot be interrupted.
    pub fn load(&self, path: impl AsRef<Path>) -> Result<Rc<FileData>, Error> {
        let path = path.as_ref();
        let name = path.to_str().ok_or_else(|| {
            Error::io(
                path,
                IoError::new(ErrorKind::InvalidInput, "asset path is not UTF-8"),
            )
        })?;
        let url = self.manager.resolve_url(&format!("{}{name}", self.path));
        let key = format!("file:{url}");
        let cached = FILE_CACHE.with_borrow(|cache| cache.get(&key).cloned());
        if let Some(file) = cached {
            self.manager.item_start(&url);
            self.manager.item_end(&url);
            return Ok(file);
        }

        let local = self.signal.borrow().clone();
        let batch = self.manager.abort_signal();
        self.manager.item_start(&url);
        let result = if local.aborted() || batch.aborted() {
            Err(Error::io(
                &url,
                IoError::new(ErrorKind::Interrupted, "load aborted"),
            ))
        } else {
            self.read(Path::new(&url)).map(Rc::new)
        };
        match &result {
            Ok(file) => FILE_CACHE.with_borrow_mut(|cache| cache.add(key, file.clone())),
            Err(_) => self.manager.item_error(&url),
        }
        self.manager.item_end(&url);
        result
    }

    fn read(&self, path: &Path) -> Result<FileData, Error> {
        let bytes = crate::io::read(path)?;
        match self.response_type {
            ResponseType::ArrayBuffer => Ok(FileData::ArrayBuffer(bytes)),
            ResponseType::Blob => Ok(FileData::Blob(bytes)),
            ResponseType::Json => {
                let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
                serde_json::from_str(&String::from_utf8_lossy(bytes))
                    .map(FileData::Json)
                    .map_err(|source| Error::Json {
                        path: Some(path.to_owned()),
                        source,
                    })
            }
            ResponseType::Text => {
                let mime = self.mime_type.to_ascii_lowercase();
                if let Some((_, tail)) = mime.split_once("charset=") {
                    let label = tail
                        .strip_prefix('"')
                        .unwrap_or(tail)
                        .split([';', '"', ' ', '\t', '\n', '\r'])
                        .next()
                        .unwrap_or_default();
                    if !matches!(
                        label,
                        "" | "utf-8"
                            | "utf8"
                            | "unicode-1-1-utf-8"
                            | "unicode11utf8"
                            | "unicode20utf8"
                            | "x-unicode20utf8"
                    ) {
                        return Err(Error::io(
                            path,
                            IoError::new(
                                ErrorKind::Unsupported,
                                format!("unsupported local charset {label}"),
                            ),
                        ));
                    }
                }
                // Reuse the file buffer for valid UTF-8. TextDecoder replaces
                // malformed sequences and consumes one leading UTF-8 BOM.
                let mut text = String::from_utf8(bytes)
                    .unwrap_or_else(|err| String::from_utf8_lossy(err.as_bytes()).into_owned());
                if text.starts_with('\u{feff}') {
                    text.remove(0);
                }
                Ok(FileData::Text(text))
            }
        }
    }
}
