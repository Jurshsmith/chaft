mod http;
mod ledger;

use std::{
    fs::File,
    io::Read,
    net::SocketAddr,
    path::{Path, PathBuf},
    sync::Arc,
};

use anyhow::{Context, Result, ensure};
use chaft_identity::DeviceIdentity;
use clap::Parser;
use tokio::net::TcpListener;
use zeroize::Zeroizing;

use crate::ledger::{Ledger, encode_hex};

#[derive(Parser)]
#[command(about = "Coordinate single-use Chaft workspace invites")]
struct Args {
    /// Existing file containing exactly 32 random bytes for the signing key.
    #[arg(long, value_name = "FILE")]
    key_file: PathBuf,

    /// Persistent local SQLite database.
    #[arg(
        long,
        value_name = "FILE",
        required_unless_present = "print_public_key"
    )]
    database: Option<PathBuf>,

    /// Bind the plaintext HTTP listener for a local client or TLS proxy.
    #[arg(long, default_value = "127.0.0.1:8787")]
    bind: SocketAddr,

    /// Print this coordinator's public key and exit.
    #[arg(long)]
    print_public_key: bool,
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();
    let identity = read_identity(&args.key_file)?;
    let public_key = encode_hex(&identity.verifying_key_bytes());
    if args.print_public_key {
        println!("{public_key}");
        return Ok(());
    }

    let database = args.database.context("a database file is required")?;
    let ledger =
        Arc::new(Ledger::open(&database, identity).context("could not open redemption ledger")?);
    let listener = TcpListener::bind(args.bind)
        .await
        .context("could not bind coordinator HTTP listener")?;
    eprintln!(
        "Listening on {} with coordinator public key {public_key}",
        listener.local_addr()?
    );
    tokio::select! {
        result = http::serve(listener, ledger) => result.context("coordinator HTTP listener stopped"),
        result = tokio::signal::ctrl_c() => result.context("could not listen for shutdown"),
    }
}

fn read_identity(path: &Path) -> Result<DeviceIdentity> {
    let file = File::open(path).context("could not open coordinator key file")?;
    let mut seed = Zeroizing::new([0_u8; 32]);
    let mut bounded = file.take(33);
    bounded
        .read_exact(seed.as_mut())
        .context("coordinator key file must contain 32 bytes")?;
    let mut extra = [0_u8; 1];
    ensure!(
        bounded.read(&mut extra)? == 0,
        "coordinator key file must contain 32 bytes"
    );
    Ok(DeviceIdentity::from_signing_key_bytes(*seed))
}
