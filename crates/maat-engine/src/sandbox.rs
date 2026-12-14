use std::ffi::OsString;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use maat_policy::{Isolation, PluginSpec};

pub const UNAVAILABLE_MARKER: &str = "maat-sandbox: unavailable:";
const MACOS_LAUNCHER: &str = "/usr/bin/sandbox-exec";
/// Mach services a confined command-line tool may look up: logging, change
/// notifications and user and group lookups. Every other service, including
/// the keychain, the pasteboard, preferences and launchd, is denied.
const MACOS_SERVICES: &[&str] = &[
    "com.apple.system.logger",
    "com.apple.logd",
    "com.apple.diagnosticd",
    "com.apple.system.notification_center",
    "com.apple.system.opendirectoryd.libinfo",
    "com.apple.system.DirectoryService.libinfo_v1",
];
/// Added when the plugin may use the network: name resolution and
/// certificate evaluation.
const MACOS_NETWORK_SERVICES: &[&str] = &[
    "com.apple.dnssd.service",
    "com.apple.SystemConfiguration.DNSConfiguration",
    "com.apple.SystemConfiguration.configd",
    "com.apple.trustd",
    "com.apple.trustd.agent",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    MacOs,
    Linux,
    Windows,
    Other,
}

pub const fn platform() -> Platform {
    if cfg!(target_os = "macos") {
        Platform::MacOs
    } else if cfg!(target_os = "linux") {
        Platform::Linux
    } else if cfg!(windows) {
        Platform::Windows
    } else {
        Platform::Other
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Confinement {
    pub read: Vec<PathBuf>,
    pub write: Vec<PathBuf>,
    pub network: bool,
    pub hidden: Vec<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Launch {
    Direct {
        assumption: Option<String>,
    },
    Wrapped {
        program: PathBuf,
        args: Vec<OsString>,
    },
    Unavailable(String),
}

fn real(path: PathBuf) -> PathBuf {
    std::fs::canonicalize(&path).unwrap_or(path)
}

pub fn expand(root: &Path, home: Option<&Path>, path: &str) -> PathBuf {
    let raw = match (path.strip_prefix("~/"), home) {
        (Some(rest), Some(home)) => home.join(rest),
        (Some(_) | None, _) if Path::new(path).is_absolute() => PathBuf::from(path),
        (Some(_) | None, _) => root.join(path),
    };
    real(raw)
}

pub fn confinement(
    spec: &PluginSpec,
    root: &Path,
    exe: Option<&Path>,
    tmp: &Path,
    home: Option<&Path>,
) -> Confinement {
    let mut read = vec![real(root.to_path_buf())];
    read.extend(exe.map(|e| real(e.to_path_buf())));
    read.extend(spec.read.iter().map(|p| expand(root, home, p)));
    let mut write = vec![real(tmp.to_path_buf())];
    write.extend(spec.write.iter().map(|p| expand(root, home, p)));
    let mut hidden = vec![PathBuf::from("/Users"), PathBuf::from("/Volumes")];
    hidden.extend(home.map(|h| real(h.to_path_buf())));
    Confinement {
        read,
        write,
        network: spec.network,
        hidden,
    }
}

fn quote(path: &Path) -> String {
    let text = path.to_string_lossy();
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

fn subpaths(paths: &[PathBuf]) -> String {
    paths.iter().fold(String::new(), |mut out, p| {
        let _ = write!(out, " (subpath {})", quote(p));
        out
    })
}

pub fn macos_profile(c: &Confinement) -> String {
    let mut profile = String::from("(version 1)\n(allow default)\n");
    if !c.network {
        profile.push_str("(deny network*)\n");
    }
    profile.push_str("(deny file-write*)\n");
    let _ = writeln!(
        profile,
        "(allow file-write* (literal \"/dev/null\") (literal \"/dev/zero\") (literal \"/dev/dtracehelper\"){})",
        subpaths(&c.write)
    );
    let _ = writeln!(profile, "(deny file-read*{})", subpaths(&c.hidden));
    let readable: Vec<PathBuf> = c.read.iter().chain(&c.write).cloned().collect();
    let _ = writeln!(profile, "(allow file-read*{})", subpaths(&readable));
    profile.push_str("(deny mach-lookup)\n(allow mach-lookup");
    let services = MACOS_SERVICES.iter().chain(if c.network {
        MACOS_NETWORK_SERVICES
    } else {
        &[]
    });
    for service in services {
        let _ = write!(profile, " (global-name \"{service}\")");
    }
    profile.push_str(")\n");
    profile.push_str(
        "(deny mach-register)\n\
         (deny ipc-posix-shm-write*)\n\
         (deny ipc-posix-shm-read* (require-not (ipc-posix-name \"apple.shm.notification_center\")))\n\
         (deny ipc-sysv*)\n\
         (deny appleevent-send)\n\
         (deny distributed-notification-post)\n\
         (deny signal (require-not (target same-sandbox)))\n\
         (deny process-info*)\n\
         (allow process-info* (target self))\n",
    );
    profile
}

fn exec_args(c: &Confinement, required: bool, program: &Path, args: &[String]) -> Vec<OsString> {
    let mut out: Vec<OsString> = vec!["sandbox".into(), "exec".into()];
    for p in &c.read {
        out.push("--read".into());
        out.push(p.into());
    }
    for p in &c.write {
        out.push("--write".into());
        out.push(p.into());
    }
    if c.network {
        out.push("--network".into());
    }
    if required {
        out.push("--required".into());
    }
    out.push("--".into());
    out.push(program.into());
    out.extend(args.iter().map(OsString::from));
    out
}

pub fn launch(
    platform: Platform,
    isolation: Isolation,
    c: &Confinement,
    program: &Path,
    args: &[String],
    maat_exe: Option<&Path>,
) -> Launch {
    let required = match isolation {
        Isolation::None => {
            return Launch::Direct {
                assumption: Some("the plugin ran without isolation, as its policy allows".into()),
            };
        }
        Isolation::Sandbox => true,
        Isolation::SandboxIfAvailable => false,
    };
    let unavailable = |reason: String| {
        if required {
            Launch::Unavailable(format!(
                "plugin isolation is required but {reason}; set `isolation` in the plugin's policy to accept running without it"
            ))
        } else {
            Launch::Direct {
                assumption: Some(format!("the plugin ran without isolation: {reason}")),
            }
        }
    };
    match platform {
        Platform::MacOs if Path::new(MACOS_LAUNCHER).exists() => {
            let mut wrapped: Vec<OsString> =
                vec!["-p".into(), macos_profile(c).into(), program.into()];
            wrapped.extend(args.iter().map(OsString::from));
            Launch::Wrapped {
                program: MACOS_LAUNCHER.into(),
                args: wrapped,
            }
        }
        Platform::MacOs => unavailable(format!("{MACOS_LAUNCHER} is missing")),
        Platform::Linux | Platform::Windows => match maat_exe {
            Some(exe) => Launch::Wrapped {
                program: exe.to_path_buf(),
                args: exec_args(c, required, program, args),
            },
            None => unavailable("the maat executable that applies the sandbox is unknown".into()),
        },
        Platform::Other => unavailable("this platform has no supported sandbox".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn confined(network: bool) -> Confinement {
        Confinement {
            read: vec!["/repo".into(), "/bin/maat".into()],
            write: vec!["/tmp/maat-plugin-1".into()],
            network,
            hidden: vec!["/Users".into(), "/Volumes".into(), "/home/me".into()],
        }
    }

    #[test]
    fn the_macos_profile_hides_home_and_denies_writes_and_network() {
        let profile = macos_profile(&confined(false));
        let order = [
            "(allow default)",
            "(deny network*)",
            "(deny file-write*)",
            "(subpath \"/tmp/maat-plugin-1\")",
            "(deny file-read* (subpath \"/Users\") (subpath \"/Volumes\") (subpath \"/home/me\"))",
            "(allow file-read* (subpath \"/repo\") (subpath \"/bin/maat\") (subpath \"/tmp/maat-plugin-1\"))",
            "(deny mach-lookup)",
            "(allow mach-lookup (global-name \"com.apple.system.logger\")",
            "(deny mach-register)",
            "(deny ipc-sysv*)",
            "(deny appleevent-send)",
            "(deny signal (require-not (target same-sandbox)))",
            "(deny process-info*)",
            "(allow process-info* (target self))",
        ];
        let mut at = 0;
        for part in order {
            let found = profile[at..]
                .find(part)
                .unwrap_or_else(|| panic!("{part} missing or out of order in {profile}"));
            at += found + part.len();
        }
        assert!(!profile.contains("com.apple.SecurityServer"));
        assert!(!profile.contains("com.apple.trustd"));
        let networked = macos_profile(&confined(true));
        assert!(!networked.contains("(deny network*)"));
        assert!(networked.contains("(global-name \"com.apple.trustd\")"));
    }

    #[test]
    fn profile_paths_are_quoted() {
        let mut c = confined(false);
        c.read = vec![PathBuf::from("/a \"b\"\\c")];
        assert!(macos_profile(&c).contains("(subpath \"/a \\\"b\\\"\\\\c\")"));
    }

    fn args(launch: &Launch) -> Vec<String> {
        match launch {
            Launch::Wrapped { args, .. } => args
                .iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect(),
            Launch::Direct { .. } | Launch::Unavailable(_) => Vec::new(),
        }
    }

    #[test]
    fn each_platform_isolates_or_refuses() {
        let c = confined(false);
        let exe = Path::new("/bin/maat");
        let program = Path::new("sh");
        let plugin_args = ["probe.sh".to_owned()];
        let linux = launch(
            Platform::Linux,
            Isolation::Sandbox,
            &c,
            program,
            &plugin_args,
            Some(exe),
        );
        assert!(matches!(&linux, Launch::Wrapped { program, .. } if program == exe));
        let linux_args = args(&linux);
        assert_eq!(&linux_args[..4], ["sandbox", "exec", "--read", "/repo"]);
        assert!(linux_args.contains(&"--required".to_owned()));
        assert!(!linux_args.contains(&"--network".to_owned()));
        assert_eq!(
            &linux_args[linux_args.len() - 3..],
            ["--", "sh", "probe.sh"]
        );
        let optional = args(&launch(
            Platform::Linux,
            Isolation::SandboxIfAvailable,
            &confined(true),
            program,
            &plugin_args,
            Some(exe),
        ));
        assert!(!optional.contains(&"--required".to_owned()));
        assert!(optional.contains(&"--network".to_owned()));
        assert!(matches!(
            launch(
                Platform::Linux,
                Isolation::Sandbox,
                &c,
                program,
                &plugin_args,
                None
            ),
            Launch::Unavailable(_)
        ));
        let windows = launch(
            Platform::Windows,
            Isolation::Sandbox,
            &c,
            program,
            &plugin_args,
            Some(exe),
        );
        assert!(matches!(&windows, Launch::Wrapped { program, .. } if program == exe));
        assert_eq!(args(&windows), linux_args);
        assert!(matches!(
            launch(Platform::Other, Isolation::Sandbox, &c, program, &plugin_args, Some(exe)),
            Launch::Unavailable(m) if m.contains("isolation is required")
        ));
        assert!(matches!(
            launch(Platform::Other, Isolation::SandboxIfAvailable, &c, program, &plugin_args, Some(exe)),
            Launch::Direct { assumption: Some(a) } if a.contains("without isolation")
        ));
        assert!(matches!(
            launch(Platform::Linux, Isolation::None, &c, program, &plugin_args, Some(exe)),
            Launch::Direct { assumption: Some(a) } if a.contains("as its policy allows")
        ));
        if Path::new(MACOS_LAUNCHER).exists() {
            let mac = launch(
                Platform::MacOs,
                Isolation::Sandbox,
                &c,
                program,
                &plugin_args,
                Some(exe),
            );
            let mac_args = args(&mac);
            assert_eq!(mac_args[0], "-p");
            assert_eq!(&mac_args[2..], ["sh", "probe.sh"]);
        }
    }

    #[test]
    fn paths_expand_from_home_and_repository() {
        let root = Path::new("/nonexistent-root");
        let home = Path::new("/nonexistent-home");
        assert_eq!(expand(root, Some(home), "~/.cache"), home.join(".cache"));
        assert_eq!(expand(root, Some(home), "target"), root.join("target"));
        assert_eq!(expand(root, Some(home), "/opt/x"), PathBuf::from("/opt/x"));
        assert_eq!(expand(root, None, "~/x"), root.join("~/x"));
        let spec = PluginSpec {
            command: vec!["x".into()],
            timeout_ms: None,
            env: vec![],
            isolation: Isolation::Sandbox,
            read: vec!["~/.config/tool".into()],
            write: vec!["out".into()],
            network: true,
        };
        let c = confinement(
            &spec,
            root,
            Some(Path::new("/nonexistent-exe")),
            Path::new("/nonexistent-tmp"),
            Some(home),
        );
        assert_eq!(
            c.read,
            [
                root.to_path_buf(),
                PathBuf::from("/nonexistent-exe"),
                home.join(".config/tool")
            ]
        );
        assert_eq!(
            c.write,
            [PathBuf::from("/nonexistent-tmp"), root.join("out")]
        );
        assert!(c.network);
        assert!(c.hidden.contains(&home.to_path_buf()));
    }
}
