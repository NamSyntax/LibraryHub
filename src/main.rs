mod server;
mod store;
use clap::{Parser, Subcommand};
use std::{env, path::PathBuf, process::ExitCode};

#[derive(Parser)]
#[command(version, about)]
struct Args {
    /// SQLite file. Defaults to $XDG_DATA_HOME/loanleaf/desk.sqlite3
    #[arg(long, global = true)]
    db: Option<PathBuf>,
    /// Local port, 0 selects a free one
    #[arg(long, default_value_t = 4351, global = true)]
    port: u16,
    #[command(subcommand)]
    command: Option<Command>,
}
#[derive(Subcommand)]
enum Command {
    /// Try a temporary library in memory
    Demo,
    /// Verify database integrity
    Check,
    /// Create and verify a new database copy
    Backup { file: PathBuf },
}
fn default_path() -> Option<PathBuf> {
    env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/share")))
        .map(|p| p.join("loanleaf/desk.sqlite3"))
}
async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    if matches!(args.command, Some(Command::Demo)) {
        if args.db.is_some() {
            return Err("Demo uses memory only. Omit --db.".into());
        }
        return server::serve(
            store::demo(chrono::Local::now().date_naive())?,
            true,
            args.port,
        )
        .await;
    }
    let file = args
        .db
        .or_else(default_path)
        .ok_or("Pass --db FILE or set HOME.")?;
    let c = store::open(&file, args.command.is_none())?;
    match args.command {
        Some(Command::Check) => {
            store::check(&c)?;
            println!("Verified {}", file.display())
        }
        Some(Command::Backup { file }) => {
            store::backup(&c, &file)?;
            println!("Backup verified: {}", file.display())
        }
        None => {
            println!("Database: {}", file.display());
            server::serve(c, false, args.port).await?
        }
        _ => unreachable!(),
    }
    Ok(())
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    if let Err(e) = run().await {
        eprintln!("Loanleaf: {e}");
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
