fn main() {
    let mut args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    if args.len() > 1 {
        args.insert(1, std::ffi::OsString::from("--mode=classic"));
        args.insert(2, std::ffi::OsString::from("--compat-mode=gnu"));
    } else {
        args.push(std::ffi::OsString::from("--mode=classic"));
        args.push(std::ffi::OsString::from("--compat-mode=gnu"));
    }
    match rls_core::run_from(args) {
        Ok(code) => std::process::exit(code),
        Err(err) => {
            eprintln!("{err}");
            std::process::exit(2);
        }
    }
}

