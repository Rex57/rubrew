//! The `rubrew` command.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::{env, fs, io};

use clap::{Parser, Subcommand};
use zb_core::Error;
use zb_io::{InstallProgress, Installer, ProgressCallback, create_signed_installer};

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
            complain!("{}", sentence("RuBrew stopped", &e));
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
    let root = match folder() {
        Ok(root) => root,
        Err(problem) => {
            complain!("{problem}");
            return Ok(false);
        }
    };
    let server = env::var("RUBREW_API_URL").ok();
    let mut installer =
        create_signed_installer(&root, &root, DOWNLOADS_AT_ONCE, server, USER_AGENT)?;
    // Before the package list and the plan: the command that has the permit may
    // change what is installed.
    let _permit = match command {
        Command::List => None,
        _ => Some(installer.change_permit(|| {
            complain!(
                "Another RuBrew command is running. RuBrew waits for it. \
                 Press Ctrl-C to stop waiting."
            );
        })?),
    };
    if matches!(command, Command::Install { .. } | Command::Upgrade { .. })
        && !open_package_list(&installer).await
    {
        return Ok(false);
    }
    match command {
        Command::Install { names } => install(&mut installer, names).await,
        Command::List => list(&installer),
        Command::Upgrade { names } => upgrade(&mut installer, names).await,
        Command::Remove { names } => remove(&mut installer, names),
    }
}

/// The folder for everything, made when it is missing.
fn folder() -> Result<PathBuf, String> {
    let root = env::var_os("RUBREW_ROOT")
        .filter(|root| !root.is_empty())
        .map_or_else(|| PathBuf::from("/opt/rubrew"), PathBuf::from);
    if !root.is_absolute() {
        return Err("RUBREW_ROOT must be a full path, for example /opt/rubrew.".into());
    }
    // `db` shows whether RuBrew can write there. With packages on the disk it is
    // the engine that says that it is missing.
    let folder = if root.join("Cellar").exists() {
        root.clone()
    } else {
        root.join("db")
    };
    match fs::create_dir_all(folder) {
        Ok(()) => Ok(root),
        Err(e) if needs_sudo(&e) => {
            let quoted = shell_quote(&root);
            Err(format!(
                "RuBrew cannot write in its folder, {}. Run this command, then try again:\n  \
                 sudo mkdir -p {quoted} && sudo chown \"$USER\" {quoted}",
                root.display()
            ))
        }
        Err(e) => Err(format!(
            "RuBrew cannot make its folder, {}: {e}.",
            root.display()
        )),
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

/// Gets the package list, and says so when it is not the newest one.
async fn open_package_list(installer: &Installer) -> bool {
    match installer.signed_list().await {
        Ok(None) => true,
        Ok(Some(old)) => {
            let from = chrono::DateTime::from_timestamp(old.fetched_at, 0)
                .unwrap_or_default()
                .with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M");
            let problem = match old.reason {
                Error::BadSignature => {
                    "Homebrew's new package list failed the signature check.".to_string()
                }
                other => format!("RuBrew cannot get Homebrew's new package list ({other})."),
            };
            complain!("{problem} RuBrew uses the last good list, from {from}.");
            true
        }
        Err(Error::BadSignature) => {
            complain!(
                "Homebrew's package list failed the signature check, and there is no earlier \
                 good list. RuBrew installed nothing."
            );
            false
        }
        Err(e @ Error::DamagedList) => {
            complain!("{}", sentence("", &e));
            false
        }
        Err(e) => {
            complain!("RuBrew cannot get Homebrew's package list: {e}");
            false
        }
    }
}

/// `homebrew/core/jq` is the same package as `jq`.
fn short_name(name: String) -> String {
    match name.split_at_checked("homebrew/core/".len()) {
        Some((source, name)) if source.eq_ignore_ascii_case("homebrew/core/") => name.into(),
        Some((source, app)) if source.eq_ignore_ascii_case("homebrew/cask/") => {
            format!("cask:{app}")
        }
        _ => name,
    }
}

async fn install(installer: &mut Installer, names: Vec<String>) -> Result<bool, Error> {
    let unfinished = installer.list_unfinished()?;
    let mut wanted = Vec::new();
    for name in names {
        let typed = short_name(name);
        let name = installer.package_name(&typed).await?;
        match installer.get_installed(&name) {
            // An old name can have a note of its own: the install takes it away.
            Some(keg) if installer.has_installed_keg(&name) && !unfinished.contains(&typed) => {
                say!("{name} {} is already installed.", keg.version);
            }
            _ => wanted.push(name),
        }
    }
    if wanted.is_empty() {
        return Ok(true);
    }

    let plan = installer.plan(&wanted).await?;
    let result = installer
        .execute_with_progress(plan, true, Some(progress()))
        .await?;
    Ok(report(installer, result))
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
    let names: Vec<String> = if all {
        let kegs = installer.list_installed()?;
        kegs.into_iter().map(|keg| keg.name).collect()
    } else {
        names
            .into_iter()
            .map(|name| installer.installed_name(&short_name(name)))
            .collect::<Result<_, _>>()?
    };

    let unfinished = installer.list_unfinished()?;
    let mut ok = true;
    let mut all_current = true;
    for name in &names {
        // The part after the loop is about it.
        if !installer.is_installed(name) && unfinished.contains(name) {
            continue;
        }
        let new = match installer.is_outdated(name).await {
            Ok(None) => continue,
            Ok(Some(new)) => new,
            // Homebrew removed it from the list, or it has no build. That must
            // not fail every later upgrade.
            Err(e @ (Error::MissingFormula { .. } | Error::UnsupportedBottle { .. })) if all => {
                complain!("{} RuBrew leaves {name} as it is.", sentence("", &e));
                all_current = false;
                continue;
            }
            Err(e @ Error::DamagedList) => return Err(e),
            Err(e) => {
                let problem = format!("RuBrew could not check {name}");
                complain!("{}", sentence(&problem, &e));
                ok = false;
                continue;
            }
        };
        // Another one when Homebrew gave the package a new name.
        let new_name = installer.package_name(name).await?;
        match installer.upgrade(name, false, true, Some(progress())).await {
            Ok(result) => {
                all_current = false;
                if installer.is_installed(&new_name)
                    && result.failures.iter().all(|f| f.name != new_name)
                {
                    say!(
                        "Upgraded {name} from {} to {}.",
                        new.installed_version,
                        new.current_version
                    );
                }
                ok &= report(installer, result);
            }
            // A package that it needs has no build, or one of them is in a new format.
            Err(e @ (Error::UnsupportedBottle { .. } | Error::UnknownFormat { .. })) if all => {
                complain!("{} RuBrew leaves {name} as it is.", sentence("", &e));
                all_current = false;
            }
            Err(e @ Error::DamagedList) => return Err(e),
            Err(e) => {
                let problem = format!("RuBrew could not upgrade {name}");
                complain!("{}", sentence(&problem, &e));
                ok = false;
            }
        }
    }
    for name in installer.list_unfinished()? {
        if all || names.contains(&name) {
            complain!(
                "{name} is not complete: a change to it stopped half-way. To finish it, run: \
                 rubrew install {name}. To remove it, run: rubrew remove {name}."
            );
            ok = false;
        }
    }
    if ok && all_current {
        say!("Everything is up to date.");
    }
    Ok(ok)
}

fn remove(installer: &mut Installer, names: Vec<String>) -> Result<bool, Error> {
    let mut ok = true;
    for name in names {
        let name = installer.installed_name(&short_name(name))?;
        match installer.uninstall(&name) {
            Ok(()) => say!("Removed {name}."),
            Err(e) => {
                let problem = format!("RuBrew could not remove {name}");
                complain!("{}", sentence(&problem, &e));
                ok = false;
            }
        }
    }
    Ok(ok)
}

/// Says what the packages want the user to know, and what went wrong with each
/// one. `false` when something did.
fn report(installer: &Installer, result: zb_io::ExecuteResult) -> bool {
    for caveats in result.caveats {
        say!("\nAbout {}:\n{}", caveats.name, caveats.text);
    }
    for notice in result.notices {
        say!("{}: {}", notice.name, notice.message);
    }
    for failure in &result.post_install_failures {
        complain!("The package is installed, but its setup did not finish: {failure}");
    }
    for zb_io::PlanFailure { name, error } in &result.failures {
        // With a record, it is there, but not all of its links are.
        let problem = if installer.is_installed(name) {
            format!("RuBrew did not finish {name}")
        } else {
            format!("RuBrew could not install {name}")
        };
        complain!("{}", sentence(&problem, error));
    }
    if !result.left_out.is_empty() {
        let names = result.left_out.join(", ");
        complain!("RuBrew also did not install {names}.");
    }
    result.failures.is_empty() && result.post_install_failures.is_empty()
}

fn progress() -> Arc<ProgressCallback> {
    Arc::new(Box::new(|event| match event {
        InstallProgress::DownloadStarted { name, .. } => say!("Downloading {name}"),
        InstallProgress::InstallCompleted { name } => say!("Installed {name}"),
        _ => {}
    }))
}

/// An error for the user: a sentence of its own when there is one, else
/// `problem` with the details from the engine.
fn sentence(problem: &str, error: &Error) -> String {
    match error {
        Error::MissingFormula { name } => {
            format!("There is no package named {name} in Homebrew's list.")
        }
        Error::NotInstalled { name } => format!("{name} is not installed."),
        Error::UnsupportedTap { name } => format!(
            "RuBrew cannot install {name}: it comes from a third-party source. \
             This version installs only Homebrew's own packages."
        ),
        Error::UnsupportedCask { name } => {
            format!("RuBrew cannot install {name}: this version installs no Mac apps.")
        }
        Error::UnsupportedBottle { name } => {
            format!("RuBrew has no ready-made build of {name} for this computer.")
        }
        Error::UnknownFormat { name } => format!(
            "RuBrew cannot install {name}: it has a package format that this version does not know."
        ),
        Error::DamagedList => "RuBrew's copy of the package list was damaged. RuBrew removed \
                               it. Run the command again."
            .into(),
        Error::LostDatabase { packages, cellar } => format!(
            "RuBrew stopped: its package database is missing or damaged. It changed nothing \
             and deleted nothing.\nPackages on the disk: {packages}, in {}",
            cellar.display()
        ),
        Error::DamagedDatabase { path } => format!(
            "RuBrew stopped: its package database is damaged, and no packages are on the disk. \
             Delete it and run the command again: {}",
            path.display()
        ),
        Error::ReadOnlyDatabase { path } => format!(
            "RuBrew cannot write its package database: {}. Check who owns the folder.",
            path.display()
        ),
        other => format!("{problem}: {other}"),
    }
}
