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

const SEED_ENV: &str = "CHAFT_INVITE_REDEMPTION_SIGNING_SEED_HEX";
const LEDGER_ID_ENV: &str = "CHAFT_INVITE_REDEMPTION_LEDGER_ID";

#[derive(Parser)]
#[command(about = "Coordinate single-use Chaft workspace invites")]
struct Args {
    /// Existing file containing exactly 32 random bytes for the signing key.
    #[arg(long, value_name = "FILE", required_unless_present = "key_from_env")]
    key_file: Option<PathBuf>,

    /// Read the 32-byte signing seed from the secret environment variable.
    #[arg(long, conflicts_with = "key_file")]
    key_from_env: bool,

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
    #[arg(long, conflicts_with_all = ["initialize_database", "require_ledger_id"])]
    print_public_key: bool,

    /// Initialize a new deployment ledger, print its identity, and exit.
    #[arg(long, conflicts_with = "require_ledger_id")]
    initialize_database: bool,

    /// Serve only an already-initialized ledger matching the pinned environment ID.
    #[arg(long)]
    require_ledger_id: bool,
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();
    let identity = if let Some(path) = args.key_file.as_deref() {
        read_identity(path, args.require_ledger_id || args.initialize_database)?
    } else {
        read_environment_identity()?
    };
    let public_key = encode_hex(&identity.verifying_key_bytes());
    if args.print_public_key {
        println!("{public_key}");
        return Ok(());
    }

    let database = args.database.context("a database file is required")?;
    if args.initialize_database {
        let ledger_id = Ledger::initialize(&database, identity)
            .context("could not initialize a new deployment ledger")?;
        println!("Coordinator public key: {public_key}");
        println!("Deployment ledger ID: {ledger_id}");
        return Ok(());
    }
    let ledger = Arc::new(if args.require_ledger_id || args.key_from_env {
        let expected =
            std::env::var(LEDGER_ID_ENV).context("a pinned deployment ledger ID is required")?;
        Ledger::open_pinned(&database, identity, expected)
            .context("could not open pinned redemption ledger")?
    } else {
        Ledger::open(&database, identity).context("could not open redemption ledger")?
    });
    let listener = TcpListener::bind(args.bind)
        .await
        .context("could not bind coordinator HTTP listener")?;
    eprintln!(
        "Listening on {} with coordinator public key {public_key}",
        listener.local_addr()?
    );
    tokio::select! {
        result = http::serve(listener, ledger) => result.context("coordinator HTTP listener stopped"),
        result = shutdown() => result.context("could not listen for shutdown"),
    }
}

fn read_identity(path: &Path, require_private: bool) -> Result<DeviceIdentity> {
    let file = File::open(path).context("could not open coordinator key file")?;
    if require_private {
        let metadata = file
            .metadata()
            .context("could not inspect coordinator key file")?;
        ensure!(metadata.is_file(), "coordinator key must be a regular file");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            ensure!(
                metadata.permissions().mode() & 0o077 == 0,
                "coordinator key file must be private to its owner"
            );
        }
    }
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

fn read_environment_identity() -> Result<DeviceIdentity> {
    let encoded = Zeroizing::new(
        std::env::var(SEED_ENV).map_err(|_| anyhow::anyhow!("coordinator seed is required"))?,
    );
    let invalid_seed = "coordinator seed must contain 64 lowercase hexadecimal digits";
    ensure!(
        encoded.len() == 64
            && encoded
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)),
        invalid_seed
    );
    let mut seed = Zeroizing::new([0_u8; 32]);
    for (index, byte) in seed.iter_mut().enumerate() {
        let offset = index * 2;
        *byte = u8::from_str_radix(&encoded[offset..offset + 2], 16).context(invalid_seed)?;
    }
    Ok(DeviceIdentity::from_signing_key_bytes(*seed))
}

async fn shutdown() -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut terminate = signal(SignalKind::terminate())?;
        tokio::select! {
            result = tokio::signal::ctrl_c() => result,
            _ = terminate.recv() => Ok(()),
        }
    }
    #[cfg(not(unix))]
    tokio::signal::ctrl_c().await
}
