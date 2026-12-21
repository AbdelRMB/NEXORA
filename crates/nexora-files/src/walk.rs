//! Every file of a project that is not a Git repository.

use nexora_core::AppError;

use crate::list::{Kind, Root, is_heavy};

/// Most files given.
pub const MAX_WALKED: usize = 100_000;

impl Root {
    /// The path of every file, folders of dependencies and builds left out;
    /// links are not followed. Stops when `cancelled`.
    ///
    /// # Errors
    ///
    /// Those of [`Root::list`] for the folder of the project; a folder that
    /// cannot be read is skipped.
    pub fn walk(&self, cancelled: &dyn Fn() -> bool) -> Result<Vec<String>, AppError> {
        let mut files = Vec::new();
        let mut folders = Vec::new();
        let mut listing = self.list("")?;
        loop {
            for entry in listing.entries {
                match entry.kind {
                    Kind::Folder if entry.link.is_none() && !is_heavy(&entry.name) => {
                        folders.push(entry.path);
                    }
                    Kind::Folder => {}
                    Kind::File => files.push(entry.path),
                }
            }
            if files.len() >= MAX_WALKED || cancelled() {
                files.truncate(MAX_WALKED);
                break;
            }
            let Some(next) = folders.pop() else { break };
            listing = self.list(&next).unwrap_or_default();
        }
        files.sort_unstable();
        Ok(files)
    }
}
