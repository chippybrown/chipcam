//! Where things live on each operating system: ChipCAM's own data folder, SolidCraft's plugins
//! folder, and the usual places SolidCraft puts `solidcraft-cli`.
//!
//! Every function takes the system and an environment lookup, so the rules can be tested for all
//! three systems on any one of them. The functions without a system argument use the running one.
//!
//! SolidCraft's own folders are from its documentation: its data folder is
//! `%LOCALAPPDATA%\SolidCraft`, `~/Library/Application Support/SolidCraft` or, on Linux,
//! `$XDG_DATA_HOME/solidcraft` (`~/.local/share/solidcraft` by default), and an installed plugin lives in
//! `<data folder>/plugins/<id>`.

use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    Windows,
    MacOs,
    Linux,
}

impl Os {
    pub fn current() -> Os {
        if cfg!(windows) {
            Os::Windows
        } else if cfg!(target_os = "macos") {
            Os::MacOs
        } else {
            Os::Linux
        }
    }
}

/// Environment lookup: a variable's value if it is set and not empty.
pub type Env<'a> = &'a dyn Fn(&str) -> Option<String>;

pub fn process_env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

fn home(os: Os, env: Env) -> PathBuf {
    let v = if os == Os::Windows { env("USERPROFILE") } else { env("HOME") };
    PathBuf::from(v.unwrap_or_else(|| ".".into()))
}

/// `$XDG_DATA_HOME` when it is set to an absolute path (the XDG rule), else `~/.local/share`.
fn xdg_data(os: Os, env: Env) -> PathBuf {
    match env("XDG_DATA_HOME") {
        // Checked by the leading slash, not Path::is_absolute(), so the Linux rule can be tested on Windows too.
        Some(b) if b.starts_with('/') => PathBuf::from(b),
        _ => home(os, env).join(".local").join("share"),
    }
}

/// ChipCAM's own data folder (tool library, handoff folder): `%LOCALAPPDATA%\ChipCAM` on Windows,
/// `~/Library/Application Support/ChipCAM` on macOS, `$XDG_DATA_HOME/ChipCAM` or
/// `~/.local/share/ChipCAM` on Linux.
pub fn data_dir_for(os: Os, env: Env) -> PathBuf {
    match os {
        Os::Windows => match env("LOCALAPPDATA") {
            Some(b) => PathBuf::from(b).join("ChipCAM"),
            None => home(os, env).join("AppData").join("Local").join("ChipCAM"),
        },
        Os::MacOs => home(os, env).join("Library").join("Application Support").join("ChipCAM"),
        Os::Linux => xdg_data(os, env).join("ChipCAM"),
    }
}

/// The folder SolidCraft's ChipCAM plugin writes its request and design copy into.
pub fn handoff_dir_for(os: Os, env: Env) -> PathBuf {
    data_dir_for(os, env).join("handoff")
}

/// SolidCraft's plugins folder (a plugin is a folder named after its id inside it).
pub fn solidcraft_plugins_dir_for(os: Os, env: Env) -> PathBuf {
    match os {
        Os::Windows => match env("LOCALAPPDATA") {
            Some(b) => PathBuf::from(b).join("SolidCraft").join("plugins"),
            None => home(os, env).join("AppData").join("Local").join("SolidCraft").join("plugins"),
        },
        Os::MacOs => home(os, env).join("Library").join("Application Support").join("SolidCraft").join("plugins"),
        Os::Linux => xdg_data(os, env).join("solidcraft").join("plugins"),
    }
}

pub fn cli_name(os: Os) -> &'static str {
    if os == Os::Windows { "solidcraft-cli.exe" } else { "solidcraft-cli" }
}

/// The usual places `solidcraft-cli` is installed, most likely first. `PATH` is searched before these.
///
/// - Windows: `C:\Program Files\SolidCraft` (all users) or `%LOCALAPPDATA%\Programs\SolidCraft` (just for me).
/// - macOS: inside the app, `/Applications/SolidCraft.app/Contents/MacOS/solidcraft-cli` (also under
///   `~/Applications`), or a symlink to it in `/usr/local/bin` or `/opt/homebrew/bin`.
/// - Linux: `/usr/bin` (the .deb and .rpm), then `/usr/local/bin`, `~/.local/bin` and `/opt/solidcraft/bin` for
///   SolidCraft's separate command-line download.
pub fn cli_guesses_for(os: Os, env: Env) -> Vec<PathBuf> {
    let exe = cli_name(os);
    let mut g: Vec<PathBuf> = vec![];
    match os {
        Os::Windows => {
            for base in ["ProgramFiles", "LOCALAPPDATA"] {
                if let Some(b) = env(base) {
                    let b = PathBuf::from(b);
                    g.push(b.join("SolidCraft").join(exe));
                    g.push(b.join("Programs").join("SolidCraft").join(exe));
                    g.push(b.join("SolidCraft").join("bin").join(exe));
                }
            }
        }
        Os::MacOs => {
            let app = |root: &Path| root.join("SolidCraft.app").join("Contents").join("MacOS").join(exe);
            g.push(app(Path::new("/Applications")));
            g.push(app(&home(os, env).join("Applications")));
            g.push(PathBuf::from("/usr/local/bin").join(exe));
            g.push(PathBuf::from("/opt/homebrew/bin").join(exe));
        }
        Os::Linux => {
            g.push(PathBuf::from("/usr/bin").join(exe));
            g.push(PathBuf::from("/usr/local/bin").join(exe));
            g.push(home(os, env).join(".local").join("bin").join(exe));
            g.push(PathBuf::from("/opt/solidcraft/bin").join(exe));
        }
    }
    g
}

pub fn data_dir() -> PathBuf {
    data_dir_for(Os::current(), &process_env)
}

pub fn handoff_dir() -> PathBuf {
    handoff_dir_for(Os::current(), &process_env)
}

pub fn solidcraft_plugins_dir() -> PathBuf {
    solidcraft_plugins_dir_for(Os::current(), &process_env)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn env_of(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let m: HashMap<String, String> = pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        move |k| m.get(k).cloned().filter(|v| !v.is_empty())
    }

    #[test]
    fn windows_paths_are_unchanged() {
        let local = "C:\\Users\\Sam\\AppData\\Local";
        let e = env_of(&[("LOCALAPPDATA", local), ("USERPROFILE", "C:\\Users\\Sam")]);
        assert_eq!(data_dir_for(Os::Windows, &e), Path::new(local).join("ChipCAM"));
        assert_eq!(handoff_dir_for(Os::Windows, &e), Path::new(local).join("ChipCAM").join("handoff"));
        assert_eq!(solidcraft_plugins_dir_for(Os::Windows, &e), Path::new(local).join("SolidCraft").join("plugins"));
        // Without LOCALAPPDATA it falls back to the profile folder, as before.
        let e2 = env_of(&[("USERPROFILE", "C:\\Users\\Sam")]);
        assert_eq!(data_dir_for(Os::Windows, &e2), Path::new("C:\\Users\\Sam").join("AppData").join("Local").join("ChipCAM"));
        let g = cli_guesses_for(Os::Windows, &env_of(&[("ProgramFiles", "C:\\Program Files")]));
        assert_eq!(g[0], Path::new("C:\\Program Files").join("SolidCraft").join("solidcraft-cli.exe"));
        assert_eq!(g.len(), 3);
    }

    #[test]
    fn mac_paths() {
        let e = env_of(&[("HOME", "/Users/sam"), ("XDG_DATA_HOME", "/ignored")]);
        assert_eq!(data_dir_for(Os::MacOs, &e), PathBuf::from("/Users/sam/Library/Application Support/ChipCAM"));
        assert_eq!(handoff_dir_for(Os::MacOs, &e), PathBuf::from("/Users/sam/Library/Application Support/ChipCAM/handoff"));
        assert_eq!(solidcraft_plugins_dir_for(Os::MacOs, &e), PathBuf::from("/Users/sam/Library/Application Support/SolidCraft/plugins"));
        let g = cli_guesses_for(Os::MacOs, &e);
        assert_eq!(g[0], PathBuf::from("/Applications/SolidCraft.app/Contents/MacOS/solidcraft-cli"));
        assert_eq!(g[1], PathBuf::from("/Users/sam/Applications/SolidCraft.app/Contents/MacOS/solidcraft-cli"));
    }

    #[test]
    fn linux_paths() {
        let e = env_of(&[("HOME", "/home/sam")]);
        assert_eq!(data_dir_for(Os::Linux, &e), PathBuf::from("/home/sam/.local/share/ChipCAM"));
        assert_eq!(solidcraft_plugins_dir_for(Os::Linux, &e), PathBuf::from("/home/sam/.local/share/solidcraft/plugins"));
        let x = env_of(&[("HOME", "/home/sam"), ("XDG_DATA_HOME", "/data/xdg")]);
        assert_eq!(data_dir_for(Os::Linux, &x), PathBuf::from("/data/xdg/ChipCAM"));
        assert_eq!(handoff_dir_for(Os::Linux, &x), PathBuf::from("/data/xdg/ChipCAM/handoff"));
        assert_eq!(solidcraft_plugins_dir_for(Os::Linux, &x), PathBuf::from("/data/xdg/solidcraft/plugins"));
        // An empty or relative XDG_DATA_HOME is ignored, as the XDG rules say.
        for bad in ["", "relative/dir"] {
            let b = env_of(&[("HOME", "/home/sam"), ("XDG_DATA_HOME", bad)]);
            assert_eq!(data_dir_for(Os::Linux, &b), PathBuf::from("/home/sam/.local/share/ChipCAM"));
        }
        let g = cli_guesses_for(Os::Linux, &e);
        assert_eq!(g[0], PathBuf::from("/usr/bin/solidcraft-cli"));
        assert!(g.contains(&PathBuf::from("/home/sam/.local/bin/solidcraft-cli")));
    }
}
