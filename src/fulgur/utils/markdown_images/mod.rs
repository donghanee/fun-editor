// Modified for Funiz Editor. Original Fulgur license and notices apply.
//! Resolve Markdown preview images and require permission for remote content.

mod image_source;
mod rewrite;

pub use image_source::workspace_image_source;
pub use rewrite::{RewriteOffsets, RewrittenMarkdown, prepare_math};

#[cfg(test)]
mod test_helpers {
    use gpui_kit::http_client::Url;
    use std::path::PathBuf;

    pub(super) fn base() -> PathBuf {
        if cfg!(windows) {
            PathBuf::from(r"C:\docs")
        } else {
            PathBuf::from("/docs")
        }
    }

    pub(super) fn expected_url(relative: &str) -> String {
        Url::from_file_path(base().join(relative))
            .unwrap()
            .to_string()
    }
}
