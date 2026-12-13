use crate::primitives::ConfigError;
use clap::{Args, Parser, Subcommand};
use std::{ffi::OsString, path::PathBuf};

use super::config::AppConfig;

mod help;

/// Provider version stability policy, independent of a published pack channel.
#[derive(Debug, Clone, Copy, Default, clap::ValueEnum)]
pub enum CliReleasePolicy {
    /// Newest compatible stable or beta release; exclude alpha
    #[default]
    StableAndBeta,
    /// Provider-classified stable releases only
    StableOnly,
    /// Legacy preference: stable first, with beta or alpha as fallback
    PreferStable,
    /// Stable, beta, and alpha with equal preference
    Any,
}
impl From<CliReleasePolicy> for crate::engine::providers::ReleasePolicy {
    fn from(value: CliReleasePolicy) -> Self {
        match value {
            CliReleasePolicy::StableAndBeta => Self::StableAndBeta,
            CliReleasePolicy::StableOnly => Self::StableOnly,
            CliReleasePolicy::PreferStable => Self::PreferStable,
            CliReleasePolicy::Any => Self::Any,
        }
    }
}

/// Propose runtime changes without editing the live author documents first.
#[derive(Debug, Clone, Args)]
pub struct MigrationArgs {
    /// Requested Minecraft version
    #[arg(long)]
    pub minecraft: String,
    /// Requested loader family
    #[arg(long, value_parser = ["vanilla", "fabric", "quilt", "forge", "neoforge"])]
    pub loader: String,
    /// Exact loader version; otherwise retain a valid version or resolve a compatible one
    #[arg(long)]
    pub loader_version: Option<String>,
    /// Preferred Java major for the resulting runtime; otherwise preserve the author's choice.
    #[arg(long, value_parser = clap::value_parser!(u16).range(8..))]
    pub java: Option<u16>,
    /// Explicit alternative Minecraft versions accepted for provider compatibility
    #[arg(long = "accept-version")]
    pub acceptable_versions: Vec<String>,
    /// Replace a provider root: KEY=modrinth:PROJECT_ID or KEY=curseforge:PROJECT_ID
    #[arg(long = "replace", value_name = "KEY=PROVIDER:ID")]
    pub replacements: Vec<String>,
    /// Print a structured native preview (requires --dry-run)
    // The application checks the effective mode. A Clap presence dependency
    // incorrectly rejects global --dry-run supplied before this subcommand.
    #[arg(long)]
    pub json: bool,
    /// Acquire referenced content; missing files can be resumed through pending
    #[arg(long)]
    pub materialize: bool,
    /// Stability preference for newly selected provider versions
    #[arg(long, value_enum)]
    pub release_policy: Option<CliReleasePolicy>,
}

/// Explicit source decisions for adopting previously untracked installed content.
#[derive(Debug, Clone, Args, Default)]
pub struct AdoptionSourceArgs {
    /// Provider for a project selector or supplied-file identification
    #[arg(long, requires = "from", conflicts_with = "dependencies")]
    pub platform: Option<SearchPlatform>,
    /// Kind of the selected installed content
    #[arg(long = "type", requires = "from", conflicts_with = "dependencies")]
    pub project_type: Option<CliProjectType>,
    /// Exact Modrinth selection; adoption never requests latest
    #[arg(long, requires = "from", conflicts_with_all = ["dependencies", "file_id"])]
    pub version_id: Option<String>,
    /// Exact CurseForge selection; adoption never requests latest
    #[arg(long, requires = "from", conflicts_with_all = ["dependencies", "version_id"])]
    pub file_id: Option<String>,
    /// Explicit provider file roles, placements and environment requirements
    #[arg(long, requires = "from", conflicts_with = "dependencies")]
    pub file_plan: Option<PathBuf>,
}

/// empack CLI - Minecraft modpack management
#[derive(Debug, Clone, Parser, Default)]
#[command(name = "empack")]
#[command(about = "Create, export, and update Minecraft modpacks")]
#[command(after_help = "Start a pack: empack init my-pack
Export for a launcher: empack --workdir my-pack build modrinth

Use --workdir to select a project or installation.
update previews mod changes; instance update previews pack updates.
Add --apply to apply them. Neither updates the empack executable.
Use --dry-run to preview other changes, or <command> --help for options.")]
#[command(version)]
#[command(propagate_version = true)]
pub struct Cli {
    /// Internal bootstrap interoperability probe; does not load a project or execute work.
    #[arg(long, hide = true, exclusive = true)]
    pub bootstrap_protocol: bool,

    /// Global configuration options
    #[command(flatten)]
    pub config: AppConfig,

    /// empack commands
    #[command(subcommand)]
    pub command: Option<Commands>,
}

/// Configuration loaded from CLI
pub struct CliConfig {
    pub app_config: AppConfig,
    pub command: Option<Commands>,
}

pub enum CliLoad {
    Ready(Box<CliConfig>),
    Display(String),
}

impl CliConfig {
    /// Load configuration from command line arguments
    pub fn load() -> Result<Self, ConfigError> {
        let dotenv = super::loader::load_dotenv_files();
        let cli = match Cli::try_parse() {
            Ok(cli) => cli,
            Err(error) if error.kind() == clap::error::ErrorKind::DisplayHelp => {
                print!(
                    "{}",
                    crate::terminal::display_text(&help::group_root_commands(&error.to_string()))
                );
                std::process::exit(0);
            }
            Err(error) => error.exit(),
        };
        dotenv?;
        Ok(Self {
            app_config: cli.config,
            command: cli.command,
        })
    }

    /// Load CLI configuration for process entrypoints without letting clap exit
    /// the process directly.
    pub fn load_for_process() -> Result<CliLoad, ConfigError> {
        let args: Vec<_> = std::env::args_os().collect();
        Self::load_process_arguments(args)
    }

    /// Load admitted process arguments, retaining display-before-dotenv behavior.
    pub fn load_process_arguments(args: Vec<OsString>) -> Result<CliLoad, ConfigError> {
        if let Ok(display @ CliLoad::Display(_)) = Self::load_for_process_from(&args) {
            return Ok(display);
        }
        super::loader::load_dotenv_files()?;
        Self::load_for_process_from(args)
    }

    /// Load explicit command line arguments for process entrypoints.
    pub fn load_for_process_from<I, T>(args: I) -> Result<CliLoad, ConfigError>
    where
        I: IntoIterator<Item = T>,
        T: Into<OsString> + Clone,
    {
        let args: Vec<OsString> = args.into_iter().map(Into::into).collect();
        // Interoperability is an executable property, independent of user
        // configuration. In particular, clap's exclusive flag also conflicts
        // with configuration supplied through environment variables.
        if args.len() == 2 && args[1] == "--bootstrap-protocol" {
            return Ok(CliLoad::Display("empack-bootstrap/1\n".into()));
        }
        match Cli::try_parse_from(args) {
            Ok(cli) if cli.bootstrap_protocol => {
                if cli.command.is_some() {
                    return Err(ConfigError::ParseError {
                        value: "command line".into(),
                        reason: "--bootstrap-protocol cannot be combined with a command".into(),
                    });
                }
                Ok(CliLoad::Display("empack-bootstrap/1\n".into()))
            }
            Ok(cli) => Ok(CliLoad::Ready(Box::new(Self {
                app_config: cli.config,
                command: cli.command,
            }))),
            Err(error) => match error.kind() {
                clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion => {
                    // Clap's plain display removes ANSI styling, but inherited
                    // values can still contain active directional controls.
                    Ok(CliLoad::Display(
                        crate::terminal::display_text(&help::group_root_commands(
                            &error.to_string(),
                        ))
                        .into_owned(),
                    ))
                }
                _ => Err(ConfigError::ParseError {
                    value: "command line".to_string(),
                    reason: help::group_root_commands(&error.to_string()),
                }),
            },
        }
    }

    /// Load configuration from explicit command line arguments.
    pub fn load_from<I, T>(args: I) -> Result<Self, ConfigError>
    where
        I: IntoIterator<Item = T>,
        T: Into<OsString> + Clone,
    {
        let cli = Cli::try_parse_from(args).map_err(|e| ConfigError::ParseError {
            value: "command line".to_string(),
            reason: help::group_root_commands(&e.to_string()),
        })?;
        Ok(Self {
            app_config: cli.config,
            command: cli.command,
        })
    }
}

/// Select and preview dependency updates; application is explicit.
#[derive(Args, Debug, Default, Clone)]
pub struct UpdateArgs {
    /// Existing dependency keys; select these or --all
    #[arg(
        value_name = "DEPENDENCY",
        required_unless_present = "all",
        conflicts_with = "all"
    )]
    pub dependencies: Vec<String>,
    /// Attempt updates for every explicit dependency; retain unrelated locked libraries
    #[arg(long)]
    pub all: bool,
    /// Apply the reviewed update; without this flag only prepare a preview
    #[arg(long)]
    pub apply: bool,
    /// Print the prepared proposal as JSON; application is a separate invocation
    #[arg(long, conflicts_with_all = ["apply", "details"])]
    pub json: bool,
    /// Include catalog observations and exact version information
    #[arg(skip)]
    pub details: bool,
    /// Include routine same-version held entries, also when details are shown
    #[arg(long)]
    pub held: bool,
    /// Hide progress on stderr
    #[arg(long)]
    pub quiet: bool,
    /// Deliberately change selected provider pins: KEY=VERSION_ID
    #[arg(long = "pin", value_name = "KEY=ID")]
    pub pins: Vec<String>,
    /// Choose observed versions interactively and preview explicit pin changes
    #[arg(long, conflicts_with_all = ["all", "pins", "json"])]
    pub select: bool,
    /// Version preference; exact author pins remain exact
    #[arg(long, value_enum)]
    pub release_policy: Option<CliReleasePolicy>,
    /// Apply validated independent groups and report any blocked groups
    #[arg(long)]
    pub continue_independent: bool,
}

/// Arguments for the `init` subcommand.
#[derive(Args, Debug, Default, Clone)]
pub struct InitArgs {
    /// Target directory for the modpack project
    #[arg(help = "Directory for the modpack project (created if needed)")]
    pub dir: Option<String>,

    /// Force overwrite existing files
    #[arg(
        short,
        long,
        help = "Replace existing managed project content after preparation succeeds"
    )]
    pub force: bool,

    /// Mod loader (neoforge, fabric, forge, quilt, none)
    #[arg(
        long,
        short = 'm',
        env = "EMPACK_MODLOADER",
        help = "Mod loader to use (none for vanilla; skips interactive prompt)"
    )]
    pub modloader: Option<String>,

    /// Minecraft version
    #[arg(
        long,
        env = "EMPACK_MC_VERSION",
        help = "Minecraft version (skips interactive prompt)"
    )]
    pub mc_version: Option<String>,

    /// Preferred recipient Java major; defaults to the selected runtime's recommendation.
    #[arg(long, value_parser = clap::value_parser!(u16).range(8..), help = "Java major for this pack, such as 21 (default: newest supported major)")]
    pub java: Option<u16>,

    /// Author name
    #[arg(
        long,
        short = 'A',
        env = "EMPACK_AUTHOR",
        help = "Author name (skips interactive prompt)"
    )]
    pub author: Option<String>,

    /// Modpack display name
    #[arg(
        long,
        short = 'n',
        env = "EMPACK_NAME",
        help = "Modpack display name (default: directory basename)"
    )]
    pub pack_name: Option<String>,

    /// Loader version (e.g., "0.15.0" for Fabric, "21.1.172" for NeoForge)
    #[arg(
        long,
        env = "EMPACK_LOADER_VERSION",
        help = "Loader version (skips interactive prompt)"
    )]
    pub loader_version: Option<String>,

    /// Pack version string (e.g., "1.0.0")
    #[arg(
        long,
        env = "EMPACK_PACK_VERSION",
        help = "Pack version (skips interactive prompt)"
    )]
    pub pack_version: Option<String>,

    /// Folder for datapacks relative to pack root
    #[arg(long, env = "EMPACK_DATAPACK_FOLDER")]
    pub datapack_folder: Option<String>,

    /// Parent folder for interpreted world directories, relative to the pack root
    #[arg(long, env = "EMPACK_WORLD_FOLDER")]
    pub world_folder: Option<String>,

    /// Additional accepted MC versions (comma-separated)
    #[arg(long, env = "EMPACK_GAME_VERSIONS", value_delimiter = ',')]
    pub game_versions: Option<Vec<String>>,

    /// Import modpack from a source (file path or URL)
    #[arg(long = "from", value_name = "SOURCE")]
    pub from_source: Option<String>,

    /// Default for optional imported files; participation remains optional.
    #[arg(long, requires = "from_source", value_name = "BOOL")]
    pub import_optional_default: Option<bool>,

    /// Explicitly exclude archive members outside recognized content namespaces.
    #[arg(long, requires = "from_source")]
    pub exclude_auxiliary: bool,

    /// Retain imported downloads as local files instead of durable URL references.
    #[arg(long, requires = "from_source")]
    pub import_local_files: bool,

    /// Associate a selected file with one exact imported download obligation.
    #[arg(
        long = "import-file",
        requires = "from_source",
        value_name = "SELECTOR=PATH"
    )]
    pub import_files: Vec<String>,
}

/// Arguments for the `build` subcommand.
#[derive(Args, Debug, Clone, Default)]
#[command(after_help = "Consumers:
  modrinth    Modrinth archive with exact references and overrides
  curseforge  CurseForge client ZIP with exact references and overrides
  prism       Launcher instance using the selected delivery profile
  server      Prepared server runtime using the selected delivery profile
  empack      Exact native release and immutable assets

Without selectors, use build.default from empack.yml.
A consumer selects its unique configured profile; use --ad-hoc for a new recipe.
New projects and ad-hoc Prism/server recipes default to reference delivery.
Use --profile NAME when multiple profiles have the same consumer.
Use --explain (and optionally --json) to inspect the exact configuration without building.
Use --delivery references for a Prism/server snapshot installed by empack.
Prism/server reference exports and native empack exports need
pack.id and runtime.java settings.
Bundled content does not include client game binaries or imply offline launch.
Update authority is independent of dependency delivery; snapshots are the default.
All requested outputs are verified before combined publication.

Examples:
  empack build --dry-run modrinth prism
  empack build prism server --delivery references
  empack pending list")]
pub struct BuildArgs {
    /// Select complete authored profiles; repeat to build several together
    #[arg(long = "profile", value_name = "NAME", conflicts_with_all = ["targets", "ad_hoc"])]
    pub profiles: Vec<String>,

    /// Create consumer recipes from built-in defaults instead of configured profiles
    #[arg(long, requires = "targets")]
    pub ad_hoc: bool,

    /// Show effective profiles, overrides and recipient requirements without building
    #[arg(long, conflicts_with_all = ["open_downloads", "wait_downloads"])]
    pub explain: bool,

    /// Emit the effective build explanation as versioned JSON
    #[arg(long, requires = "explain")]
    pub json: bool,

    /// Consumers to build with explicit policy overrides
    #[arg(
        help = "Consumers with a unique configured profile (or use --ad-hoc)",
        value_name = "CONSUMERS",
        value_parser = ["modrinth", "curseforge", "prism", "server", "empack"]
    )]
    pub targets: Vec<String>,

    /// How dependency bytes reach the consumer; independent of update authority
    #[arg(long, value_parser = ["references", "bundled"])]
    pub delivery: Option<String>,

    /// Environment to project; each consumer validates the selected side
    #[arg(long, value_parser = ["client", "server", "both"])]
    pub environment: Option<String>,

    /// Who may select future releases; requires a bound platform or publisher association
    #[arg(long, value_parser = ["snapshot", "platform", "empack"])]
    pub updates: Option<String>,

    /// Remove obsolete artifacts when the verified build is published
    #[arg(
        short,
        long,
        help = "Remove obsolete artifacts when the verified build is published"
    )]
    pub clean: bool,

    /// Archive format override for distributions; mrpack and curseforge always use ZIP
    #[arg(long, value_enum)]
    pub format: Option<CliArchiveFormat>,

    /// Directory to scan for manually downloaded restricted mods
    #[arg(long, env = "EMPACK_DOWNLOADS_DIR")]
    pub downloads_dir: Option<String>,

    /// Open verified provider pages for missing files after saving continuation
    #[arg(long)]
    pub open_downloads: bool,

    /// Wait for verified downloads, then present a fresh build plan
    #[arg(long, value_name = "SECONDS", requires = "downloads_dir", value_parser = clap::value_parser!(u64).range(1..=3600))]
    pub wait_downloads: Option<u64>,

    /// Use authored defaults for optional files in materialized distributions.
    #[arg(long)]
    pub optional_defaults: bool,

    /// Decide one optional choice explicitly.
    #[arg(long = "optional", value_name = "CHOICE=true|false")]
    pub optional_choices: Vec<String>,

    /// Allow reference archives to omit optional choice keys, defaults and descriptions.
    #[arg(long)]
    pub allow_optional_metadata_loss: bool,
}

/// An explicit user choice is needed before the command can execute.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct CommandInputRequired(pub &'static str);

/// Native instance commands are separate from author dependency updates.
#[derive(Debug, Clone, Default, clap::Args)]
pub struct InstanceConflictArgs {
    /// Keep your file as a local override; use the path shown in the conflict options
    #[arg(long = "preserve", value_name = "PATH")]
    pub preserve: Vec<String>,
    /// Use the release version of a conflicting file, or remove it if no longer included
    #[arg(long = "replace", value_name = "PATH")]
    pub replace: Vec<String>,
    /// Use your prepared merged file as a local override
    #[arg(long = "merge", value_name = "PATH=FILE")]
    pub merge: Vec<String>,
}

#[derive(Debug, Clone, Subcommand)]
pub enum ReleaseCommand {
    /// Initialize signing for the selected existing publisher workspace
    Init {
        /// New seed file outside project/export roots, in an existing private directory
        #[arg(long)]
        key_file: PathBuf,
    },
    /// Create signed channel files for staged releases
    Channel {
        #[command(subcommand)]
        command: ReleaseChannelCommand,
    },
    /// Stage signed immutable release files under `dist/releases/<release-id>/`
    Stage {
        /// Extracted native export containing release.json and its selected assets
        source: PathBuf,
        /// External file containing a 32-byte Ed25519 seed as 64 hexadecimal characters
        #[arg(long = "key-file", required = true)]
        keys: Vec<PathBuf>,
    },
}

#[derive(Debug, Clone, Subcommand)]
pub enum ReleaseChannelCommand {
    /// Verify hosted immutable content, then create a local signed channel file
    Create {
        /// Exact release ID printed by release stage
        release: String,
        /// Channel name used by subscribers
        #[arg(long)]
        channel: String,
        /// HTTPS directory serving the publisher's dist/ output
        #[arg(long)]
        base_url: String,
        /// Increasing sequence number; changing metadata requires a higher value
        #[arg(long)]
        sequence: u64,
        /// External Ed25519 seed file, encoded as 64 lowercase hexadecimal characters
        #[arg(long = "key-file", required = true)]
        keys: Vec<PathBuf>,
        /// Previously enrolled public key, used only to authenticate the old pointer
        #[arg(long = "previous-key")]
        previous_keys: Vec<String>,
    },
}

#[derive(Debug, Clone, Subcommand)]
pub enum InstanceCommand {
    /// Verify installed managed content and saved ownership without repairing files
    Check(InstanceCheckArgs),
    /// Clear interrupted runtime evidence only after all remaining processes have stopped
    RecoverRuntime {
        #[arg(long, required = true)]
        acknowledge_stopped: bool,
    },
    /// Run a locally selected runtime while preventing concurrent managed updates
    Launch {
        /// Use the completed release's server entry point; PROGRAM is locally selected Java
        #[arg(long)]
        server: bool,
        /// PROGRAM is Java; validate its major without adding a server entry point
        #[arg(long)]
        java_runtime: bool,
        /// Check the explicitly enrolled channel and apply a verified update before launch
        #[arg(long)]
        check_updates: bool,
        /// On channel connection failure only, use the verified completed installation
        #[arg(long, requires = "check_updates")]
        allow_offline: bool,
        /// Runtime program and arguments after --; no shell expansion or remote commands
        #[arg(last = true, required = true, num_args = 1..)]
        command: Vec<std::ffi::OsString>,
    },
    /// Check publisher updates; use --apply to accept and install the selected release
    Update {
        /// Accept the verified offer and apply the prepared installation after approval
        #[arg(long)]
        apply: bool,
        /// Read a signed channel offer from this file instead of fetching the enrolled URL
        #[arg(long, value_name = "FILE", conflicts_with = "release")]
        channel_file: Option<PathBuf>,
        #[command(flatten)]
        conflicts: InstanceConflictArgs,
        /// Local signed release envelope using the saved offer; omit to check the current channel
        release: Option<std::path::PathBuf>,
        /// Infer the installed environment; first installation defaults to client
        #[arg(long, value_parser = ["client", "server"])]
        side: Option<String>,
        /// Retain the installed layout; new instances default to game
        #[arg(long, value_parser = ["game", "prism"])]
        layout: Option<String>,
        /// Select a named alternative; omitted choices retain their saved values
        #[arg(long = "choice", value_name = "KEY=VALUE")]
        choices: Vec<String>,
        /// Associate exact missing content with its release file key
        #[arg(long = "file", value_name = "KEY=PATH")]
        files: Vec<String>,
    },

    /// Enroll an explicit publisher and HTTPS channel; does not install or update content
    Subscribe {
        /// Stable pack ID from the native release, not its display name
        #[arg(long)]
        pack: String,
        /// Channel name signed by the publisher
        #[arg(long)]
        channel: String,
        /// HTTPS URL of the signed channel document
        url: String,
        /// Trusted Ed25519 public key as 64 lowercase hexadecimal characters
        #[arg(long = "key", required = true)]
        keys: Vec<String>,
    },
    /// Replace enrolled publisher keys locally, preserving the saved anti-replay floor
    Trust {
        /// Trusted Ed25519 public key as 64 lowercase hexadecimal characters
        #[arg(
            long = "key",
            required_unless_present = "revoke_all",
            conflicts_with = "revoke_all"
        )]
        keys: Vec<String>,
        /// Disable updates without discarding the subscription or sequence floor
        #[arg(long)]
        revoke_all: bool,
    },
    /// Verify a signed channel envelope and save its anti-replay floor without installing content
    CheckUpdates {
        /// Local signed envelope; omit to fetch the enrolled HTTPS channel
        envelope: Option<std::path::PathBuf>,
    },

    /// Inspect choices, or apply explicit alternatives within the installed release
    Options {
        #[command(flatten)]
        conflicts: InstanceConflictArgs,
        /// Select a named alternative; omitted choices retain their saved values
        #[arg(long = "choice", value_name = "KEY=VALUE")]
        choices: Vec<String>,
        /// Directory containing the selected release's immutable asset paths
        #[arg(long)]
        assets: Option<std::path::PathBuf>,
        /// Associate exact missing content with its release file key
        #[arg(long = "file", value_name = "KEY=PATH")]
        files: Vec<String>,
    },
    /// Show the completed release, saved choices and retained rollback releases
    Inspect,
    /// Restore the installed release without changing its choices or selecting newer content
    Repair {
        #[command(flatten)]
        conflicts: InstanceConflictArgs,
        /// Directory containing the retained release's immutable asset paths
        #[arg(long)]
        assets: Option<std::path::PathBuf>,
        /// Associate exact missing content with its release file key
        #[arg(long = "file", value_name = "KEY=PATH")]
        files: Vec<String>,
    },
    /// Restore a retained release's managed content while preserving edited user files
    Rollback {
        #[command(flatten)]
        conflicts: InstanceConflictArgs,
        /// Exact SHA-256 of a retained completed release payload
        release: String,
        /// Directory containing the selected release's immutable asset paths
        #[arg(long)]
        assets: Option<std::path::PathBuf>,
        /// Associate exact missing content with its release file key
        #[arg(long = "file", value_name = "KEY=PATH")]
        files: Vec<String>,
        /// Resolve alternatives no longer present in the current saved choices
        #[arg(long = "choice", value_name = "KEY=VALUE")]
        choices: Vec<String>,
    },

    /// Install the initial release or repair the active release without reverting updates
    Ensure {
        /// Require an explicitly enrolled, non-revoked publisher for this pack
        #[arg(long)]
        require_subscription: bool,
        #[command(flatten)]
        conflicts: InstanceConflictArgs,
        /// Immutable JSON release payload, not an author manifest
        release: std::path::PathBuf,
        /// Expected SHA-256 of the exact release payload bytes
        #[arg(long)]
        sha256: String,
        /// Infer the installed environment; first installation defaults to client
        #[arg(long, value_parser = ["client", "server"])]
        side: Option<String>,
        /// Fixed content directory; retained on updates (new instances default to game)
        #[arg(long, value_parser = ["game", "prism"])]
        layout: Option<String>,
        /// Stable release choice and selected alternative
        #[arg(long = "choice", value_name = "KEY=VALUE")]
        choices: Vec<String>,
        /// Associate exact content with a release file key, including manual downloads
        #[arg(long = "file", value_name = "KEY=PATH")]
        files: Vec<String>,
    },

    /// Install an exact local release, preserving seeds and rejecting edited managed files
    Install {
        #[command(flatten)]
        conflicts: InstanceConflictArgs,
        /// Immutable JSON release payload, not an author manifest
        release: std::path::PathBuf,
        /// Expected SHA-256 of the exact release payload bytes
        #[arg(long)]
        sha256: String,
        /// Infer the installed environment; first installation defaults to client
        #[arg(long, value_parser = ["client", "server"])]
        side: Option<String>,
        /// Fixed content directory; retained on updates (new instances default to game)
        #[arg(long, value_parser = ["game", "prism"])]
        layout: Option<String>,
        /// Stable release choice and selected alternative
        #[arg(long = "choice", value_name = "KEY=VALUE")]
        choices: Vec<String>,
        /// Associate exact content with a release file key, including manual downloads
        #[arg(long = "file", value_name = "KEY=PATH")]
        files: Vec<String>,
    },
}

/// Explicit choices for interpreting a retained import. Initialization environment
/// defaults do not become arguments to unrelated pending build/sync/instance work.
#[derive(Debug, Clone, Args, Default, PartialEq, Eq)]
pub struct PendingImportOptions {
    /// Import only: choose defaults without making optional files mandatory
    #[arg(long, value_name = "BOOL")]
    pub import_optional_default: Option<bool>,
    /// Import only: retain downloaded bytes locally instead of persisting their source URL
    #[arg(long)]
    pub import_local_files: bool,
    /// Import only: exclude archive members outside recognized content folders
    #[arg(long)]
    pub exclude_auxiliary: bool,
    /// Import only: replace managed project content after preparing and approving the import
    #[arg(long)]
    pub replace_project: bool,
    /// Import only: choose a loader declared by the archive
    #[arg(long)]
    pub modloader: Option<String>,
    /// Import only: select one of the archive's declared loader versions
    #[arg(long)]
    pub loader_version: Option<String>,
    /// Import only: confirm the archive's Minecraft version; cannot change it
    #[arg(long)]
    pub mc_version: Option<String>,
    /// Import only: preferred Java major within the runtime's supported policy
    #[arg(long, value_parser = clap::value_parser!(u16).range(8..))]
    pub java: Option<u16>,
    /// Import only: author name
    #[arg(long)]
    pub author: Option<String>,
    /// Import only: modpack display name
    #[arg(long)]
    pub pack_name: Option<String>,
    /// Import only: modpack version
    #[arg(long)]
    pub pack_version: Option<String>,
    /// Import only: data pack folder relative to the pack root
    #[arg(long)]
    pub datapack_folder: Option<String>,
    /// Import only: parent folder for world directories, relative to the pack root
    #[arg(long)]
    pub world_folder: Option<String>,
    /// Import only: additional accepted Minecraft versions
    #[arg(long, value_delimiter = ',')]
    pub game_versions: Option<Vec<String>>,
}

/// Inspect and continue the existing workflow-specific saved inputs in one selected root.
#[derive(Debug, Clone, Subcommand)]
pub enum PendingCommand {
    /// List saved operations without network access or durable changes
    List {
        #[arg(long)]
        json: bool,
    },
    /// Show exact input identities and explicitly unknown metadata
    Show {
        id: String,
        #[arg(long)]
        json: bool,
    },
    /// Revalidate a selected recipe and request fresh workflow approval
    Resume {
        id: String,
        #[arg(long = "file", value_name = "KEY=PATH")]
        files: Vec<String>,
        #[command(flatten)]
        import_options: Box<PendingImportOptions>,
        /// Scan direct regular children using original digests; candidates are reverified on resume
        #[arg(long)]
        downloads_dir: Option<PathBuf>,
        /// Explicitly resolve and open permitted exact provider pages; never during preview
        #[arg(long)]
        open_downloads: bool,
        /// Wait for missing saved-build downloads, then request fresh approval
        #[arg(long, value_name = "SECONDS", requires = "downloads_dir", value_parser = clap::value_parser!(u64).range(1..=3600))]
        wait_downloads: Option<u64>,
    },
    /// Discard only this unchanged saved recipe; preserve downloads, content and recovery data
    Discard { id: String },
}

/// Read-only authoring inspection; never resolves or rewrites dependencies.
#[derive(Debug, Clone, Subcommand)]
pub enum ManifestCommand {
    /// Show effective intent, policy, bindings and recorded identity for a logical key
    Explain {
        dependency: String,
        #[arg(long)]
        json: bool,
    },
    /// Compare current constraints with the recorded lock, without resolving a candidate
    Diff {
        #[arg(long)]
        json: bool,
    },
}

/// Verify the current project; never select updates or repair files.
#[derive(Debug, Clone, Default, Args)]
pub struct CheckArgs {
    /// Validate author files and any present lock, without reading content or providers
    #[arg(long, conflicts_with = "online")]
    pub documents: bool,
    /// Also check fresh provider metadata for every exact locked provider selection
    #[arg(long)]
    pub online: bool,
    /// Include successful checks and all unverified evidence
    #[arg(skip)]
    pub details: bool,
    /// Emit a structured report, including useful findings before a failed check
    #[arg(long, conflicts_with = "details")]
    pub json: bool,
    /// Hide temporary progress
    #[arg(long)]
    pub quiet: bool,
}

/// Local installed-content checks, without repair, downloads or runtime execution.
#[derive(Debug, Clone, Default, Args)]
pub struct InstanceCheckArgs {
    /// Show successful checks and player-owned entries
    #[arg(skip)]
    pub details: bool,
    /// Emit one structured report, including useful findings before failure
    #[arg(long, conflicts_with = "details")]
    pub json: bool,
    /// Hide temporary progress
    #[arg(long)]
    pub quiet: bool,
}

/// Native host information; no project or state directory is required.
#[derive(Debug, Clone, Default, Args)]
pub struct DoctorArgs {
    /// Probe this local Java executable; relative paths use the invocation directory
    #[arg(long)]
    pub java: Option<PathBuf>,
    /// Probe Java and compare it with empack's policy for this exact Minecraft version
    #[arg(long)]
    pub minecraft: Option<String>,
    /// Include executable/build information and native capability details
    #[arg(skip)]
    pub details: bool,
    /// Emit a structured host report, including unsuccessful requested checks
    #[arg(long, conflicts_with = "details")]
    pub json: bool,
    /// Hide temporary probe progress
    #[arg(long)]
    pub quiet: bool,
}

/// Available empack commands
#[derive(Debug, Clone, Subcommand)]
pub enum Commands {
    /// Check project files, recorded dependencies, and local content
    Check(CheckArgs),
    /// Explain manifest settings and compare them with the lock
    Manifest {
        #[command(subcommand)]
        command: ManifestCommand,
    },
    /// Keep the current provider versions on future updates
    Pin {
        #[arg(required = true)]
        dependencies: Vec<String>,
    },
    /// Allow future updates to choose another provider version
    Unpin {
        #[arg(required = true)]
        dependencies: Vec<String>,
    },
    /// Show the selected project, installation, or publisher
    Status {
        /// Select a context when a directory contains more than one workspace role
        #[arg(long, value_parser = ["author", "publisher", "instance"])]
        context: Option<String>,
        /// Emit the versioned status report as JSON
        #[arg(long)]
        json: bool,
    },
    /// Inspect, resume, or discard work waiting for files
    Pending {
        #[command(subcommand)]
        command: PendingCommand,
    },
    /// Create signed pack releases and channel files
    Release {
        #[command(subcommand)]
        command: ReleaseCommand,
    },
    /// Install, check, and update a distributed pack
    #[command(
        after_help = "Select an existing directory with empack --workdir INSTANCE instance <command>.
Create an empty directory before the first installation.
Use install for a local snapshot; subscribe then update --apply for a signed channel.
First installation defaults to client; choose --side server for a server.
Updates infer the installed side/layout; omit --apply to preview without saving an offer or installing files."
    )]
    Instance {
        #[command(subcommand)]
        command: InstanceCommand,
    },

    /// Show Empack and Java information; probe Java when requested
    Doctor(DoctorArgs),

    /// Create a project or import a modpack archive
    Init(InitArgs),

    /// Apply authored changes while keeping valid locked versions
    Sync {
        /// Acquire and verify all remote references before publishing the complete batch
        #[arg(long)]
        materialize: bool,
    },

    /// Preview or apply a Minecraft or loader change
    Migrate(MigrationArgs),

    /// Preview dependency updates; use --apply to apply the reviewed changes
    Update(UpdateArgs),

    /// Record verified content changes without replacing files
    Adopt {
        /// Exact logical keys already declared or tracked by the project
        #[arg(required_unless_present = "from", conflicts_with = "from")]
        dependencies: Vec<String>,
        /// Describe new installed content using local files, URLs, or provider selectors
        #[arg(long, num_args = 1.., conflicts_with = "dependencies")]
        from: Vec<String>,
        #[command(flatten)]
        selection: AdoptionSourceArgs,
    },

    /// Export pack archives
    Build(BuildArgs),

    /// Add a new dependency; use update to change an existing selection
    #[command(
        after_help = "To change an existing dependency, run empack update DEPENDENCY to preview it, then add --apply to apply the change."
    )]
    Add {
        /// Publish verified independent groups after resolution; report blocked groups as failure
        #[arg(long)]
        continue_independent: bool,
        /// Mod names, URLs, or project IDs to add
        #[arg(
            required = true,
            value_name = "SOURCE",
            help = "Names, provider URLs/IDs, HTTPS files, or local paths"
        )]
        mods: Vec<String>,

        /// Search platform preference
        #[arg(
            long,
            value_enum,
            help = "Provider for project resolution or supplied-file identification"
        )]
        platform: Option<SearchPlatform>,

        /// Project type to search for (skips tiered search when specified)
        #[arg(long = "type", visible_alias = "project-type", value_enum)]
        project_type: Option<CliProjectType>,

        /// Pin a specific Modrinth version ID (skips version selection)
        #[arg(long, value_name = "ID")]
        version_id: Option<String>,

        /// Pin a specific CurseForge file ID (skips version selection)
        #[arg(long, value_name = "ID")]
        file_id: Option<String>,

        /// YAML file-role destinations and environment choices for one provider project
        #[arg(long, value_name = "PATH")]
        file_plan: Option<PathBuf>,

        /// Track an HTTPS download as local content instead of retaining its URL
        #[arg(long)]
        download_as_local: bool,
    },

    /// Remove dependencies or forget their declarations
    #[command(alias = "rm")]
    Remove {
        /// Exact logical dependency keys to remove
        #[arg(
            required = true,
            value_name = "DEPENDENCY",
            help = "Exact logical dependency keys"
        )]
        mods: Vec<String>,

        /// Remove direct dependencies from empack.yml; keep installed files.
        #[arg(long)]
        forget: bool,

        /// Accept unknown dependents; known requirements still prevent deletion.
        #[arg(long, conflicts_with = "forget")]
        acknowledge_unknown: bool,
    },

    /// Inspect, finish, or restore interrupted file changes
    Recover {
        #[arg(value_enum, default_value = "inspect")]
        action: CliRecoveryAction,
        /// Require the exact operation reported by inspection
        #[arg(long)]
        operation: Option<String>,
    },

    /// Remove selected generated files or saved work
    Clean {
        /// What to clean
        #[arg(
            help = "What to clean: builds, cache, continuation, import, sync, retained, recovery (settled staging), all (builds and cache)"
        )]
        targets: Vec<String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum CliRecoveryAction {
    /// Show interrupted publication and available recovery actions
    Inspect,
    /// Finish publishing the verified candidate
    Finish,
    /// Restore changes owned by the interrupted operation
    Restore,
}

/// Search platform preference for project resolution
#[derive(Debug, Clone, PartialEq, Eq, clap::ValueEnum)]
pub enum SearchPlatform {
    /// Prefer Modrinth
    Modrinth,
    /// Prefer CurseForge
    Curseforge,
    /// Search both platforms
    Both,
}

/// Archive format for distribution packages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum CliArchiveFormat {
    Zip,
    #[value(name = "tar.gz")]
    TarGz,
    #[value(name = "7z")]
    SevenZ,
}

/// Project type filter for the add command.
///
/// When specified, skips tiered type guessing and searches for the given
/// project type directly.
#[derive(Debug, Clone, PartialEq, Eq, clap::ValueEnum)]
pub enum CliProjectType {
    Mod,
    #[value(name = "datapack")]
    Datapack,
    #[value(name = "resourcepack")]
    ResourcePack,
    Shader,
    World,
}

impl std::str::FromStr for SearchPlatform {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "modrinth" => Ok(SearchPlatform::Modrinth),
            "curseforge" => Ok(SearchPlatform::Curseforge),
            "both" => Ok(SearchPlatform::Both),
            _ => Err(format!("Invalid search platform: {}", s)),
        }
    }
}

impl Commands {
    /// JSON reports reserve stdout for their payload; diagnostics use stderr.
    pub fn emits_json(&self) -> bool {
        matches!(
            self,
            Self::Status { json: true, .. }
                | Self::Check(CheckArgs { json: true, .. })
                | Self::Doctor(DoctorArgs { json: true, .. })
                | Self::Instance {
                    command: InstanceCommand::Check(InstanceCheckArgs { json: true, .. })
                }
                | Self::Update(UpdateArgs { json: true, .. })
                | Self::Migrate(MigrationArgs { json: true, .. })
                | Self::Build(BuildArgs { json: true, .. })
                | Self::Manifest {
                    command: ManifestCommand::Diff { json: true }
                        | ManifestCommand::Explain { json: true, .. },
                }
                | Self::Pending {
                    command: PendingCommand::List { json: true }
                        | PendingCommand::Show { json: true, .. },
                }
        )
    }

    /// Check if command requires an initialized modpack directory
    pub fn requires_modpack(&self) -> bool {
        match self {
            Commands::Instance { .. } | Commands::Release { .. } | Commands::Pending { .. } => {
                false
            }
            Commands::Recover { .. } => false,
            Commands::Check(_) | Commands::Doctor(_) | Commands::Status { .. } => false,
            Commands::Init(..) => false,
            Commands::Sync { .. }
            | Commands::Manifest { .. }
            | Commands::Pin { .. }
            | Commands::Unpin { .. } => true,
            Commands::Build(..) => true,
            Commands::Add { .. }
            | Commands::Update(_)
            | Commands::Adopt { .. }
            | Commands::Migrate(_) => true,
            Commands::Remove { .. } => true,
            Commands::Clean { .. } => true,
        }
    }

    /// Get execution order for command
    pub fn execution_order(&self) -> u8 {
        match self {
            Commands::Instance { .. } | Commands::Release { .. } | Commands::Pending { .. } => 1,
            Commands::Recover { .. } => 0,
            Commands::Check(_) | Commands::Doctor(_) | Commands::Status { .. } => 0,
            Commands::Init(..) => 1,
            Commands::Clean { .. } => 2,
            Commands::Sync { .. }
            | Commands::Manifest { .. }
            | Commands::Pin { .. }
            | Commands::Unpin { .. } => 5,
            Commands::Add { .. }
            | Commands::Update(_)
            | Commands::Adopt { .. }
            | Commands::Migrate(_) => 6,
            Commands::Remove { .. } => 7,
            Commands::Build(..) => 10,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_commands_parse_exact_keys_and_explicit_assistance() {
        for args in [
            vec!["empack", "pending", "list", "--json"],
            vec!["empack", "pending", "show", "abcdef", "--json"],
            vec![
                "empack",
                "pending",
                "resume",
                "abcdef",
                "--file",
                "locked:mod:main=/tmp/file",
                "--downloads-dir",
                "/tmp/downloads",
                "--open-downloads",
                "--wait-downloads",
                "1",
            ],
            vec![
                "empack",
                "pending",
                "resume",
                "abcdef",
                "--import-optional-default",
                "false",
                "--import-local-files",
            ],
            vec!["empack", "pending", "discard", "abcdef"],
        ] {
            assert!(Cli::try_parse_from(args).is_ok());
        }
        let parsed = Cli::try_parse_from([
            "empack",
            "pending",
            "resume",
            "abcdef",
            "--replace-project",
            "--exclude-auxiliary",
            "--java",
            "21",
            "--modloader",
            "fabric",
            "--loader-version",
            "0.16.14",
            "--mc-version",
            "1.21.1",
            "--world-folder",
            "saves",
            "--datapack-folder",
            "datapacks",
            "--pack-name",
            "Pack Ω 日本",
            "--pack-version",
            "2",
            "--author",
            "Tester",
            "--game-versions",
            "1.21.1,1.21.2",
        ])
        .unwrap();
        let Some(Commands::Pending {
            command: PendingCommand::Resume { import_options, .. },
        }) = parsed.command
        else {
            panic!("expected pending resume")
        };
        assert_eq!(import_options.java, Some(21));
        assert_eq!(import_options.pack_name.as_deref(), Some("Pack Ω 日本"));
        assert_eq!(
            import_options.game_versions,
            Some(vec!["1.21.1".into(), "1.21.2".into()])
        );
        assert!(import_options.replace_project && import_options.exclude_auxiliary);
        assert!(
            Cli::try_parse_from(["empack", "pending", "resume", "abcdef", "--java", "7"]).is_err()
        );
        for args in [
            vec![
                "empack",
                "pending",
                "resume",
                "abcdef",
                "--wait-downloads",
                "1",
            ],
            vec![
                "empack",
                "pending",
                "resume",
                "abcdef",
                "--downloads-dir",
                "/tmp/downloads",
                "--wait-downloads",
                "0",
            ],
            vec![
                "empack",
                "pending",
                "resume",
                "abcdef",
                "--downloads-dir",
                "/tmp/downloads",
                "--wait-downloads",
                "3601",
            ],
        ] {
            assert!(Cli::try_parse_from(args).is_err());
        }
        assert!(Cli::try_parse_from(["empack", "pending", "discard"]).is_err());
        assert!(Cli::try_parse_from(["empack", "pending", "list", "--open-downloads"]).is_err());
    }

    #[test]
    fn publisher_setup_and_update_conveniences_parse_explicitly() {
        assert!(Cli::try_parse_from(["empack", "release", "init"]).is_err());
        assert!(
            Cli::try_parse_from(["empack", "release", "init", "--key-file", "private/key"]).is_ok()
        );
        for arguments in [
            vec!["empack", "release", "publish-channel"],
            vec!["empack", "release", "channel"],
            vec!["empack", "release", "channel", "create"],
        ] {
            assert!(Cli::try_parse_from(arguments).is_err());
        }
        assert!(matches!(Cli::try_parse_from([
            "empack", "release", "channel", "create", "release-id", "--channel", "stable",
            "--base-url", "https://packs.example.org/", "--sequence", "2", "--key-file", "private/key",
            "--previous-key", "old-public-key",
        ]).unwrap().command,
            Some(Commands::Release { command: ReleaseCommand::Channel { command: ReleaseChannelCommand::Create {
                release, channel, base_url, sequence: 2, keys, previous_keys,
            } } }) if release == "release-id" && channel == "stable" && base_url == "https://packs.example.org/" && keys == vec![PathBuf::from("private/key")] && previous_keys == vec!["old-public-key"]
        ));
        assert!(matches!(
            Cli::try_parse_from(["empack", "instance", "check-updates"])
                .unwrap()
                .command,
            Some(Commands::Instance {
                command: InstanceCommand::CheckUpdates { envelope: None }
            })
        ));
        assert!(Cli::try_parse_from(["empack", "instance", "observe-channel"]).is_err());
        assert!(Cli::try_parse_from(["empack", "instance", "update", "--check"]).is_err());
        assert!(
            Cli::try_parse_from([
                "empack",
                "instance",
                "update",
                "local-release.json",
                "--channel-file",
                "offer.json"
            ])
            .is_err()
        );
        assert!(
            matches!(Cli::try_parse_from(["empack", "instance", "update", "--channel-file", "offer.json"]).unwrap().command,
            Some(Commands::Instance { command: InstanceCommand::Update { apply: false, channel_file: Some(path), .. } }) if path.as_path() == std::path::Path::new("offer.json"))
        );

        for (flags, expected) in [
            (vec![], false),
            (vec!["--yes"], false),
            (vec!["--apply"], true),
        ] {
            let mut arguments = vec!["empack", "instance", "update"];
            arguments.extend(flags);
            assert!(matches!(Cli::try_parse_from(arguments).unwrap().command,
                Some(Commands::Instance { command: InstanceCommand::Update { apply, .. } }) if apply == expected));
        }
    }

    #[test]
    fn documented_beta_workflows_parse() {
        for command in [
            "empack init my-pack --modloader fabric --mc-version 1.21.1",
            "empack --workdir my-pack add --platform modrinth sodium",
            "empack --workdir my-pack build modrinth",
            "empack build prism --optional-defaults",
            "empack build server --optional CHOICE=true",
            "empack pending resume abcdef --file locked:mod:main=/tmp/download.jar",
            "empack --workdir ./instance instance install ./export/release.json --sha256 PAYLOAD_SHA256",
            "empack --workdir ./instance instance update --side server",
            "empack --workdir ./publisher --yes release stage ./export --key-file /tmp/publisher.key",
            "empack --workdir ./publisher --yes release channel create RELEASE_ID --channel stable --base-url https://packs.example.org/ --sequence 1 --key-file /tmp/publisher.key",
        ] {
            Cli::try_parse_from(command.split_whitespace())
                .unwrap_or_else(|error| panic!("Documented command failed: {command}: {error}"));
        }
    }

    #[test]
    fn instance_launch_preserves_native_argument_boundaries() {
        assert!(Cli::try_parse_from(["empack", "instance", "launch"]).is_err());
        assert!(
            Cli::try_parse_from([
                "empack",
                "instance",
                "launch",
                "--allow-offline",
                "--",
                "java"
            ])
            .is_err()
        );
        assert!(
            Cli::try_parse_from([
                "empack",
                "instance",
                "launch",
                "--check-updates",
                "--allow-offline",
                "--",
                "java"
            ])
            .is_ok()
        );
        assert!(Cli::try_parse_from(["empack", "instance", "recover-runtime"]).is_err());
        assert!(
            Cli::try_parse_from([
                "empack",
                "instance",
                "recover-runtime",
                "--acknowledge-stopped"
            ])
            .is_ok()
        );
        let cli = Cli::try_parse_from([
            "empack",
            "instance",
            "launch",
            "--java-runtime",
            "--",
            "/path with spaces/java",
            "-Xmx2G",
            "literal $value",
        ])
        .unwrap();
        let Some(Commands::Instance {
            command:
                InstanceCommand::Launch {
                    command,
                    java_runtime,
                    ..
                },
        }) = cli.command
        else {
            panic!()
        };
        assert!(java_runtime);
        assert_eq!(
            command,
            vec![
                std::ffi::OsString::from("/path with spaces/java"),
                "-Xmx2G".into(),
                "literal $value".into()
            ]
        );
    }

    #[test]
    fn instance_install_requires_a_digest_and_keeps_exact_input_associations() {
        assert!(Cli::try_parse_from(["empack", "instance", "install", "release.json"]).is_err());
        let cli = Cli::try_parse_from([
            "empack",
            "instance",
            "install",
            "release.json",
            "--sha256",
            &"00".repeat(32),
            "--side",
            "server",
            "--choice",
            "extra=yes",
            "--file",
            "one=some=file.jar",
        ])
        .unwrap();
        let Some(Commands::Instance {
            command:
                InstanceCommand::Install {
                    side,
                    choices,
                    files,
                    ..
                },
        }) = cli.command
        else {
            panic!("not instance install")
        };
        assert_eq!(side.as_deref(), Some("server"));
        assert_eq!(choices, ["extra=yes"]);
        assert_eq!(files, ["one=some=file.jar"]);
    }

    use clap::CommandFactory;
    use std::str::FromStr;

    #[test]
    fn help_never_displays_provider_credential_values() {
        let help = Cli::command().render_long_help().to_string();
        if let Some(key) = AppConfig::default().curseforge_api_client_key {
            assert!(!help.contains(&key));
        }
        let command = Cli::command();
        let argument = command
            .get_arguments()
            .find(|arg| arg.get_id() == "curseforge_api_client_key")
            .unwrap();
        assert!(argument.is_hide_default_value_set());
        assert!(argument.is_hide_env_values_set());
    }

    #[test]
    fn retired_workflow_continuation_commands_report_usage() {
        for arguments in [
            vec!["empack", "sync", "--continue"],
            vec!["empack", "sync", "--file", "one/primary=file"],
            vec!["empack", "sync", "--continue", "--materialize"],
        ] {
            let error = Cli::try_parse_from(arguments).unwrap_err();
            assert_eq!(error.kind(), clap::error::ErrorKind::UnknownArgument);
        }
        for command in ["continue", "discard-pending", "prepare"] {
            assert_eq!(
                Cli::try_parse_from(["empack", "instance", command])
                    .unwrap_err()
                    .kind(),
                clap::error::ErrorKind::InvalidSubcommand,
            );
        }
        let cli = Cli::try_parse_from([
            "empack",
            "pending",
            "resume",
            "abcdef",
            "--file",
            "one/primary=some=file",
        ])
        .unwrap();
        let Some(Commands::Pending {
            command: PendingCommand::Resume { files, .. },
        }) = cli.command
        else {
            panic!("not pending resume");
        };
        assert_eq!(files, ["one/primary=some=file"]);
    }

    #[test]
    fn import_file_associations_require_an_archive_and_preserve_paths() {
        assert!(
            Cli::try_parse_from(["empack", "init", "--import-file", "declared:0=file"]).is_err()
        );
        let cli = Cli::try_parse_from([
            "empack",
            "init",
            "--from",
            "pack.mrpack",
            "--import-file",
            "declared:0=some=file.zip",
            "--import-file",
            "declared:1=second.zip",
        ])
        .unwrap();
        let Some(Commands::Init(args)) = cli.command else {
            panic!("not initialization")
        };
        assert_eq!(
            args.import_files,
            ["declared:0=some=file.zip", "declared:1=second.zip"]
        );
    }

    #[test]
    fn pending_import_accepts_decisions_and_retired_init_continue_refuses() {
        let cli = Cli::try_parse_from([
            "empack",
            "pending",
            "resume",
            "abcdef",
            "--file",
            "exact=file.jar",
            "--import-optional-default",
            "false",
            "--import-local-files",
            "--exclude-auxiliary",
        ])
        .unwrap();
        let Some(Commands::Pending {
            command:
                PendingCommand::Resume {
                    files,
                    import_options,
                    ..
                },
        }) = cli.command
        else {
            panic!("not pending resume");
        };
        assert_eq!(files, ["exact=file.jar"]);
        assert_eq!(import_options.import_optional_default, Some(false));
        assert!(import_options.import_local_files);
        assert!(import_options.exclude_auxiliary);
        for args in [
            vec!["empack", "init", "--continue"],
            vec!["empack", "init", "--continue", "--from", "archive.zip"],
        ] {
            assert_eq!(
                Cli::try_parse_from(args).unwrap_err().kind(),
                clap::error::ErrorKind::UnknownArgument
            );
        }
        for flag in ["--import-local-files", "--exclude-auxiliary"] {
            assert!(Cli::try_parse_from(["empack", "init", flag]).is_err());
        }
    }

    #[test]
    fn search_platform_from_str_supports_known_aliases() {
        assert_eq!(
            SearchPlatform::from_str("modrinth").unwrap(),
            SearchPlatform::Modrinth
        );
        assert_eq!(
            SearchPlatform::from_str("curseforge").unwrap(),
            SearchPlatform::Curseforge
        );
        assert_eq!(
            SearchPlatform::from_str("both").unwrap(),
            SearchPlatform::Both
        );
        assert!(SearchPlatform::from_str("unknown").is_err());
    }

    #[test]
    fn commands_surface_metadata_matches_expected_values() {
        assert!(!Commands::Doctor(DoctorArgs::default()).requires_modpack());
        assert!(Commands::Sync { materialize: false }.requires_modpack());
        assert!(Commands::Build(BuildArgs::default()).requires_modpack());
        assert_eq!(Commands::Doctor(DoctorArgs::default()).execution_order(), 0);
        assert_eq!(Commands::Init(InitArgs::default()).execution_order(), 1);
        assert_eq!(Commands::Clean { targets: vec![] }.execution_order(), 2);
        assert_eq!(Commands::Sync { materialize: false }.execution_order(), 5);
        assert_eq!(
            Commands::Add {
                mods: vec![],
                platform: None,
                project_type: None,
                version_id: None,
                file_id: None,
                file_plan: None,
                download_as_local: false,
                continue_independent: false,
            }
            .execution_order(),
            6
        );
        assert_eq!(
            Commands::Remove {
                mods: vec![],
                forget: false,
                acknowledge_unknown: false,
            }
            .execution_order(),
            7
        );
        assert_eq!(Commands::Build(BuildArgs::default()).execution_order(), 10);
    }

    #[test]
    fn build_args_default_matches_expected_defaults() {
        let args = BuildArgs::default();
        assert!(args.targets.is_empty());
        assert!(!args.clean);
        assert_eq!(args.format, None);
        assert_eq!(args.downloads_dir, None);
    }

    #[test]
    fn build_archive_override_distinguishes_absence_from_explicit_zip() {
        for (arguments, expected) in [
            (vec!["empack", "build", "prism"], None),
            (
                vec!["empack", "build", "prism", "--format", "zip"],
                Some(CliArchiveFormat::Zip),
            ),
            (
                vec!["empack", "build", "prism", "--format", "tar.gz"],
                Some(CliArchiveFormat::TarGz),
            ),
            (
                vec!["empack", "build", "prism", "--format", "7z"],
                Some(CliArchiveFormat::SevenZ),
            ),
        ] {
            let cli = Cli::try_parse_from(arguments).unwrap();
            let Some(Commands::Build(args)) = cli.command else {
                panic!("Expected build command")
            };
            assert_eq!(args.format, expected);
        }
        assert!(Cli::try_parse_from(["empack", "build", "--continue", "--format", "zip"]).is_err());
    }

    #[test]
    fn cli_config_load_from_parses_arguments_and_config() {
        let _guard = crate::test_support::env_lock().lock().unwrap();
        crate::display::test_utils::clean_test_env();
        let _cli_env = crate::test_support::isolate_cli_env();

        let config = CliConfig::load_from([
            "empack",
            "--color",
            "always",
            "--log-level",
            "4",
            "--net-timeout",
            "45",
            "-j",
            "8",
            "--yes",
            "--dry-run",
            "init",
            "--force",
        ])
        .expect("parse cli config");

        assert_eq!(
            config.app_config.color,
            crate::primitives::TerminalCapsDetectIntent::Always
        );
        assert_eq!(config.app_config.log_level, 4);
        assert_eq!(config.app_config.net_timeout, 45);
        assert_eq!(config.app_config.cpu_jobs, 8);
        assert!(config.app_config.yes);
        assert!(config.app_config.dry_run);
        assert!(matches!(config.command, Some(Commands::Init(_))));
    }

    #[test]
    fn cli_load_for_process_from_returns_display_for_help() {
        let _cli_env = crate::test_support::isolate_cli_env();
        let mut graph = Cli::command();
        graph.build();
        for args in [["empack", "--help"], ["empack", "-h"], ["empack", "help"]] {
            let CliLoad::Display(message) = CliConfig::load_for_process_from(args)
                .expect("help should not be treated as a parse failure")
            else {
                panic!("help should return a display payload");
            };
            assert!(message.contains("Create, export, and update Minecraft modpacks"));
            assert!(message.contains("Usage:"));
            let headings = ["Author:", "Install:", "Publish:", "Tools:"]
                .map(|heading| message.find(&format!("\n{heading}\n")).unwrap());
            assert!(headings.windows(2).all(|pair| pair[0] < pair[1]));
            for command in graph
                .get_subcommands()
                .filter(|command| !command.is_hide_set())
            {
                assert_eq!(
                    message
                        .lines()
                        .filter_map(|line| line.strip_prefix("  "))
                        .filter(|row| !row.starts_with(char::is_whitespace))
                        .filter(
                            |row| row.split_ascii_whitespace().next() == Some(command.get_name())
                        )
                        .count(),
                    1,
                    "{} must remain visible exactly once in grouped help",
                    command.get_name()
                );
            }
        }
        // Reordering preserves the parser's descriptions, aliases and wrapping,
        // including narrow help; only the command section headings change.
        for width in [40, 100] {
            for long in [false, true] {
                let mut command = Cli::command().term_width(width);
                let original = if long {
                    command.render_long_help()
                } else {
                    command.render_help()
                }
                .to_string();
                let grouped = help::group_root_commands(&original);
                assert!(grouped.contains("\nPublish:\n"));
                let content = |text: &str| {
                    let mut lines: Vec<_> = text
                        .lines()
                        .filter(|line| !line.is_empty())
                        .filter(|line| {
                            !matches!(
                                *line,
                                "Commands:" | "Author:" | "Install:" | "Publish:" | "Tools:"
                            )
                        })
                        .map(str::to_owned)
                        .collect();
                    lines.sort();
                    lines
                };
                assert_eq!(content(&original), content(&grouped));
            }
        }
        let nested = Cli::try_parse_from(["empack", "instance", "--help"])
            .unwrap_err()
            .to_string();
        assert_eq!(help::group_root_commands(&nested), nested);
    }

    #[test]
    fn cli_load_for_process_from_returns_parse_error_for_invalid_args() {
        let result = CliConfig::load_for_process_from(["empack", "--definitely-invalid-flag"]);

        match result {
            Err(ConfigError::ParseError { reason, .. }) => {
                assert!(reason.contains("--definitely-invalid-flag"));
            }
            Ok(CliLoad::Display(_)) => panic!("invalid args should not be treated as help/version"),
            Ok(CliLoad::Ready(_)) => panic!("invalid args should not parse successfully"),
            Err(other) => panic!("unexpected error type: {other}"),
        }
    }

    #[test]
    fn cli_command_graph_is_structurally_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn cli_command_graph_exposes_build_and_pending_assistance_contract() {
        let command = Cli::command();
        let build = command
            .get_subcommands()
            .find(|c| c.get_name() == "build")
            .unwrap();
        assert!(!build.get_arguments().any(|a| matches!(
            a.get_id().as_str(),
            "continue_build" | "associate_downloads"
        )));
        let downloads = build
            .get_arguments()
            .find(|a| a.get_id() == "downloads_dir")
            .unwrap();
        assert_eq!(downloads.get_long(), Some("downloads-dir"));
        assert_eq!(
            downloads.get_env().and_then(|v| v.to_str()),
            Some("EMPACK_DOWNLOADS_DIR")
        );
        let pending = command
            .get_subcommands()
            .find(|c| c.get_name() == "pending")
            .unwrap();
        let resume = pending
            .get_subcommands()
            .find(|c| c.get_name() == "resume")
            .unwrap();
        for key in ["files", "downloads_dir", "wait_downloads", "open_downloads"] {
            assert!(resume.get_arguments().any(|a| a.get_id() == key), "{key}");
        }
    }

    #[test]
    fn cli_command_graph_exposes_remove_alias() {
        let command = Cli::command();
        let remove = command
            .get_subcommands()
            .find(|subcommand| subcommand.get_name() == "remove")
            .expect("remove subcommand");

        assert!(
            remove.get_all_aliases().any(|alias| alias == "rm"),
            "remove command should expose rm alias"
        );
    }

    #[test]
    fn retired_build_continuation_flags_report_usage() {
        for args in [
            vec!["empack", "build", "--continue"],
            vec!["empack", "build", "--continue", "prism"],
            vec!["empack", "build", "--continue", "--clean"],
            vec!["empack", "build", "--continue", "--format", "tar.gz"],
            vec![
                "empack",
                "build",
                "--associate-download",
                "mod.jar=chosen.jar",
            ],
            vec!["empack", "pending", "resume", "abcdef", "--clean"],
            vec![
                "empack", "pending", "resume", "abcdef", "--format", "tar.gz",
            ],
            vec!["empack", "pending", "resume", "abcdef", "prism"],
        ] {
            let error = CliConfig::load_from(args)
                .err()
                .expect("retired flags and saved recipe changes must refuse");
            assert!(error.to_string().contains("unexpected"), "{error}");
        }
    }

    #[test]
    fn pending_resume_parses_download_directory() {
        let config = CliConfig::load_from([
            "empack",
            "pending",
            "resume",
            "abcdef",
            "--downloads-dir",
            "/tmp/downloads",
        ])
        .unwrap();
        let Some(Commands::Pending {
            command: PendingCommand::Resume { downloads_dir, .. },
        }) = config.command
        else {
            panic!("expected pending resume")
        };
        assert_eq!(
            downloads_dir.as_deref(),
            Some(std::path::Path::new("/tmp/downloads"))
        );
    }

    #[test]
    fn pending_resume_parses_exact_file_associations() {
        let config = CliConfig::load_from([
            "empack",
            "pending",
            "resume",
            "abcdef",
            "--file",
            "locked:mod:main=chosen.jar",
        ])
        .unwrap();
        let Some(Commands::Pending {
            command: PendingCommand::Resume { files, .. },
        }) = config.command
        else {
            panic!("expected pending resume")
        };
        assert_eq!(files, ["locked:mod:main=chosen.jar"]);
    }

    #[test]
    fn cli_config_load_from_supports_remove_alias() {
        let config = CliConfig::load_from(["empack", "rm", "sodium"]).expect("parse remove alias");

        let Some(Commands::Remove { mods, .. }) = config.command else {
            panic!("expected remove command");
        };

        assert_eq!(mods, vec!["sodium"]);
    }

    #[test]
    fn cli_config_load_from_reads_build_downloads_dir_from_env() {
        let _guard = crate::test_support::env_lock().lock().unwrap();
        crate::display::test_utils::clean_test_env();
        let _cli_env = crate::test_support::isolate_cli_env();
        unsafe {
            std::env::set_var("EMPACK_DOWNLOADS_DIR", "/tmp/from-env");
        }

        let config = CliConfig::load_from(["empack", "build", "prism"]).expect("parse build");

        let Some(Commands::Build(args)) = config.command else {
            panic!("expected build command");
        };

        assert_eq!(args.targets, vec!["prism"]);
        assert_eq!(args.downloads_dir.as_deref(), Some("/tmp/from-env"));
    }
}

#[cfg(test)]
#[test]
fn global_detail_controls_preserve_update_selection_and_json_conflicts() {
    for args in [
        vec!["empack", "--details", "update", "--all", "--held"],
        vec!["empack", "update", "--all", "--held", "--details"],
    ] {
        let cli = Cli::try_parse_from(args).unwrap();
        assert!(cli.config.details);
        assert!(matches!(
            cli.command,
            Some(Commands::Update(UpdateArgs {
                all: true,
                held: true,
                ..
            }))
        ));
    }
    for args in [
        vec!["empack", "update", "--all", "--details", "--no-details"],
        vec!["empack", "check", "--json", "--details"],
        vec!["empack", "doctor", "--details", "--json"],
        vec!["empack", "instance", "check", "--json", "--details"],
    ] {
        assert!(Cli::try_parse_from(args).is_err());
    }
    let cli = Cli::try_parse_from(["empack", "add", "a-pack.zip", "--no-details"]).unwrap();
    assert!(cli.config.no_details);
    assert!(!cli.config.details);
}

#[cfg(test)]
#[test]
fn provider_file_plan_flag_selects_an_explicit_document() {
    let cli = Cli::try_parse_from([
        "empack",
        "add",
        "--platform",
        "modrinth",
        "renderer",
        "--file-plan",
        "choices.yml",
    ])
    .unwrap();
    assert!(
        matches!(cli.command, Some(Commands::Add { file_plan: Some(path), .. }) if path == std::path::Path::new("choices.yml"))
    );
}

#[test]
fn adoption_source_choices_are_explicit_and_cannot_mix_with_tracked_keys() {
    for args in [
        vec!["empack", "adopt", "--from", "project/pack/mods/example.jar"],
        vec![
            "empack",
            "adopt",
            "--from",
            "renderer",
            "--platform",
            "modrinth",
            "--version-id",
            "RootVer1",
            "--file-plan",
            "files.yml",
        ],
        vec!["empack", "adopt", "tracked-key"],
    ] {
        Cli::try_parse_from(args).unwrap();
    }
    for args in [
        vec!["empack", "adopt"],
        vec!["empack", "adopt", "tracked-key", "--from", "other.jar"],
        vec!["empack", "adopt", "tracked-key", "--platform", "modrinth"],
        vec![
            "empack",
            "adopt",
            "--from",
            "renderer",
            "--version-id",
            "RootVer1",
            "--file-id",
            "123",
        ],
    ] {
        assert!(Cli::try_parse_from(&args).is_err(), "accepted {args:?}");
    }
}

#[cfg(test)]
mod consumer_cli_tests {
    use super::*;
    #[test]
    fn migration_preview_flag_has_equivalent_global_placements() {
        for arguments in [
            vec![
                "empack",
                "--dry-run",
                "migrate",
                "--minecraft",
                "1.21.2",
                "--loader",
                "vanilla",
                "--json",
            ],
            vec![
                "empack",
                "migrate",
                "--dry-run",
                "--minecraft",
                "1.21.2",
                "--loader",
                "vanilla",
                "--json",
            ],
            vec![
                "empack",
                "migrate",
                "--minecraft",
                "1.21.2",
                "--loader",
                "vanilla",
                "--json",
                "--dry-run",
            ],
        ] {
            let parsed = Cli::try_parse_from(&arguments).expect("global preview placement");
            assert!(parsed.config.dry_run, "{arguments:?}");
            assert!(matches!(
                parsed.command,
                Some(Commands::Migrate(MigrationArgs { json: true, .. }))
            ));
        }
    }
    #[test]
    fn update_requires_one_scope_and_explicit_apply() {
        for arguments in [
            vec!["empack", "update"],
            vec!["empack", "update", "--all", "sodium"],
            vec!["empack", "update", "--all", "--select"],
            vec![
                "empack",
                "update",
                "sodium",
                "--select",
                "--pin",
                "sodium=Version1",
            ],
            vec!["empack", "update", "sodium", "--select", "--json"],
        ] {
            assert!(Cli::try_parse_from(arguments).is_err());
        }
        // Environment-backed flags must be checked by value in the command handler.
        // Clap presence conflicts would also reject EMPACK_DRY_RUN=false.
        let both =
            Cli::try_parse_from(["empack", "update", "--all", "--apply", "--dry-run"]).unwrap();
        assert!(both.config.dry_run);
        assert!(matches!(
            both.command,
            Some(Commands::Update(UpdateArgs { apply: true, .. }))
        ));
        let cli = Cli::try_parse_from(["empack", "update", "--all", "--yes"]).unwrap();
        let Some(Commands::Update(options)) = cli.command else {
            panic!("expected update");
        };
        assert!(options.all);
        assert!(!options.apply, "--yes must never imply application");
        assert!(options.dependencies.is_empty());
        let selected = Cli::try_parse_from(["empack", "update", "sodium", "--select"]).unwrap();
        assert!(matches!(
            selected.command,
            Some(Commands::Update(UpdateArgs {
                select: true,
                apply: false,
                ..
            }))
        ));
        let cli =
            Cli::try_parse_from(["empack", "update", "sodium", "lithium", "--apply"]).unwrap();
        let Some(Commands::Update(options)) = cli.command else {
            panic!("expected update");
        };
        assert!(!options.all);
        assert!(options.apply);
        assert_eq!(options.dependencies, ["sodium", "lithium"]);
    }
    #[test]
    fn consumer_delivery_is_explicit_and_cannot_change_a_continuation() {
        let config = CliConfig::load_from([
            "empack",
            "build",
            "prism",
            "server",
            "--delivery",
            "references",
        ])
        .unwrap();
        let Commands::Build(args) = config.command.unwrap() else {
            panic!("expected build")
        };
        assert_eq!(args.targets, ["prism", "server"]);
        assert_eq!(args.delivery.as_deref(), Some("references"));
        for args in [
            vec!["empack", "build", "client-full"],
            vec!["empack", "build", "--continue", "--delivery", "bundled"],
        ] {
            assert!(CliConfig::load_from(args).is_err());
        }
    }
}
