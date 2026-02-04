pub mod cli;
mod config;
mod entry;
mod filter;
mod format;
mod output;
mod sort;
mod template;
mod timeparse;
mod util;

use anyhow::Result;
use clap::Parser;
use cli::CliArgs;

pub fn run(args: CliArgs) -> Result<i32> {
    let options = cli::resolve_options(args)?;
    output::run(options)
}

pub fn run_from<I, T>(args: I) -> Result<i32>
where
    I: IntoIterator<Item = T>,
    T: Into<std::ffi::OsString> + Clone,
{
    let cli = CliArgs::parse_from(args);
    run(cli)
}
