//! `pw`: admin and operations CLI for Pennywise 2.0.
//!
//! The CLI never prints vault content. `vault check` unlocks with the user's own
//! password and reports only health problems.

use clap::{Parser, Subcommand};
use pennywise_store::system::{KdfPolicy, Role, System};
use std::io::{BufRead, IsTerminal, Write};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(name = "pw", version, about = "Pennywise 2.0 admin CLI")]
struct Cli {
    /// Data folder (holds system.db and vaults/).
    #[arg(long, env = "PW_DATA", default_value = "data", global = true)]
    data: PathBuf,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Create a new data folder with an empty system.db.
    Init,
    /// Manage users.
    User {
        #[command(subcommand)]
        cmd: UserCmd,
    },
    /// Make a single-use signup link (72 hours).
    Invite {
        /// The new account is an admin.
        #[arg(long)]
        admin: bool,
        /// The address users open, e.g. http://192.168.1.10:8640
        #[arg(long, env = "PW_ORIGIN")]
        origin: Option<String>,
    },
    /// Check a vault's health (asks for that user's password).
    Vault {
        #[command(subcommand)]
        cmd: VaultCmd,
    },
}

#[derive(Subcommand)]
enum UserCmd {
    /// Add a user with an empty, encrypted vault.
    Add {
        username: String,
        /// Make the user an admin.
        #[arg(long)]
        admin: bool,
        /// Read the password from the first line of stdin (for scripts).
        #[arg(long)]
        password_stdin: bool,
    },
    /// List users (no vault content).
    Ls,
}

#[derive(Subcommand)]
enum VaultCmd {
    /// Unlock and run the integrity and ledger checks (never changes the vault).
    Check {
        username: String,
        #[arg(long)]
        password_stdin: bool,
        /// Also compare the derived tables with a full recompute.
        #[arg(long)]
        derived: bool,
    },
}

fn read_line_stdin() -> Result<String, String> {
    let mut s = String::new();
    std::io::stdin()
        .lock()
        .read_line(&mut s)
        .map_err(|e| e.to_string())?;
    Ok(s.trim_end_matches(['\r', '\n']).to_string())
}

fn read_password(prompt: &str, from_stdin: bool, confirm: bool) -> Result<String, String> {
    if from_stdin {
        return read_line_stdin();
    }
    let p = rpassword::prompt_password(prompt).map_err(|e| e.to_string())?;
    if confirm {
        let again = rpassword::prompt_password("Type it again: ").map_err(|e| e.to_string())?;
        if again != p {
            return Err("the passwords are not the same".into());
        }
    }
    Ok(p)
}

fn run(cli: Cli) -> Result<(), String> {
    let e = |err: pennywise_store::Error| err.to_string();
    match cli.cmd {
        Cmd::Init => {
            System::init(&cli.data, KdfPolicy::PRODUCTION)
                .map_err(e)?
                .close()
                .map_err(e)?;
            println!("Created {}", cli.data.join("system.db").display());
        }
        Cmd::Invite { admin, origin } => {
            let mut sys = System::open(&cli.data, KdfPolicy::PRODUCTION).map_err(e)?;
            let role = if admin { Role::Admin } else { Role::User };
            let token = sys.create_invite(None, role).map_err(e)?;
            sys.close().map_err(e)?;
            let base = origin.unwrap_or_default();
            println!("{}/signup#{token}", base.trim_end_matches('/'));
        }
        Cmd::User { cmd: UserCmd::Ls } => {
            let sys = System::open(&cli.data, KdfPolicy::PRODUCTION).map_err(e)?;
            println!(
                "{:<20} {:<6} {:<9} {:<25} LAST LOGIN",
                "USERNAME", "ROLE", "STATE", "CREATED"
            );
            for u in sys.users().map_err(e)? {
                println!(
                    "{:<20} {:<6} {:<9} {:<25} {}",
                    u.username,
                    u.role,
                    u.state,
                    u.created_at,
                    u.last_login_at.as_deref().unwrap_or("-")
                );
            }
        }
        Cmd::User {
            cmd:
                UserCmd::Add {
                    username,
                    admin,
                    password_stdin,
                },
        } => {
            let mut sys = System::open(&cli.data, KdfPolicy::PRODUCTION).map_err(e)?;
            let pw = read_password("New password (12+ characters): ", password_stdin, true)?;
            let role = if admin { Role::Admin } else { Role::User };
            let new = sys.add_user(&username, role, &pw).map_err(e)?;
            println!(
                "Created user {} with an empty encrypted vault.",
                username.to_ascii_lowercase()
            );
            println!();
            println!("RECOVERY CODE (shown only now):");
            println!();
            println!("    {}", new.recovery.display());
            println!();
            println!("Keep it somewhere safe. If the password AND this code are lost,");
            println!("the data in this vault is lost. Nobody can recover it, not even the admin.");
            if !password_stdin && std::io::stdin().is_terminal() {
                let groups = new.recovery.groups();
                loop {
                    print!(
                        "To confirm you saved it, type groups 2 and 7 (for example ABCD WXYZ): "
                    );
                    std::io::stdout().flush().map_err(|e| e.to_string())?;
                    let typed = read_line_stdin()?.to_ascii_uppercase();
                    let parts: Vec<&str> = typed.split_whitespace().collect();
                    if parts == [groups[1], groups[6]] {
                        println!("Confirmed.");
                        break;
                    }
                    println!("That does not match. Look at the code again.");
                }
            }
            sys.close().map_err(e)?;
        }
        Cmd::Vault {
            cmd:
                VaultCmd::Check {
                    username,
                    password_stdin,
                    derived,
                },
        } => {
            let mut sys = System::open(&cli.data, KdfPolicy::PRODUCTION).map_err(e)?;
            let pw = read_password("Password: ", password_stdin, false)?;
            let who = sys.unlock_with_password(&username, &pw).map_err(e)?;
            // A check never changes the vault: pending migrations run at the next unlock.
            let mut vault = sys.open_vault_unmigrated(&who).map_err(e)?;
            let ver = vault.versions().map_err(e)?;
            let mut problems = vault.integrity().map_err(e)?;
            if ver.pending() {
                println!(
                    "needs migration: main v{} to v{}, blobs v{} to v{} (runs at the next unlock)",
                    ver.main.0, ver.main.1, ver.blobs.0, ver.blobs.1
                );
            } else {
                problems.extend(pennywise_store::check::ledger(&vault.main).map_err(e)?);
                if derived {
                    problems.extend(pennywise_store::check::derived(&mut vault.main).map_err(e)?);
                }
            }
            vault.close().map_err(e)?;
            sys.close().map_err(e)?;
            if !problems.is_empty() {
                return Err(format!("vault has problems:\n  {}", problems.join("\n  ")));
            }
            println!("ok");
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("pw: {msg}");
            ExitCode::FAILURE
        }
    }
}
