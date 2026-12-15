//! Shared configuration from three.js Loader.

use super::{default_loading_manager, LoadingManager};
use std::collections::HashMap;

/// Settings inherited by loaders. HTTP options describe a request for hosts
/// that implement one. Local reads use only the path and manager.
#[derive(Clone)]
pub struct Loader {
    /// Shares progress, cancellation and URL rewriting across loaders.
    pub manager: LoadingManager,
    /// Cross-origin policy, initially "anonymous".
    pub cross_origin: String,
    /// Include credentials for cross-origin requests.
    pub with_credentials: bool,
    /// Prefix concatenated with the requested URL before resolution.
    pub path: String,
    /// Prefix for additional resources referenced by an asset.
    pub resource_path: String,
    /// Headers for network-capable hosts.
    pub request_header: HashMap<String, String>,
}

impl Default for Loader {
    fn default() -> Self {
        Self::with_manager(default_loading_manager())
    }
}

// Deref alone would return &mut Loader from FileLoader::set_path, losing
// the concrete type halfway through a chain of setters.
macro_rules! loader_setters {
    () => {
        /// Set the cross-origin policy.
        pub fn set_cross_origin(&mut self, value: impl Into<String>) -> &mut Self {
            self.cross_origin = value.into();
            self
        }

        /// Configure whether to include credentials.
        pub fn set_with_credentials(&mut self, value: bool) -> &mut Self {
            self.with_credentials = value;
            self
        }

        /// Set the literal URL prefix. Include a trailing slash if needed.
        pub fn set_path(&mut self, path: impl Into<String>) -> &mut Self {
            self.path = path.into();
            self
        }

        /// Set the dependent-resource prefix.
        pub fn set_resource_path(&mut self, path: impl Into<String>) -> &mut Self {
            self.resource_path = path.into();
            self
        }

        /// Replace the request headers.
        pub fn set_request_header(
            &mut self,
            headers: std::collections::HashMap<String, String>,
        ) -> &mut Self {
            self.request_header = headers;
            self
        }
    };
}
pub(super) use loader_setters;

impl Loader {
    /// Material name used by Three when an asset has no named material.
    pub const DEFAULT_MATERIAL_NAME: &'static str = "__DEFAULT";

    /// Use the shared default loading manager.
    pub fn new() -> Self {
        Self::default()
    }

    /// Use an explicit loading manager.
    pub fn with_manager(manager: LoadingManager) -> Self {
        Self {
            manager,
            cross_origin: "anonymous".into(),
            with_credentials: false,
            path: String::new(),
            resource_path: String::new(),
            request_header: HashMap::new(),
        }
    }

    loader_setters!();

    /// The base loader has no pending requests to cancel.
    pub fn abort(&self) -> &Self {
        self
    }
}
