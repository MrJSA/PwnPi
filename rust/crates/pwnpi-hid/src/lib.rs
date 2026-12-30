pub mod ducky;
pub mod keymap;

use anyhow::{Context, Result};
use keymap::Keymap;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::watch;
use tracing::{info, warn};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HidJobInfo {
    pub id: String,
    pub name: String,
    pub layout: String,
    pub running: bool,
}

/// Manages HID keyboard/mouse injection and parallel DuckyScript jobs.
pub struct HidManager {
    keymaps_dir: PathBuf,
    keyboard_dev: PathBuf,
    mouse_dev: PathBuf,
    jobs: Arc<Mutex<HashMap<String, (HidJobInfo, watch::Sender<bool>)>>>,
}

impl HidManager {
    pub fn new(keymaps_dir: impl AsRef<Path>) -> Self {
        Self {
            keymaps_dir: keymaps_dir.as_ref().to_path_buf(),
            keyboard_dev: PathBuf::from("/dev/hidg0"),
            mouse_dev: PathBuf::from("/dev/hidg1"),
            jobs: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn list_layouts(&self) -> Vec<String> {
        keymap::list_layouts(&self.keymaps_dir)
    }

    pub fn list_jobs(&self) -> Vec<HidJobInfo> {
        self.jobs
            .lock()
            .expect("jobs lock")
            .values()
            .map(|(info, _)| info.clone())
            .collect()
    }

    pub fn cancel_job(&self, id: &str) -> bool {
        let guard = self.jobs.lock().expect("jobs lock");
        if let Some((_, tx)) = guard.get(id) {
            let _ = tx.send(true);
            return true;
        }
        false
    }

    pub fn cancel_all(&self) {
        let guard = self.jobs.lock().expect("jobs lock");
        for (_, tx) in guard.values() {
            let _ = tx.send(true);
        }
    }

    /// Type UTF-8 text immediately using the chosen keyboard layout.
    pub async fn type_text(&self, text: &str, layout: &str, delay_ms: u64) -> Result<()> {
        let km = Keymap::load(&self.keymaps_dir, layout)?;
        let dev = self.keyboard_dev.clone();
        let text = text.to_string();
        tokio::task::spawn_blocking(move || -> Result<()> {
            let mut f = OpenOptions::new()
                .write(true)
                .open(&dev)
                .with_context(|| format!("opening keyboard HID device {}", dev.display()))?;
            for ch in text.chars() {
                if let Some(strokes) = km.lookup_char(ch) {
                    for &(mods, keycode) in strokes {
                        write_key_report(&mut f, mods, keycode)?;
                    }
                    if delay_ms > 0 {
                        std::thread::sleep(Duration::from_millis(delay_ms));
                    }
                }
            }
            Ok(())
        })
        .await??;
        Ok(())
    }

    /// Move mouse relatively (`dx`, `dy`, `wheel`) and/or click buttons (bitmask: 1=L, 2=R, 4=M).
    pub async fn mouse_report(&self, buttons: u8, dx: i8, dy: i8, wheel: i8) -> Result<()> {
        let dev = self.mouse_dev.clone();
        tokio::task::spawn_blocking(move || -> Result<()> {
            let mut f = OpenOptions::new()
                .write(true)
                .open(&dev)
                .with_context(|| format!("opening mouse HID device {}", dev.display()))?;
            f.write_all(&[buttons, dx as u8, dy as u8, wheel as u8])?;
            Ok(())
        })
        .await??;
        Ok(())
    }

    /// Spawn a DuckyScript job in the background and return its job ID.
    pub fn start_ducky_script(
        &self,
        name: String,
        script: String,
        layout: String,
    ) -> Result<HidJobInfo> {
        let km = Keymap::load(&self.keymaps_dir, &layout)?;
        let commands = ducky::parse_ducky(&script, &km)?;
        let id = Uuid::new_v4().to_string();
        let info = HidJobInfo {
            id: id.clone(),
            name,
            layout,
            running: true,
        };
        let (tx, rx) = watch::channel(false);
        {
            let mut guard = self.jobs.lock().expect("jobs lock");
            guard.insert(id.clone(), (info.clone(), tx));
        }

        let dev = self.keyboard_dev.clone();
        let jobs = Arc::clone(&self.jobs);
        let job_id = id.clone();

        tokio::spawn(async move {
            info!("starting HID DuckyScript job {}", job_id);
            let res = tokio::task::spawn_blocking(move || {
                ducky::execute_ducky(&dev, &km, &commands, rx)
            })
            .await;
            if let Err(e) = res {
                warn!("HID job {} join error: {e}", job_id);
            } else if let Ok(Err(e)) = res {
                warn!("HID job {} failed: {e}", job_id);
            }
            jobs.lock().expect("jobs lock").remove(&job_id);
            info!("HID job {} finished", job_id);
        });

        Ok(info)
    }
}

/// Write a single keypress (press + small hold + release + gap) to an open `/dev/hidg0`.
pub fn write_key_report(f: &mut File, mods: u8, keycode: u8) -> Result<()> {
    f.write_all(&[mods, 0, keycode, 0, 0, 0, 0, 0])?;
    std::thread::sleep(Duration::from_millis(8));
    f.write_all(&[0, 0, 0, 0, 0, 0, 0, 0])?;
    std::thread::sleep(Duration::from_millis(8));
    Ok(())
}
