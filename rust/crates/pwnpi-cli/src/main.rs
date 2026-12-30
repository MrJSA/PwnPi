use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use serde_json::json;
use std::fs;
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "pwnpi", about = "PwnPi command-line client")]
struct Cli {
    #[arg(long, env = "PWNPI_HOST", default_value = "http://127.0.0.1:8000")]
    host: String,

    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Authenticate and cache a bearer token at ~/.pwnpi/token
    Login {
        #[arg(long, default_value = "admin")]
        username: String,
        #[arg(long)]
        password: String,
    },
    /// Show overall daemon, USB, WiFi, Bluetooth, and network status
    Status,
    /// Type text immediately on the USB HID keyboard
    Type {
        text: String,
        #[arg(long, default_value = "us")]
        layout: String,
    },
    /// Execute a DuckyScript file on the USB HID keyboard
    Ducky {
        file: PathBuf,
        #[arg(long, default_value = "us")]
        layout: String,
    },
    /// List active DHCP leases across all interfaces
    Leases,
    /// List saved MasterTemplates
    Templates,
    /// Reboot the Raspberry Pi
    Reboot,
}

fn token_path() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/root".into());
    PathBuf::from(home).join(".pwnpi/token")
}

fn read_token() -> Result<String> {
    let p = token_path();
    let tok = fs::read_to_string(&p)
        .with_context(|| format!("not logged in (run `pwnpi login`, missing {})", p.display()))?;
    Ok(tok.trim().to_string())
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let client = reqwest::Client::new();
    let base = cli.host.trim_end_matches('/');

    match cli.cmd {
        Cmd::Login { username, password } => {
            let resp = client
                .post(format!("{base}/api/auth/login"))
                .json(&json!({ "username": username, "password": password }))
                .send()
                .await?;
            if !resp.status().is_success() {
                bail!("login failed: {}", resp.status());
            }
            let body: serde_json::Value = resp.json().await?;
            let token = body["token"].as_str().context("missing token in response")?;
            let p = token_path();
            if let Some(parent) = p.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&p, token)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&p, fs::Permissions::from_mode(0o600))?;
            }
            println!("Logged in as {username}. Token saved to {}", p.display());
        }
        Cmd::Status => {
            let tok = read_token()?;
            let v: serde_json::Value = client
                .get(format!("{base}/api/v1/status"))
                .bearer_auth(tok)
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            println!("{}", serde_json::to_string_pretty(&v)?);
        }
        Cmd::Type { text, layout } => {
            let tok = read_token()?;
            client
                .post(format!("{base}/api/v1/hid/type"))
                .bearer_auth(tok)
                .json(&json!({ "text": text, "layout": layout, "delay_ms": 0 }))
                .send()
                .await?
                .error_for_status()?;
            println!("Typed {} chars ({layout})", text.len());
        }
        Cmd::Ducky { file, layout } => {
            let tok = read_token()?;
            let script = fs::read_to_string(&file)?;
            let name = file
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("script.txt")
                .to_string();
            let v: serde_json::Value = client
                .post(format!("{base}/api/v1/hid/ducky"))
                .bearer_auth(tok)
                .json(&json!({ "name": name, "script": script, "layout": layout }))
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            println!("{}", serde_json::to_string_pretty(&v)?);
        }
        Cmd::Leases => {
            let tok = read_token()?;
            let v: serde_json::Value = client
                .get(format!("{base}/api/v1/network/leases"))
                .bearer_auth(tok)
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            println!("{}", serde_json::to_string_pretty(&v)?);
        }
        Cmd::Templates => {
            let tok = read_token()?;
            let v: serde_json::Value = client
                .get(format!("{base}/api/v1/templates"))
                .bearer_auth(tok)
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            println!("{}", serde_json::to_string_pretty(&v)?);
        }
        Cmd::Reboot => {
            let tok = read_token()?;
            client
                .post(format!("{base}/api/v1/system/reboot"))
                .bearer_auth(tok)
                .send()
                .await?
                .error_for_status()?;
            println!("Rebooting Pi...");
        }
    }

    Ok(())
}
