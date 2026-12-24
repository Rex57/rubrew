//! The `rubrew` command.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::{env, fs, io};

use clap::{Parser, Subcommand};
use zb_core::Error;
use zb_io::{ApiClient, InstallProgress, Installer, ProgressCallback, create_installer_with};

const USER_AGENT: &str = concat!("rubrew/", env!("CARGO_PKG_VERSION"));
const DOWNLOADS_AT_ONCE: usize = 20;

/// `println!` that goes on when nobody reads the output any more: a panic
/// there would stop an install in the middle.
macro_rules! say {
    ($($text:tt)*) => {{
        use std::io::Write;
        let _ = writeln!(io::stdout(), $($text)*);
    }};
}

/// `say!` for the error output.
macro_rules! complain {
    ($($text:tt)*) => {{
        use std::io::Write;
        let _ = writeln!(io::stderr(), $($text)*);
    }};
}

/// Installs Homebrew packages in its own folder.
#[derive(Parser)]
#[command(
    name = "rubrew",
    version,
    after_help = "The folder is /opt/rubrew, or the one in RUBREW_ROOT."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Install packages
    Install {
        #[arg(required = true)]
        names: Vec<String>,
    },
    /// Show the installed packages and their versions
    List,
    /// Upgrade the named packages, or all packages
    Upgrade { names: Vec<String> },
    /// Remove packages
    #[command(visible_alias = "uninstall")]
    Remove {
        #[arg(required = true)]
        names: Vec<String>,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    forget_zerobrew_settings();
    let result = tokio::runtime::Runtime::new()
        .map_err(Error::exec("cannot start"))
        .and_then(|runtime| runtime.block_on(run(cli.command)));
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            complain!("{}", sentence(&e));
            ExitCode::FAILURE
        }
    }
}

/// The engine has settings of its own for zerobrew. They must not reach it here.
fn forget_zerobrew_settings() {
    for (name, _) in env::vars_os() {
        if name.as_encoded_bytes().starts_with(b"ZEROBREW") {
            // SAFETY: no other thread runs yet.
            unsafe { env::remove_var(name) };
        }
    }
}

/// Runs one command. `false` means that it already said what went wrong.
async fn run(command: Command) -> Result<bool, Error> {
    let root = folder()?;
    let api = match env::var("RUBREW_API_URL") {
        Ok(url) => ApiClient::with_base_url(url)?,
        Err(_) => ApiClient::new(),
    }
    .with_user_agent(USER_AGENT);
    let mut installer = create_installer_with(&root, &root, DOWNLOADS_AT_ONCE, api, USER_AGENT)?;
    match command {
        Command::Install { names } => install(&mut installer, names).await,
        Command::List => list(&installer),
        Command::Upgrade { names } => upgrade(&mut installer, names).await,
        Command::Remove { names } => Ok(remove(&mut installer, names)),
    }
}

/// The folder for everything, made when it is missing.
fn folder() -> Result<PathBuf, Error> {
    let root = env::var_os("RUBREW_ROOT")
        .filter(|root| !root.is_empty())
        .map_or_else(|| PathBuf::from("/opt/rubrew"), PathBuf::from);
    if !root.is_absolute() {
        return Err(Error::ExecutionError {
            message: "RUBREW_ROOT must be a full path, for example /opt/rubrew.".into(),
        });
    }
    match fs::create_dir_all(root.join("db")) {
        Ok(()) => Ok(root),
        Err(e) if needs_sudo(&e) => {
            let quoted = shell_quote(&root);
            Err(Error::ExecutionError {
                message: format!(
                    "RuBrew cannot write in its folder, {}. Run this command, then try again:\n  \
                     sudo mkdir -p {quoted} && sudo chown \"$USER\" {quoted}",
                    root.display()
                ),
            })
        }
        Err(e) => Err(Error::ExecutionError {
            message: format!("RuBrew cannot make its folder, {}: {e}.", root.display()),
        }),
    }
}

fn needs_sudo(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem
    )
}

fn shell_quote(path: &Path) -> String {
    format!("'{}'", path.display().to_string().replace('\'', r"'\''"))
}

async fn install(installer: &mut Installer, names: Vec<String>) -> Result<bool, Error> {
    let mut wanted = Vec::new();
    for name in names {
        let name = installer.package_name(&name).await?;
        match installer.get_installed(&name) {
            Some(keg) if installer.keg_path(&name, &keg.version).exists() => {
                say!("{name} {} is already installed.", keg.version);
            }
            _ => wanted.push(name),
        }
    }
    if wanted.is_empty() {
        return Ok(true);
    }

    let plan = installer.plan(&wanted).await?;
    let planned: Vec<String> = plan.items.iter().map(|i| i.install_name.clone()).collect();
    match installer
        .execute_with_progress(plan, true, Some(progress()))
        .await
    {
        Ok(result) => Ok(report(result)),
        Err(e) => {
            let missing: Vec<String> = planned
                .into_iter()
                .filter(|name| !installer.is_installed(name))
                .collect();
            if missing.is_empty() {
                complain!("RuBrew did not finish: {}", sentence(&e));
            } else {
                complain!(
                    "RuBrew could not install {}: {}",
                    missing.join(", "),
                    sentence(&e)
                );
            }
            Ok(false)
        }
    }
}

fn list(installer: &Installer) -> Result<bool, Error> {
    let kegs = installer.list_installed()?;
    if kegs.is_empty() {
        say!("No packages are installed.");
    }
    for keg in kegs {
        say!("{} {}", keg.name, keg.version);
    }
    Ok(true)
}

async fn upgrade(installer: &mut Installer, names: Vec<String>) -> Result<bool, Error> {
    let all = names.is_empty();
    let names = if all {
        let kegs = installer.list_installed()?;
        kegs.into_iter().map(|keg| keg.name).collect()
    } else {
        names
    };

    let mut ok = true;
    let mut upgraded = false;
    for name in names {
        let new = match installer.is_outdated(&name).await {
            Ok(None) => continue,
            Ok(Some(new)) => new,
            // Homebrew removed it from the list. That must not fail every later upgrade.
            Err(e @ Error::MissingFormula { .. }) if all => {
                complain!("{} RuBrew leaves {name} as it is.", sentence(&e));
                continue;
            }
            Err(e) => {
                complain!("{}", sentence(&e));
                ok = false;
                continue;
            }
        };
        match installer
            .upgrade(&name, false, true, Some(progress()))
            .await
        {
            Ok(result) => {
                upgraded = true;
                say!(
                    "Upgraded {name} from {} to {}.",
                    new.installed_version,
                    new.current_version
                );
                ok &= report(result);
            }
            Err(e) => {
                complain!("RuBrew could not upgrade {name}: {}", sentence(&e));
                ok = false;
            }
        }
    }
    if ok && !upgraded {
        say!("Everything is up to date.");
    }
    Ok(ok)
}

fn remove(installer: &mut Installer, names: Vec<String>) -> bool {
    let mut ok = true;
    for name in names {
        match installer.uninstall(&name) {
            Ok(()) => say!("Removed {name}."),
            Err(e) => {
                complain!("{}", sentence(&e));
                ok = false;
            }
        }
    }
    ok
}

/// Says what the packages want the user to know. `false` when a setup step failed.
fn report(result: zb_io::ExecuteResult) -> bool {
    for caveats in result.caveats {
        say!("\nAbout {}:\n{}", caveats.name, caveats.text);
    }
    for notice in result.notices {
        say!("{}: {}", notice.name, notice.message);
    }
    for failure in &result.post_install_failures {
        complain!("The package is installed, but its setup did not finish: {failure}");
    }
    result.post_install_failures.is_empty()
}

fn progress() -> Arc<ProgressCallback> {
    Arc::new(Box::new(|event| match event {
        InstallProgress::DownloadStarted { name, .. } => say!("Downloading {name}"),
        InstallProgress::InstallCompleted { name } => say!("Installed {name}"),
        _ => {}
    }))
}

fn sentence(error: &Error) -> String {
    match error {
        Error::MissingFormula { name } => {
            format!("There is no package named {name} in Homebrew's list.")
        }
        Error::NotInstalled { name } => format!("{name} is not installed."),
        other => other.to_string(),
    }
}
