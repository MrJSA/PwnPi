use anyhow::{Context, Result};
use chrono::{DateTime, Duration, Utc};
use rand::Rng;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::RwLock;
use uuid::Uuid;

/// Unambiguous alphanumeric alphabet (omits 0/O/o and 1/l/I/i).
const READABLE_ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghjkmnpqrstuvwxyz23456789";

pub fn generate_readable_secret(len: usize) -> String {
    let mut rng = rand::thread_rng();
    (0..len)
        .map(|_| {
            let idx = rng.gen_range(0..READABLE_ALPHABET.len());
            READABLE_ALPHABET[idx] as char
        })
        .collect()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct AuthFile {
    users: HashMap<String, String>,
}

pub struct AuthStore {
    path: PathBuf,
    users: RwLock<HashMap<String, String>>,
}

impl AuthStore {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        let users = if path.exists() {
            let raw = fs::read_to_string(&path)
                .with_context(|| format!("reading auth store {}", path.display()))?;
            let parsed: AuthFile = serde_json::from_str(&raw)
                .with_context(|| format!("parsing auth store {}", path.display()))?;
            parsed.users
        } else {
            HashMap::new()
        };
        Ok(Self {
            path,
            users: RwLock::new(users),
        })
    }

    pub fn set_password(&self, username: &str, password: &str) -> Result<()> {
        let hash = bcrypt::hash(password, 10).context("hashing password")?;
        {
            let mut guard = self.users.write().expect("auth lock");
            guard.insert(username.to_string(), hash);
        }
        self.save()
    }

    pub fn verify(&self, username: &str, password: &str) -> bool {
        let guard = self.users.read().expect("auth lock");
        match guard.get(username) {
            Some(hash) => bcrypt::verify(password, hash).unwrap_or(false),
            None => false,
        }
    }

    pub fn has_any_user(&self) -> bool {
        !self.users.read().expect("auth lock").is_empty()
    }

    fn save(&self) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let users = self.users.read().expect("auth lock").clone();
        let data = serde_json::to_string_pretty(&AuthFile { users })?;
        let tmp = self.path.with_extension("json.tmp");
        {
            let mut f = File::create(&tmp)?;
            f.write_all(data.as_bytes())?;
            f.sync_all()?;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600))?;
        }
        fs::rename(&tmp, &self.path)?;
        if let Some(parent) = self.path.parent() {
            if let Ok(dir_f) = File::open(parent) {
                let _ = dir_f.sync_all();
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone)]
struct Session {
    username: String,
    expires_at: DateTime<Utc>,
}

pub struct TokenManager {
    sessions: RwLock<HashMap<String, Session>>,
    ttl: Duration,
}

impl Default for TokenManager {
    fn default() -> Self {
        Self::new(Duration::hours(24))
    }
}

impl TokenManager {
    pub fn new(ttl: Duration) -> Self {
        Self {
            sessions: RwLock::new(HashMap::new()),
            ttl,
        }
    }

    pub fn issue(&self, username: &str) -> String {
        let token = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
        let session = Session {
            username: username.to_string(),
            expires_at: Utc::now() + self.ttl,
        };
        let mut guard = self.sessions.write().expect("token lock");
        guard.insert(token.clone(), session);
        token
    }

    pub fn validate(&self, token: &str) -> Option<String> {
        let now = Utc::now();
        let mut guard = self.sessions.write().expect("token lock");
        if let Some(sess) = guard.get_mut(token) {
            if sess.expires_at > now {
                sess.expires_at = now + self.ttl;
                return Some(sess.username.clone());
            }
            guard.remove(token);
        }
        None
    }

    pub fn revoke(&self, token: &str) {
        self.sessions.write().expect("token lock").remove(token);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auth_store_roundtrip() {
        let dir = std::env::temp_dir().join(format!("pwnpi-auth-test-{}", Uuid::new_v4()));
        let path = dir.join("auth.json");
        let store = AuthStore::open(&path).unwrap();
        assert!(!store.has_any_user());
        store.set_password("admin", "supersecret").unwrap();
        assert!(store.verify("admin", "supersecret"));
        assert!(!store.verify("admin", "wrong"));

        let reopened = AuthStore::open(&path).unwrap();
        assert!(reopened.verify("admin", "supersecret"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn token_issue_validate_revoke() {
        let mgr = TokenManager::default();
        let tok = mgr.issue("admin");
        assert_eq!(mgr.validate(&tok).as_deref(), Some("admin"));
        mgr.revoke(&tok);
        assert_eq!(mgr.validate(&tok), None);
    }
}
