use std::process::ExitCode;

use clap::Parser;
use youtube_to_mp4::{binary, cli::Cli, logging, runner, url_file};

fn main() -> ExitCode {
    let args = Cli::parse();
    logging::set_verbose(args.verbose);

    // Without a handler, Ctrl-C would kill us before the temp dir is removed.
    if let Err(err) = ctrlc::set_handler(runner::interrupt) {
        youtube_to_mp4::debug!("Could not install Ctrl-C handler: {err}");
    }

    let code = youtube_to_mp4::run(
        &args,
        &runner::SystemCommandRunner,
        &binary::find_binary,
        &url_file::default_url_file_path(),
    );
    ExitCode::from(if runner::interrupted() { 130 } else { code })
}
