//! Definitions for command line argument mapping and dispatching.
//!
//! An overall introduction of how this module works:
//!
//! 1. [`clap`] handles command line arguments and generate a [`Pacaptr`]
//!    instance holding all the flags and options.
//!
//! 2. [`Config`] reads the configuration file (if it exists) and then merges it
//!    with the current command line arguments using [`Pacaptr::merge_cfg`].
//!
//! 3. The correct package manager to be used will be indicated by the user
//!    (through command line arguments or config file), or, if this is not the
//!    case, automatically detected by [`detect_pm_str`].
//!
//! 4. [`Pacaptr::dispatch`] will call the corresponding trait method, eg.
//!    `.suy()`, according to the combination of flags and options obtained
//!    above.

mod imp;

use std::io;

use clap::{self, ArgAction, CommandFactory, Parser, Subcommand};
use clap_complete::{Generator, Shell};
use figment::Figment;
use itertools::Itertools as _;
use pacaptr::{config::Config, error::Result};

use crate::_built::GIT_VERSION;

fn version() -> &'static str {
    GIT_VERSION.unwrap_or(clap::crate_version!())
}

/// The command line options to be collected.
#[derive(Debug, Parser)]
#[command(
    version = version(),
    author = clap::crate_authors!(),
    about = clap::crate_description!(),
    before_help = format!("{} {}", clap::crate_name!(), version()),
    subcommand_required = true,
    arg_required_else_help = true,
)]
#[allow(clippy::struct_excessive_bools)]
pub struct Pacaptr {
    #[command(subcommand)]
    command: Subcmd,

    /// Specify the package manager to be invoked.
    #[arg(
        global = true,
        number_of_values = 1,
        long = "using",
        alias = "package-manager",
        visible_alias = "pm",
        value_name = "pm"
    )]
    using: Option<String>,

    /// Perform a dry run.
    #[arg(global = true, long, visible_alias = "dryrun")]
    dry_run: bool,

    /// Prevent reinstalling previously installed packages.
    #[arg(global = true, long = "needed")]
    needed: bool,

    /// Answer yes to every question.
    #[arg(
        global = true,
        long,
        visible_alias = "noconfirm",
        visible_alias = "yes"
    )]
    no_confirm: bool,

    /// Remove cache after installation.
    #[arg(global = true, long, visible_alias = "nocache")]
    no_cache: bool,

    /// Suppress log output.
    #[arg(global = true, long, conflicts_with = "dry_run")]
    quiet: bool,

    /// Package name or (sometimes) regex.
    #[arg(global = true, name = "KEYWORDS")]
    keywords: Vec<String>,

    /// Extra Flags passed directly to backend.
    #[arg(last = true, global = true, name = "EXTRA_FLAGS")]
    extra_flags: Vec<String>,
}

#[derive(Debug, Subcommand)]
enum Subcmd {
    #[command(flatten)]
    Package(Operations),

    /// Print shell completions to standard output.
    Completions {
        /// The shell to generate completions for.
        shell: Shell,
    },
}

// For details on operations, flags and flagcounters, see: https://www.archlinux.org/pacman/pacman.8.html
#[derive(Debug, Subcommand)]
#[command(about = clap::crate_description!())]
enum Operations {
    /// Query the package database.
    #[command(short_flag = 'Q', long_flag = "query")]
    Query {
        /// View the changelog of a package if it exists.
        #[arg(short, long = "changelog")]
        c: bool,

        /// Restrict or filter output to explicitly installed packages.
        #[arg(short, long = "explicit")]
        e: bool,

        /// Display information on a given package.
        #[arg(short, long = "info", action(ArgAction::Count))]
        i: u8,

        /// Check that all files owned by the given package(s) are present on
        /// the system.
        #[arg(short, long = "check")]
        k: bool,

        /// List all files owned by a given package.
        #[arg(short, long = "list")]
        l: bool,

        /// Restrict or filter output to packages that were not found in the
        /// sync database(s).
        #[arg(short, long = "foreign")]
        m: bool,

        /// Search for packages that own the specified file(s).
        #[arg(short, long = "owns")]
        o: bool,

        /// Signifies that the package supplied on the command line is a file
        /// and not an entry in the database.
        #[arg(short, long = "file")]
        p: bool,

        /// Search each locally-installed package for names or descriptions that
        /// match regexp.
        #[arg(short, long = "search")]
        s: bool,

        /// Restrict or filter output to packages that are out-of-date on the
        /// local system.
        #[arg(short, long = "upgrades")]
        u: bool,
    },

    /// Remove package(s) from the system.
    #[command(short_flag = 'R', long_flag = "remove")]
    Remove {
        /// Ignore file backup designations.
        #[arg(short, long = "nosave")]
        n: bool,

        /// Only print the targets instead of performing the actual operation.
        #[arg(short, long = "print")]
        p: bool,

        /// Remove package(s) with all their dependencies that are no longer
        /// required.
        #[arg(short, long = "recursive", action(ArgAction::Count))]
        s: u8,
    },

    /// Synchronize packages.
    #[command(short_flag = 'S', long_flag = "sync")]
    Sync {
        /// Remove packages that are no longer installed from the cache as well
        /// as currently unused sync databases to free up disk space.
        #[arg(short, long = "clean", action(ArgAction::Count))]
        c: u8,

        /// Display all the members for each package group specified.
        #[arg(short, long = "groups")]
        g: bool,

        /// Display information on a given sync database package.
        #[arg(short, long = "info", action(ArgAction::Count))]
        i: u8,

        /// List all packages in the specified repositories.
        #[arg(short, long = "list")]
        l: bool,

        /// Only print the targets instead of performing the actual operation.
        #[arg(short, long = "print")]
        p: bool,

        /// Search each package in the sync databases for names or descriptions
        /// that match regexp.
        #[arg(short, long = "search")]
        s: bool,

        /// Upgrade all packages that are out-of-date Each currently-installed
        /// package will be examined and upgraded if a newer package exists.
        #[arg(short, long = "sysupgrade")]
        u: bool,

        /// Retrieve all packages from the server, but do not install/upgrade
        /// anything.
        #[arg(short, long = "downloadonly")]
        w: bool,

        /// Download a fresh copy of the master package database from the
        /// server.
        #[arg(short, long = "refresh")]
        y: bool,
    },

    /// Upgrade or add package(s) to the system and install the required
    /// dependencies from sync repositories.
    #[command(short_flag = 'U', long_flag = "update")]
    Update {
        /// Only print the targets instead of performing the actual operation.
        #[arg(short, long = "print")]
        p: bool,
    },
}

impl Pacaptr {
    /// Generates the current [`Config`] according to current command line
    /// arguments.
    fn cfg(&self) -> Config {
        Config {
            dry_run: self.dry_run,
            needed: self.needed,
            no_confirm: self.no_confirm,
            no_cache: self.no_cache,
            quiet: self.quiet.then_some(true),
            default_pm: self.using.clone(),
        }
    }

    /// Runs the [`Pacaptr`] CLI with automatically detected [`Config`].
    ///
    /// The [`Config`] precedence is defined in the following order:
    /// - CLI flags;
    /// - Environment variables;
    /// - The config file.
    ///
    /// # Errors
    /// See [`Error`](crate::error::Error) for a list of possible errors.
    pub async fn dispatch(&self) -> Result<()> {
        let ops = match &self.command {
            Subcmd::Package(ops) => ops,
            Subcmd::Completions { shell } => {
                return Self::write_completions(*shell, &mut io::stdout().lock());
            }
        };

        let kws = self.keywords.iter().map(AsRef::as_ref).collect_vec();
        let flags = self.extra_flags.iter().map(AsRef::as_ref).collect_vec();

        let cfg = self.cfg().join(
            smol::unblock(|| {
                Figment::new()
                    .join(Config::env_provider())
                    .join(Config::file_provider())
                    .extract::<Config>()
                    .map_err(Box::new)
            })
            .await?,
        );
        imp::dispatch_from(ops, kws, flags, cfg).await
    }

    fn write_completions(shell: Shell, out: &mut impl io::Write) -> Result<()> {
        let mut cmd = Self::command()
            .bin_name(clap::crate_name!())
            // NOTE: We force `clap` to generate completions for pacman-style flag subcommands.
            .mut_subcommands(|subcmd| {
                let short = subcmd.get_short_flag().map(|short| format!("-{short}"));
                let long = subcmd.get_long_flag().map(|long| format!("--{long}"));
                subcmd.visible_aliases(short.into_iter().chain(long))
            });
        cmd.build();
        shell.try_generate(&cmd, out)?;
        Ok(())
    }
}

#[cfg(all(test, feature = "test"))]
mod tests {
    #![allow(clippy::dbg_macro)]

    use std::sync::LazyLock;

    use macro_rules_attribute::apply;
    use smol_macros::test;

    use super::*;

    static MOCK_CFG: LazyLock<Config> = LazyLock::new(|| Config {
        default_pm: Some("mockpm".into()),
        ..Config::default()
    });

    struct DispatchInput<'i> {
        ops: &'i Operations,
        kws: Vec<&'i str>,
        flags: Vec<&'i str>,
    }

    impl<'i> DispatchInput<'i> {
        fn new(matches: &'i Pacaptr) -> Self {
            let ops = match &matches.command {
                Subcmd::Package(ops) => ops,
                Subcmd::Completions { .. } => panic!("expected a package operation"),
            };

            let kws = matches.keywords.iter().map(AsRef::as_ref).collect_vec();
            let flags = matches.extra_flags.iter().map(AsRef::as_ref).collect_vec();
            Self { ops, kws, flags }
        }

        fn dispatch(self) -> impl Future<Output = Result<()>> {
            imp::dispatch_from(self.ops, self.kws, self.flags, MOCK_CFG.clone())
        }
    }

    #[apply(test!)]
    #[should_panic(expected = "should run: suy")]
    async fn simple_syu() {
        let matches = dbg!(Pacaptr::parse_from(["pacaptr", "-Syu"]));
        let input = DispatchInput::new(&matches);

        assert!(matches!(input.ops, &Operations::Sync{ u, y, .. } if y && u));
        assert_eq!(input.kws, [] as [&str; _]);

        input.dispatch().await.unwrap();
    }

    #[apply(test!)]
    #[should_panic(expected = "should run: suy")]
    async fn long_syu() {
        let matches = dbg!(Pacaptr::parse_from([
            "pacaptr",
            "--sync",
            "--refresh",
            "--sysupgrade"
        ]));
        let input = DispatchInput::new(&matches);

        assert!(matches!(input.ops, &Operations::Sync{ u, y, .. } if y && u));
        assert_eq!(input.kws, [] as [&str; _]);

        input.dispatch().await.unwrap();
    }

    #[apply(test!)]
    #[should_panic(expected = r#"should run: sw ["curl", "wget"]"#)]
    async fn simple_sw() {
        let matches = dbg!(Pacaptr::parse_from(["pacaptr", "-Sw", "curl", "wget"]));
        let input = DispatchInput::new(&matches);

        assert!(matches!(input.ops, &Operations::Sync{ w, .. } if w));
        assert_eq!(input.kws, &["curl", "wget"]);

        input.dispatch().await.unwrap();
    }

    #[apply(test!)]
    #[should_panic(expected = r#"should run: s ["docker"]"#)]
    async fn other_flags() {
        let matches = dbg!(Pacaptr::parse_from([
            "pacaptr", "-S", "--dryrun", "--yes", "docker"
        ]));
        let input = DispatchInput::new(&matches);

        assert!(matches.dry_run);
        assert!(matches.no_confirm);
        assert!(matches!(input.ops, &Operations::Sync { .. }));
        assert_eq!(input.kws, &["docker"]);

        input.dispatch().await.unwrap();
    }

    #[apply(test!)]
    #[should_panic(expected = r#"should run: s ["docker", "--proxy=localhost:1234"]"#)]
    async fn extra_flags() {
        let matches = dbg!(Pacaptr::parse_from([
            "pacaptr",
            "-S",
            "--yes",
            "docker",
            "--",
            "--proxy=localhost:1234"
        ]));
        let input = DispatchInput::new(&matches);

        assert!(matches.no_confirm);
        assert!(matches!(input.ops, &Operations::Sync { .. }));
        assert_eq!(input.kws, &["docker"]);
        assert_eq!(input.flags, &["--proxy=localhost:1234"]);

        input.dispatch().await.unwrap();
    }

    #[apply(test!)]
    #[should_panic(expected = r#"should run: si ["docker", "--proxy=localhost:1234"]"#)]
    async fn using() {
        let matches = dbg!(Pacaptr::parse_from([
            "pacaptr",
            "--pm",
            "mockpm",
            "-Si",
            "--yes",
            "docker",
            "--",
            "--proxy=localhost:1234"
        ]));
        let input = DispatchInput::new(&matches);

        assert!(matches.no_confirm);
        assert!(matches!(input.ops, &Operations::Sync { i, .. } if i == 1));
        assert_eq!(input.kws, &["docker"]);
        assert_eq!(input.flags, &["--proxy=localhost:1234"]);

        input.dispatch().await.unwrap();
    }
}
