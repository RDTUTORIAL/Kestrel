// SPDX-License-Identifier: GPL-3.0-or-later

use std::process::ExitCode;

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let conn = match zbus::Connection::system().await {
        Ok(c) => c,
        Err(e) => {
            eprintln!("kestrelctl: cannot connect to the system bus: {e}");
            return ExitCode::from(kestrelctl::EXIT_USAGE as u8);
        }
    };
    let code = kestrelctl::run(&args, &conn, &mut std::io::stdout(), &mut std::io::stderr()).await;
    ExitCode::from(code as u8)
}
