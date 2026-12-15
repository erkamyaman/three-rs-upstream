//! Three.js LoaderUtils. These manipulate asset URL strings, not local paths.

/// Utilities for resolving resource references in loaded assets.
pub struct LoaderUtils;

impl LoaderUtils {
    /// Retain the trailing slash. An unqualified file is relative to "./".
    pub fn extract_url_base(url: &str) -> &str {
        url.rfind('/').map_or("./", |i| &url[..=i])
    }

    /// Mirror LoaderUtils.resolveURL, including the literal concatenation of
    /// relative paths. Browser URL normalization happens after this step.
    pub fn resolve_url(url: &str, base: &str) -> String {
        fn http_prefix(s: &str) -> Option<usize> {
            [8, 7].into_iter().find(|&n| {
                s.get(..n).is_some_and(|prefix| {
                    prefix.eq_ignore_ascii_case("http://")
                        || prefix.eq_ignore_ascii_case("https://")
                })
            })
        }
        let single_line = !url.contains(['\r', '\n', '\u{2028}', '\u{2029}']);
        if url.is_empty()
            || url.starts_with("//")
            || http_prefix(url).is_some()
            || (single_line
                && url.get(..5).is_some_and(|s| {
                    s.eq_ignore_ascii_case("blob:")
                        || (s.eq_ignore_ascii_case("data:") && url.contains(','))
                }))
        {
            return url.to_owned();
        }
        let mut base = base;
        if url.starts_with('/') {
            if let Some(start) = http_prefix(base) {
                if let Some(end) = base[start..].find('/').filter(|&n| n > 0) {
                    base = &base[..start + end];
                }
            }
        }
        format!("{base}{url}")
    }
}
