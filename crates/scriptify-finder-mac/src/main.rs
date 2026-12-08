//! The Scriptify app. Opened by the user, it turns the Finder extension on and shows the scripts
//! folder. Started by launchd, it is the agent.

#[cfg(target_os = "macos")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use scriptify_finder::{agent, port};

    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        ["agent"] => port::serve()?,
        // Used by the installer.
        ["enable"] => enable()?,
        // For testing: sends what the extension would.
        ["request", json] => {
            let reply = port::send(&serde_json::from_str(json)?)?;
            println!("{}", serde_json::to_string(&reply)?);
        }
        _ => {
            enable()?;
            agent::runner()?.arg("open-folder").status()?;
        }
    }
    Ok(())
}

/// Turns the extension off and on, which makes Finder load the installed version.
#[cfg(target_os = "macos")]
fn enable() -> std::io::Result<()> {
    use std::{process::Command, thread, time::Duration};

    for election in ["ignore", "use"] {
        Command::new("/usr/bin/pluginkit")
            .args(["-e", election, "-i"])
            .arg("io.github.benstaniford.scriptify.finder")
            .status()?;
        // Finder misses changes made in quick succession.
        thread::sleep(Duration::from_secs(1));
    }
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn main() {}
