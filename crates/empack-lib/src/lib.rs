//! # Embed Empack
//!
//! Resolve Minecraft pack dependencies, prepare distributions, and manage installed
//! releases from a host application. Use the packaged `empack` executable when you
//! only need to make or install a pack.
//!
//! ## Choose an entry point
//!
//! - [`engine`] owns typed requests, preparation, approval, execution, and recovery.
//!   Use it for an integration with its own interface and explicit host services.
//! - [`application`] translates the existing CLI and configuration into engine work.
//!   Use it to host that command interface rather than implement another parser.
//! - The separate `empack-core` crate supplies pure values and planners without
//!   filesystem, network, process, or runtime services.
//!
//! Preparation does not grant approval. Inspect the prepared action and use the
//! engine's supported authorization and execution path. Retain partial results and
//! recovery obligations; a returned error does not establish that no files changed.
//!
//! ## Run the existing command adapter
//!
//! This example loads the process's CLI arguments and configuration and executes
//! the selected command. The host supplies a Tokio runtime and owns logging,
//! signal handling, and process exit. An application with its own interface should
//! start with [`engine`], not synthesize command-line strings.
//!
//! ```no_run
//! use empack_lib::application::{CliConfig, execute_command};
//!
//! #[tokio::main]
//! async fn main() -> empack_lib::Result<()> {
//!     execute_command(CliConfig::load()?).await
//! }
//! ```
//!
//! The adapter creates a command session. Hosts with an existing session use
//! [`application::commands::execute_invocation`] to retain its services and cancellation.
//!
//! ## Find lower-level services
//!
//! [`primitives`] defines shared values and errors; [`networking`] provides HTTP
//! acquisition; [`display`], [`terminal`], and [`logger`] present results and
//! progress. [`platform`] inspects host resources. Their contracts remain separate
//! from authority to modify a project or run a game. Fixture support is exposed
//! only when the caller explicitly enables the `test-utils` feature.

pub mod application;
pub mod display;
pub mod engine;
pub mod logger;
pub mod networking;
pub mod platform;
pub mod primitives;
pub mod terminal;

#[cfg(any(test, feature = "test-utils"))]
pub mod testing;

pub use application::{AppConfig, Cli, CliLoad, Commands, EmpackExitCode, execute_command};
pub use logger::Logger;
pub use platform::SystemResources;
pub use primitives::{
    ConfigError, LogFormat, LogLevel, LogOutput, LoggerError, TerminalCapsDetectIntent,
    TerminalColorCaps,
};
pub use terminal::TerminalCapabilities;

pub type Result<T> = anyhow::Result<T>;

#[cfg(test)]
pub(crate) mod test_support {
    use std::{
        collections::BTreeMap,
        convert::Infallible,
        ffi::OsString,
        fs,
        path::{Path, PathBuf},
        sync::OnceLock,
    };

    /// Byte-only view of a trusted test tree; a missing root produces an empty map.
    /// Directories and attributes need separate assertions. This grants no native authority.
    pub(crate) fn file_bytes(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
        fn visit(root: &Path, dir: &Path, files: &mut BTreeMap<PathBuf, Vec<u8>>) {
            for entry in fs::read_dir(dir).unwrap() {
                let entry = entry.unwrap();
                let kind = entry.file_type().unwrap();
                if kind.is_dir() {
                    visit(root, &entry.path(), files);
                } else {
                    // Windows byte-range locks can block reads of empty coordination files.
                    // Keep their paths and empty contents without reading a locked byte.
                    let bytes = if kind.is_file() && entry.metadata().unwrap().len() == 0 {
                        Vec::new()
                    } else {
                        fs::read(entry.path()).unwrap()
                    };
                    files.insert(
                        entry.path().strip_prefix(root).unwrap().to_path_buf(),
                        bytes,
                    );
                }
            }
        }
        let mut files = BTreeMap::new();
        if root.exists() {
            visit(root, root, &mut files);
        }
        files
    }

    const CLI_ENV_VARS: [&str; 18] = [
        "EMPACK_WORKDIR",
        "EMPACK_CPU_JOBS",
        "EMPACK_NET_TIMEOUT",
        "EMPACK_KEY_CURSEFORGE",
        "EMPACK_LOG_LEVEL",
        "EMPACK_LOG_FORMAT",
        "EMPACK_LOG_OUTPUT",
        "EMPACK_COLOR",
        "EMPACK_YES",
        "EMPACK_DRY_RUN",
        "EMPACK_MODLOADER",
        "EMPACK_MC_VERSION",
        "EMPACK_AUTHOR",
        "EMPACK_NAME",
        "EMPACK_LOADER_VERSION",
        "EMPACK_PACK_VERSION",
        "EMPACK_DATAPACK_FOLDER",
        "EMPACK_GAME_VERSIONS",
    ];

    pub struct CliEnvGuard {
        saved: [(&'static str, Option<OsString>); CLI_ENV_VARS.len()],
    }

    pub type EnvLockGuard<'a> = tokio::sync::MutexGuard<'a, ()>;

    pub struct EnvLock {
        inner: tokio::sync::Mutex<()>,
    }

    impl EnvLock {
        pub async fn lock_async(&'static self) -> EnvLockGuard<'static> {
            self.inner.lock().await
        }
        pub fn lock(&'static self) -> Result<EnvLockGuard<'static>, Infallible> {
            Ok(self.inner.blocking_lock())
        }
    }

    pub fn env_lock() -> &'static EnvLock {
        static LOCK: OnceLock<EnvLock> = OnceLock::new();
        LOCK.get_or_init(|| EnvLock {
            inner: tokio::sync::Mutex::new(()),
        })
    }

    pub fn isolate_cli_env() -> CliEnvGuard {
        let saved = CLI_ENV_VARS.map(|key| (key, std::env::var_os(key)));
        unsafe {
            for key in CLI_ENV_VARS {
                std::env::remove_var(key);
            }
        }
        CliEnvGuard { saved }
    }

    impl Drop for CliEnvGuard {
        fn drop(&mut self) {
            unsafe {
                for (key, value) in &self.saved {
                    match value {
                        Some(value) => std::env::set_var(key, value),
                        None => std::env::remove_var(key),
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use application::CliConfig;

    #[tokio::test]
    async fn live_uninitialized_build_errors_classify_as_usage() {
        let temp_dir = tempfile::TempDir::new().expect("temp dir");
        let error = execute_command(CliConfig {
            app_config: AppConfig {
                workdir: Some(temp_dir.path().to_path_buf()),
                state_dir: Some(temp_dir.path().join("state")),
                cache_dir: Some(temp_dir.path().join("cache")),
                ..AppConfig::default()
            },
            command: Some(Commands::Build(application::BuildArgs {
                targets: vec!["modrinth".to_string()],
                ..Default::default()
            })),
        })
        .await
        .expect_err("uninitialized build should fail");

        assert_eq!(
            application::classify_error(&error),
            EmpackExitCode::Usage,
            "error chain: {}",
            error
                .chain()
                .map(|cause| cause.to_string())
                .collect::<Vec<_>>()
                .join(" | ")
        );
    }
}
