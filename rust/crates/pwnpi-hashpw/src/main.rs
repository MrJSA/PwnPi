use anyhow::Result;
use clap::Parser;
use pwnpi_core::AuthStore;
use std::io::{self, Read};
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "pwnpi-hashpw", about = "Bootstrap or verify PwnPi bcrypt credentials")]
struct Args {
    #[arg(long, default_value = "admin")]
    username: String,

    #[arg(long, default_value = "/etc/pwnpi/auth.json")]
    output: PathBuf,

    #[arg(long)]
    verify: bool,
}

fn main() -> Result<()> {
    let args = Args::parse();
    let mut pw = String::new();
    io::stdin().read_to_string(&mut pw)?;
    let pw = pw.trim_end_matches(&['\r', '\n'][..]);

    let store = AuthStore::open(&args.output)?;
    if args.verify {
        if store.verify(&args.username, pw) {
            println!("ok");
            return Ok(());
        }
        anyhow::bail!("password mismatch");
    }

    store.set_password(&args.username, pw)?;
    eprintln!("wrote credentials for {:?} to {}", args.username, args.output.display());
    Ok(())
}
