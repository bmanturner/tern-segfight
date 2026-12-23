use std::process::ExitCode;

use segfight_server::clock::Clock;
use segfight_server::settings::Settings;
use segfight_server::{Server, admin};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args.split_first() {
        Some((&"serve", [])) => serve(),
        Some((&"admin", command)) => admin::run(command, &mut std::io::stdout()),
        _ => Err(format!("the commands are:\n{}", admin::USAGE)),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("segfight-server: {why}");
            ExitCode::FAILURE
        }
    }
}

fn serve() -> Result<(), String> {
    let server = Server::start(Settings::from_env()?, Clock::system())?;
    eprintln!("listening on {}", server.address);
    server.run()
}
