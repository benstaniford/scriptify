//! What the Finder extension and the agent say to each other.
//!
//! The extension is sandboxed, so can neither read the scripts nor run them. It asks the agent,
//! which launchd starts on demand, over a Mach port.
#![cfg(target_os = "macos")]

pub mod agent;
pub mod port;

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Request {
    /// The only request with anything in its reply.
    List,
    Run {
        script: String,
        paths: Vec<String>,
        background: bool,
    },
    OpenFolder,
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
pub enum MenuEntry {
    Folder {
        title: String,
        entries: Vec<MenuEntry>,
    },
    Script(MenuScript),
}

#[derive(Serialize, Deserialize)]
pub struct MenuScript {
    pub title: String,
    pub tooltip: Option<String>,
    pub path: String,
}

pub type Reply = Vec<MenuEntry>;
