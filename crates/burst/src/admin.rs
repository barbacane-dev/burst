//! `burst admin create`: creates an admin who signs in with a password
//! (ADR-015), whether or not the instance has users.

use std::io::{BufRead, IsTerminal, Write};
use std::path::PathBuf;

use burst_server::config::Config;
use burst_server::error::ApiError;
use burst_server::services::local_accounts::{self, NewAccount, Origin};
use sqlx::postgres::PgPoolOptions;

pub const USAGE: &str = "\
usage: burst admin create --username NAME [--display-name NAME] [--email ADDRESS] [--config PATH]

Creates an admin who signs in with a password, read from standard input:
  printf '%s' \"$PASSWORD\" | burst admin create --username alice
The database comes from the configuration, as for the server.";

#[derive(Debug, PartialEq, Eq)]
pub struct CreateAdmin {
    pub config: Option<PathBuf>,
    pub username: String,
    pub display_name: Option<String>,
    pub email: Option<String>,
}

/// Parses the arguments after `admin create`.
pub fn parse(args: &[String]) -> Result<CreateAdmin, String> {
    let mut config = None;
    let mut username = None;
    let mut display_name = None;
    let mut email = None;
    let mut args = args.iter();
    while let Some(flag) = args.next() {
        let slot = match flag.as_str() {
            "--config" => &mut config,
            "--username" => &mut username,
            "--display-name" => &mut display_name,
            "--email" => &mut email,
            other => return Err(format!("unknown argument '{other}'")),
        };
        let value = args.next().ok_or_else(|| format!("{flag} needs a value"))?;
        if slot.replace(value.clone()).is_some() {
            return Err(format!("{flag} is given twice"));
        }
    }
    Ok(CreateAdmin {
        config: config.map(PathBuf::from),
        username: username.ok_or("--username is required")?,
        display_name,
        email,
    })
}

/// Creates the admin. The error is a message for the operator.
pub async fn run(command: CreateAdmin) -> Result<(), String> {
    let config = Config::load(command.config.as_deref()).map_err(|e| e.to_string())?;
    let password =
        read_password(&command.username).map_err(|e| format!("cannot read the password: {e}"))?;
    let account = NewAccount::new(
        &command.username,
        command.display_name.as_deref(),
        command.email.as_deref(),
        &password,
    )
    .map_err(message)?;
    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&config.database.url)
        .await
        .map_err(|e| format!("cannot connect to the database: {e}"))?;
    sqlx::migrate!("../../migrations")
        .run(&pool)
        .await
        .map_err(|e| format!("cannot migrate the database: {e}"))?;
    let user = local_accounts::create_admin(&pool, account, Origin::Cli)
        .await
        .map_err(message)?;
    println!(
        "Created admin {} ({})",
        user.username,
        burst_core::id::format_user_id(user.id)
    );
    Ok(())
}

fn message(error: ApiError) -> String {
    match error {
        ApiError::BadRequest(m) | ApiError::Conflict(m) | ApiError::Internal(m) => m,
        other => other.to_string(),
    }
}

/// One line of standard input, without its line ending.
fn read_password(username: &str) -> std::io::Result<String> {
    let stdin = std::io::stdin();
    if stdin.is_terminal() {
        eprint!("Password for {username} (shown as you type): ");
        std::io::stderr().flush()?;
    }
    let mut line = String::new();
    stdin.lock().read_line(&mut line)?;
    Ok(line.trim_end_matches(['\r', '\n']).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|a| a.to_string()).collect()
    }

    #[test]
    fn every_flag_is_read() {
        let command = parse(&args(&[
            "--username",
            "alice",
            "--display-name",
            "Alice Liddell",
            "--email",
            "alice@example.org",
            "--config",
            "/etc/burst.toml",
        ]))
        .expect("valid");
        assert_eq!(
            command,
            CreateAdmin {
                config: Some(PathBuf::from("/etc/burst.toml")),
                username: "alice".into(),
                display_name: Some("Alice Liddell".into()),
                email: Some("alice@example.org".into()),
            }
        );
    }

    #[test]
    fn the_username_is_required_and_flags_need_values() {
        assert!(parse(&args(&["--email", "a@example.org"])).is_err());
        assert!(parse(&args(&["--username"])).is_err());
        assert!(parse(&args(&["--username", "a", "--username", "b"])).is_err());
        assert!(parse(&args(&["--username", "a", "--password", "x"])).is_err());
    }
}
