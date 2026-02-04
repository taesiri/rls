use clap::Parser;

fn main() {
    let args = rls_core::cli::CliArgs::parse();
    match rls_core::run(args) {
        Ok(code) => std::process::exit(code),
        Err(err) => {
            eprintln!("{err}");
            std::process::exit(2);
        }
    }
}

