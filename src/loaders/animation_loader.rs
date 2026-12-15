//! Load an array of Three.js animation clips from a local asset.
use crate::animation::AnimationClip;
use crate::error::Error;
use serde_json::Value;
use std::path::Path;

/// Synchronous counterpart of Three's AnimationLoader.
#[derive(Default)]
pub struct AnimationLoader;

impl AnimationLoader {
    /// Create a loader with no additional path prefix.
    pub fn new() -> Self {
        Self
    }

    /// Read the clip array through the same asset interface as the other loaders.
    pub fn load(&self, path: impl AsRef<Path>) -> Result<Vec<AnimationClip>, Error> {
        let path = path.as_ref();
        let text = crate::io::read_to_string(path)?;
        let json = serde_json::from_str(&text).map_err(|source| Error::Json {
            path: Some(path.to_owned()),
            source,
        })?;
        self.parse(&json)
    }

    /// Preserve clip order and return an error for the first invalid entry.
    pub fn parse(&self, json: &Value) -> Result<Vec<AnimationClip>, Error> {
        let clips = json
            .as_array()
            .ok_or(Error::InvalidClipArray { index: None })?;
        clips
            .iter()
            .enumerate()
            .map(|(i, clip)| {
                if !clip.get("tracks").is_some_and(Value::is_array) {
                    return Err(Error::InvalidClipArray { index: Some(i) });
                }
                AnimationClip::parse(clip)
            })
            .collect()
    }
}
