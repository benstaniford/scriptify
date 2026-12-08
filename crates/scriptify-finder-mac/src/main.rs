//! The Scriptify app. Opened by the user, it turns the Finder extension on and shows the scripts
//! folder. Started by launchd, it is the agent.

#[cfg(target_os = "macos")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use scriptify_finder::{agent, port};
    use std::process::Command;

    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        ["agent"] => port::serve()?,
        // For testing: sends what the extension would.
        ["request", json] => {
            let reply = port::send(&serde_json::from_str(json)?)?;
            println!("{}", serde_json::to_string(&reply)?);
        }
        _ => {
            Command::new("/usr/bin/pluginkit")
                .args(["-e", "use", "-i", "io.github.benstaniford.scriptify.finder"])
                .status()?;
            agent::runner()?.arg("open-folder").status()?;
        }
    }
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn main() {}
