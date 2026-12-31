//! Opens the Studio in the browser, and keeps it open until the program is stopped.

use std::io;
use std::net::IpAddr;
use std::process::{Command, ExitCode, Stdio};

use aratu_db_studio::{PORT, Reach, Studio};

const HELP: &str = "\
Shows the database of an app in the browser, while you develop the app.

    aratu-db-studio [--phone] [--no-browser]

    --phone         lets an app on a phone in your network connect too
    --no-browser    does not open the browser
    --version       tells the version

The app needs the feature `studio` of aratu-db. It connects by itself, before or after this program starts.";

struct Options {
    reach: Reach,
    opens_browser: bool,
}

fn main() -> ExitCode {
    let mut options = Options {
        reach: Reach::ThisComputer,
        opens_browser: true,
    };
    for argument in std::env::args().skip(1) {
        match argument.as_str() {
            "--phone" => options.reach = Reach::Network,
            "--no-browser" => options.opens_browser = false,
            "--version" => {
                println!("aratu-db-studio {}", env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            "--help" | "-h" => {
                println!("{HELP}");
                return ExitCode::SUCCESS;
            }
            unknown => {
                eprintln!("there is no `{unknown}`\n\n{HELP}");
                return ExitCode::from(2);
            }
        }
    }
    match open(&options) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("the Studio cannot open: {error}");
            ExitCode::FAILURE
        }
    }
}

fn open(options: &Options) -> io::Result<()> {
    let studio = Studio::open(PORT, options.reach)?;
    let page = format!("http://localhost:{PORT}");
    println!("The Studio is at {page}. Ctrl+C stops it.");
    if options.reach == Reach::Network {
        println!("{}", for_a_phone(studio.address()));
    }
    if options.opens_browser {
        show(&page);
    }
    studio.serve();
    Ok(())
}

fn for_a_phone(address: Option<IpAddr>) -> String {
    match address {
        Some(address) => format!("For a phone: ARATU_DB_STUDIO={address} aratu run ios"),
        None => "This computer is in no network that a phone could use.".to_owned(),
    }
}

fn show(page: &str) {
    let mut browser = if cfg!(target_os = "windows") {
        Command::new("explorer")
    } else if cfg!(target_os = "macos") {
        Command::new("open")
    } else {
        Command::new("xdg-open")
    };
    let browser = browser
        .arg(page)
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if browser.spawn().is_err() {
        println!("Open that address in a browser.");
    }
}
