use crate::config::MasterTemplate;
use anyhow::{bail, Context, Result};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

/// Atomic JSON file-backed store for PwnPi templates on /data/db.
#[derive(Debug, Clone)]
pub struct TemplateStore {
    dir: PathBuf,
}

impl TemplateStore {
    pub fn open(dir: impl AsRef<Path>) -> Result<Self> {
        let dir = dir.as_ref().to_path_buf();
        fs::create_dir_all(&dir)
            .with_context(|| format!("creating template store {}", dir.display()))?;
        Ok(Self { dir })
    }

    fn safe_path(&self, name: &str) -> Result<PathBuf> {
        if name.is_empty()
            || name.contains('/')
            || name.contains('\\')
            || name.contains("..")
            || !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            bail!("invalid template name: {name:?}");
        }
        Ok(self.dir.join(format!("{name}.json")))
    }

    pub fn list(&self) -> Result<Vec<String>> {
        let mut names = Vec::new();
        for entry in fs::read_dir(&self.dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("json") {
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                    names.push(stem.to_string());
                }
            }
        }
        names.sort();
        Ok(names)
    }

    pub fn load(&self, name: &str) -> Result<MasterTemplate> {
        let path = self.safe_path(name)?;
        let raw = fs::read_to_string(&path)
            .with_context(|| format!("reading template {name}"))?;
        let tpl: MasterTemplate = serde_json::from_str(&raw)
            .with_context(|| format!("parsing template {name}"))?;
        Ok(tpl)
    }

    pub fn load_or_default_startup(&self) -> Result<MasterTemplate> {
        let path = self.safe_path("startup")?;
        if path.exists() {
            match self.load("startup") {
                Ok(tpl) => return Ok(tpl),
                Err(e) => {
                    eprintln!("warning: startup template corrupted ({e:#}); regenerating default");
                }
            }
        }
        let tpl = MasterTemplate::default();
        self.save(&tpl)?;
        Ok(tpl)
    }

    pub fn save(&self, tpl: &MasterTemplate) -> Result<()> {
        let path = self.safe_path(&tpl.name)?;
        let tmp = path.with_extension("json.tmp");
        let raw = serde_json::to_string_pretty(tpl)?;
        {
            let mut f = File::create(&tmp)?;
            f.write_all(raw.as_bytes())?;
            f.sync_all()?;
        }
        fs::rename(&tmp, &path)?;
        if let Ok(dir_f) = File::open(&self.dir) {
            let _ = dir_f.sync_all();
        }
        Ok(())
    }

    pub fn delete(&self, name: &str) -> Result<()> {
        let path = self.safe_path(name)?;
        if path.exists() {
            fs::remove_file(path)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn template_store_crud_and_path_guard() {
        let dir = std::env::temp_dir().join(format!("pwnpi-store-test-{}", Uuid::new_v4()));
        let store = TemplateStore::open(&dir).unwrap();
        let startup = store.load_or_default_startup().unwrap();
        assert_eq!(startup.name, "startup");
        assert_eq!(store.list().unwrap(), vec!["startup".to_string()]);
        assert!(store.load("../etc/passwd").is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}
