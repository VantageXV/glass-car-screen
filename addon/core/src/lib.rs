//! Stands in for LarpMoreBetter's `larp-core`: where the add-on keeps what it
//! remembers, which is the folder it is in.

use std::path::PathBuf;
use std::sync::OnceLock;

/// The add-on's own file. Set before anything else runs.
pub static ADDON: OnceLock<PathBuf> = OnceLock::new();

pub struct Config;

impl Config {
    pub fn load() -> anyhow::Result<Self> {
        Ok(Self)
    }

    pub fn data_subdir(&self, _: &str) -> anyhow::Result<PathBuf> {
        let folder = ADDON.get().and_then(|a| a.parent());
        folder.map(Into::into).ok_or_else(|| anyhow::anyhow!("the add-on's folder is not known"))
    }
}
