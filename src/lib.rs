//! Shared launcher logic for the portable ZCode folder.
//!
//! Layout expected next to the launcher executables:
//!
//! ```text
//! ZCode\
//!   zcode.exe
//!   zcode-acp.exe
//!   runtime\node.exe
//!   node_modules\zcode-app-cli\bin\zcode.js
//!   node_modules\zcode-acp-server\dist\cli.js
//! ```

use std::env;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const CLI_ENTRY: &[&str] = &["node_modules", "zcode-app-cli", "bin", "zcode.js"];
const ACP_ENTRY: &[&str] = &["node_modules", "zcode-acp-server", "dist", "cli.js"];
const BUNDLED_NODE: &[&str] = &["runtime", "node.exe"];

/// Top-level flags handled directly by `zcode-acp-server`'s `dist/cli.js`
/// without routing through the `server` subcommand.
const ACP_TOP_LEVEL_FLAGS: &[&str] = &["-h", "--help", "--version"];

pub struct Layout {
    pub root: PathBuf,
    pub node: PathBuf,
    pub node_from_env: bool,
    pub invalid_node_env: Option<OsString>,
    pub cli_entry: PathBuf,
    pub acp_entry: PathBuf,
}

pub struct Launch {
    pub node: PathBuf,
    pub node_from_env: bool,
    pub invalid_node_env: Option<OsString>,
    pub entry: PathBuf,
    pub args: Vec<OsString>,
    pub envs: Vec<(OsString, OsString)>,
    /// Bind the child process tree to a kill-on-close Job Object. Disabled when
    /// the ACP bridge or hub may spawn long-lived detached daemons.
    pub kill_tree_on_exit: bool,
}

/// Resolve the portable folder from the running launcher's own location.
/// Canonicalizes the executable path before taking its parent so file symlinks
/// (e.g. a symlink on `PATH` pointing into the portable folder) work properly.
pub fn layout() -> Result<Layout, String> {
    let exe =
        env::current_exe().map_err(|err| format!("cannot determine launcher path: {err}"))?;
    layout_from_exe(exe)
}

fn layout_from_exe(exe: PathBuf) -> Result<Layout, String> {
    let resolved_exe = normalize_path(exe);
    let root = resolved_exe
        .parent()
        .ok_or_else(|| format!("launcher path has no parent: {}", resolved_exe.display()))?;
    Ok(layout_in(root.to_path_buf()))
}

pub fn layout_in(root: PathBuf) -> Layout {
    let override_raw = env::var_os("ZCODE_NODE");
    let cwd = env::current_dir().ok();
    layout_in_with(root, override_raw.as_deref(), cwd.as_deref())
}

fn layout_in_with(root: PathBuf, override_raw: Option<&OsStr>, cwd: Option<&Path>) -> Layout {
    let (node, node_from_env, invalid_node_env) = resolve_node(&root, override_raw, cwd);
    Layout {
        cli_entry: join_parts(&root, CLI_ENTRY),
        acp_entry: join_parts(&root, ACP_ENTRY),
        node,
        node_from_env,
        invalid_node_env,
        root,
    }
}

fn resolve_node(
    root: &Path,
    override_raw: Option<&OsStr>,
    cwd: Option<&Path>,
) -> (PathBuf, bool, Option<OsString>) {
    if let Some(raw) = override_raw
        && let Some(cleaned) = clean_env_path(raw)
    {
        let candidate = PathBuf::from(&cleaned);
        let candidate = if candidate.is_absolute() {
            candidate
        } else if let Some(dir) = cwd {
            dir.join(candidate)
        } else {
            candidate
        };
        let candidate = normalize_path(candidate);
        if candidate.is_file() {
            return (candidate, true, None);
        }
        return (join_parts(root, BUNDLED_NODE), false, Some(cleaned));
    }
    (join_parts(root, BUNDLED_NODE), false, None)
}

/// Trim surrounding ASCII whitespace and a single pair of matching double quotes
/// (common when users run `set ZCODE_NODE="C:\Program Files\nodejs\node.exe"`).
fn clean_env_path(raw: &OsStr) -> Option<OsString> {
    if let Some(text) = raw.to_str() {
        let mut trimmed = text.trim();
        if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
            trimmed = trimmed[1..trimmed.len() - 1].trim();
        }
        (!trimmed.is_empty()).then(|| OsString::from(trimmed))
    } else if raw.is_empty() {
        None
    } else {
        Some(raw.to_os_string())
    }
}

fn join_parts(root: &Path, parts: &[&str]) -> PathBuf {
    let mut path = root.to_path_buf();
    for part in parts {
        path.push(part);
    }
    path
}

/// Canonicalize when possible (`..`, symlinks, junctions), then drop the
/// Windows `\\?\` prefix: Node on Windows does not accept verbatim paths as
/// script arguments.
fn normalize_path(path: PathBuf) -> PathBuf {
    let resolved = path.canonicalize().unwrap_or(path);
    strip_verbatim_prefix(resolved)
}

#[cfg(windows)]
fn strip_verbatim_prefix(path: PathBuf) -> PathBuf {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};

    let wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    const VERBATIM: [u16; 4] = [b'\\' as u16, b'\\' as u16, b'?' as u16, b'\\' as u16];
    if wide.len() < VERBATIM.len() || wide[..VERBATIM.len()] != VERBATIM {
        return path;
    }
    let rest = &wide[VERBATIM.len()..];

    // `\\?\UNC\server\share\...` -> `\\server\share\...`
    if rest.len() >= 4
        && (rest[0] == b'U' as u16 || rest[0] == b'u' as u16)
        && (rest[1] == b'N' as u16 || rest[1] == b'n' as u16)
        && (rest[2] == b'C' as u16 || rest[2] == b'c' as u16)
        && rest[3] == b'\\' as u16
    {
        let mut out: Vec<u16> = Vec::with_capacity(rest.len() - 2);
        out.extend_from_slice(&[b'\\' as u16, b'\\' as u16]);
        out.extend_from_slice(&rest[4..]);
        return PathBuf::from(OsString::from_wide(&out));
    }

    // `\\?\C:\...` or `\\?\C:` -> `C:\...` or `C:`
    // Leave device paths such as `\\?\Volume{...}\...` untouched.
    let is_drive_letter = rest
        .first()
        .is_some_and(|&c| (b'A' as u16..=b'Z' as u16).contains(&c) || (b'a' as u16..=b'z' as u16).contains(&c));
    let is_drive_path = is_drive_letter
        && rest.get(1) == Some(&(b':' as u16))
        && matches!(rest.get(2), None | Some(92 /* '\\' */));
    if is_drive_path {
        return PathBuf::from(OsString::from_wide(rest));
    }

    path
}

#[cfg(not(windows))]
fn strip_verbatim_prefix(path: PathBuf) -> PathBuf {
    path
}

/// Route argv for `zcode-acp.exe`:
/// - Bare invocation (`[]`) runs the stdio `server` subcommand (what ACP hosts expect).
/// - Top-level flags (`-h`, `--help`, `--version`) pass through verbatim.
/// - Other leading flags (e.g. `--backend antigravity`) are routed to `server`.
/// - Any positional subcommand (`doctor`, `agents`, `server`, `serve`, `hub`,
///   `setup`, `quota`, `help`, or future upstream subcommands) passes through
///   verbatim so `dist/cli.js` handles it (and reports errors for typos instead
///   of hanging on stdio).
pub fn acp_args(args: Vec<OsString>) -> Vec<OsString> {
    let route_to_server = match args.first().and_then(|arg| arg.to_str()) {
        None => true,
        Some(first) if ACP_TOP_LEVEL_FLAGS.contains(&first) => false,
        Some(first) => first.starts_with('-'),
    };
    if route_to_server {
        let mut routed = Vec::with_capacity(args.len() + 1);
        routed.push(OsString::from("server"));
        routed.extend(args);
        routed
    } else {
        args
    }
}

/// Whether `zcode-acp.exe` should bind its child process tree to a
/// kill-on-close Job Object for the given (already routed) argv.
///
/// - `hub` spawns detached `serve` bridges, terminals, and self-upgrade
///   successor hubs even when `remote.enabled` is unset, so it must not kill
///   its process tree on exit.
/// - `server` / `serve` spawn a detached long-lived hub daemon when remote
///   access is enabled, so they disable tree kill in that case.
/// - One-shot management commands (`doctor`, `agents`, `quota`, `setup`, ...)
///   never spawn daemons and always benefit from tree cleanup on exit.
pub fn should_kill_tree_on_acp_exit(routed_args: &[OsString]) -> bool {
    should_kill_tree_on_acp_exit_with(routed_args, remote_access_enabled)
}

fn should_kill_tree_on_acp_exit_with(
    routed_args: &[OsString],
    remote_enabled: impl FnOnce() -> bool,
) -> bool {
    match routed_args.first().and_then(|arg| arg.to_str()) {
        Some("hub") => false,
        Some("server" | "serve") => !remote_enabled(),
        _ => true,
    }
}

/// Whether the ACP server's remote-access feature is enabled (`remote.enabled`
/// in `~/.config/zcode-acp/config.json` wins over `ZCODE_ACP_REMOTE`).
pub fn remote_access_enabled() -> bool {
    remote_access_enabled_with(
        zcode_acp_config_path().as_deref(),
        env::var("ZCODE_ACP_REMOTE").ok().as_deref(),
    )
}

fn non_empty_trimmed(value: Option<&OsStr>) -> Option<OsString> {
    let raw = value?;
    if let Some(text) = raw.to_str() {
        let trimmed = text.trim();
        (!trimmed.is_empty()).then(|| OsString::from(trimmed))
    } else if raw.is_empty() {
        None
    } else {
        Some(raw.to_os_string())
    }
}

fn zcode_acp_config_path() -> Option<PathBuf> {
    zcode_acp_config_path_from(
        env::var_os("XDG_CONFIG_HOME").as_deref(),
        env::var_os("USERPROFILE").as_deref(),
        env::var_os("HOMEDRIVE").as_deref(),
        env::var_os("HOMEPATH").as_deref(),
        env::var_os("HOME").as_deref(),
    )
}

fn zcode_acp_config_path_from(
    xdg_config_home: Option<&OsStr>,
    userprofile: Option<&OsStr>,
    homedrive: Option<&OsStr>,
    homepath: Option<&OsStr>,
    home: Option<&OsStr>,
) -> Option<PathBuf> {
    if let Some(xdg) = non_empty_trimmed(xdg_config_home) {
        return Some(PathBuf::from(xdg).join("zcode-acp").join("config.json"));
    }
    let home_dir = non_empty_trimmed(userprofile)
        .map(PathBuf::from)
        .or_else(|| {
            let mut combined = non_empty_trimmed(homedrive)?;
            combined.push(non_empty_trimmed(homepath)?);
            Some(PathBuf::from(combined))
        })
        .or_else(|| non_empty_trimmed(home).map(PathBuf::from))?;
    Some(home_dir.join(".config").join("zcode-acp").join("config.json"))
}

fn remote_access_enabled_with(config_path: Option<&Path>, env_value: Option<&str>) -> bool {
    if let Some(path) = config_path
        && let Ok(text) = fs::read_to_string(path)
        && let Ok(value) = serde_json::from_str::<serde_json::Value>(&text)
        && let Some(enabled) = value
            .get("remote")
            .and_then(|remote| remote.get("enabled"))
            .and_then(|enabled| enabled.as_bool())
    {
        return enabled;
    }
    matches!(
        env_value
            .map(|value| value.trim().to_ascii_lowercase())
            .as_deref(),
        Some("1" | "true" | "yes" | "on")
    )
}

/// Spawn the bundled Node runtime with the given entry, inheriting stdio and
/// waiting for the child. Returns the child's exit code.
pub fn run(launch: Launch) -> Result<i32, String> {
    let node_what = if launch.node_from_env {
        "Node runtime (from ZCODE_NODE)"
    } else {
        "bundled Node runtime (runtime\\node.exe)"
    };
    ensure_file(&launch.node, node_what).map_err(|mut msg| {
        if let Some(invalid) = &launch.invalid_node_env {
            msg.push_str(&format!(
                "\n(ZCODE_NODE was set to {}, which is not an existing file)",
                Path::new(invalid).display()
            ));
        }
        msg
    })?;
    ensure_file(&launch.entry, "JavaScript entry")?;

    let mut command = Command::new(&launch.node);
    command
        .arg(&launch.entry)
        .args(&launch.args)
        .env("ZCODE_NODE", &launch.node)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());
    for (key, value) in &launch.envs {
        command.env(key, value);
    }

    #[cfg(windows)]
    let hide_console = {
        use std::os::windows::process::CommandExt;
        // Hide the console window only when the launcher itself has no console
        // window AND all stdio handles are non-interactive (GUI hosts, scripts
        // with windowsHide, etc.). When the launcher already has a console,
        // Node inherits it without flashing a new window and still receives
        // Ctrl+C even if stdin/stdout are redirected.
        let hide = !win::has_console_window()
            && !std::io::stdin().is_terminal()
            && !std::io::stdout().is_terminal()
            && !std::io::stderr().is_terminal();
        if hide {
            command.creation_flags(win::CREATE_NO_WINDOW);
        }
        hide
    };

    #[cfg(windows)]
    if !hide_console {
        win::ignore_ctrl_c();
    }

    // Create the Job Object before spawn so AssignProcessToJobObject runs
    // immediately after CreateProcess returns with minimal window.
    #[cfg(windows)]
    let job = if launch.kill_tree_on_exit {
        win::KillOnCloseJob::create()
    } else {
        None
    };

    let mut child = command.spawn().map_err(|err| {
        let hint = spawn_error_hint(err.raw_os_error());
        format!("failed to start {}: {err}{hint}", launch.node.display())
    })?;

    #[cfg(windows)]
    let _job = job.filter(|job| job.adopt(&child));

    let status = child
        .wait()
        .map_err(|err| format!("failed to wait for {}: {err}", launch.node.display()))?;
    Ok(status.code().unwrap_or(1))
}

#[cfg(windows)]
fn spawn_error_hint(raw_os_error: Option<i32>) -> &'static str {
    match raw_os_error {
        Some(193 | 216) => {
            " (not a valid node.exe for this Windows architecture, or the file is corrupt)"
        }
        Some(5 | 225 | 226 | 1260) => {
            " (access denied or blocked by antivirus / Windows security policy)"
        }
        Some(206) => " (path is too long; try moving the portable ZCode folder closer to the drive root)",
        _ => "",
    }
}

#[cfg(not(windows))]
fn spawn_error_hint(_raw_os_error: Option<i32>) -> &'static str {
    ""
}

fn ensure_file(path: &Path, what: &str) -> Result<(), String> {
    if path.is_file() {
        Ok(())
    } else {
        Err(format!(
            "cannot find {what} at {}\nthis launcher must stay inside the portable ZCode folder \
             (zcode.exe, zcode-acp.exe, runtime\\node.exe, node_modules\\)",
            path.display()
        ))
    }
}

#[cfg(windows)]
mod win {
    use std::mem::{size_of, zeroed};
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;
    use std::ptr::null;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::Console::{
        CTRL_BREAK_EVENT, CTRL_C_EVENT, GetConsoleWindow, SetConsoleCtrlHandler,
    };
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    };
    pub use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

    pub fn has_console_window() -> bool {
        unsafe { !GetConsoleWindow().is_null() }
    }

    unsafe extern "system" fn ctrl_handler(ctrl_type: u32) -> i32 {
        match ctrl_type {
            CTRL_C_EVENT | CTRL_BREAK_EVENT => 1,
            _ => 0,
        }
    }

    /// Ignore Ctrl+C / Ctrl+Break in the launcher only, so the child sharing
    /// this console handles the signal itself and the launcher can still
    /// propagate its exit code.
    pub fn ignore_ctrl_c() {
        unsafe {
            SetConsoleCtrlHandler(Some(ctrl_handler), 1);
        }
    }

    /// Job object that terminates the launched Node process tree when the
    /// launcher dies (including TerminateProcess on the launcher).
    pub struct KillOnCloseJob(HANDLE);

    impl KillOnCloseJob {
        pub fn create() -> Option<Self> {
            unsafe {
                let handle = CreateJobObjectW(null(), null());
                if handle.is_null() {
                    return None;
                }
                let job = Self(handle);
                let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = zeroed();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let ok = SetInformationJobObject(
                    job.0,
                    JobObjectExtendedLimitInformation,
                    &info as *const _ as *const core::ffi::c_void,
                    size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                );
                (ok != 0).then_some(job)
            }
        }

        pub fn adopt(&self, child: &Child) -> bool {
            unsafe { AssignProcessToJobObject(self.0, child.as_raw_handle() as HANDLE) != 0 }
        }
    }

    impl Drop for KillOnCloseJob {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn args(items: &[&str]) -> Vec<OsString> {
        items.iter().map(OsString::from).collect()
    }

    fn temp_path(name: &str, ext: &str) -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock")
            .as_nanos();
        env::temp_dir().join(format!(
            "zcode-launcher-{name}-{}-{unique}.{ext}",
            std::process::id()
        ))
    }

    fn temp_config(name: &str, content: &str) -> PathBuf {
        let path = temp_path(name, "json");
        fs::write(&path, content).expect("write temp config");
        path
    }

    #[test]
    fn acp_bare_invocation_routes_to_server() {
        assert_eq!(acp_args(args(&[])), args(&["server"]));
    }

    #[test]
    fn acp_host_flags_route_to_server() {
        assert_eq!(
            acp_args(args(&["--backend", "antigravity"])),
            args(&["server", "--backend", "antigravity"])
        );
        assert_eq!(
            acp_args(args(&["--backend=antigravity"])),
            args(&["server", "--backend=antigravity"])
        );
    }

    #[test]
    fn acp_management_and_future_subcommands_pass_through() {
        assert_eq!(acp_args(args(&["doctor"])), args(&["doctor"]));
        assert_eq!(
            acp_args(args(&["setup", "--provider", "zai"])),
            args(&["setup", "--provider", "zai"])
        );
        assert_eq!(acp_args(args(&["-h"])), args(&["-h"]));
        assert_eq!(acp_args(args(&["--help"])), args(&["--help"]));
        assert_eq!(acp_args(args(&["--version"])), args(&["--version"]));
        assert_eq!(acp_args(args(&["hub"])), args(&["hub"]));
        // Unknown or future upstream subcommands must pass through rather than
        // being silently turned into `server <cmd>` and hanging on stdio.
        assert_eq!(acp_args(args(&["future-cmd", "--flag"])), args(&["future-cmd", "--flag"]));
    }

    #[test]
    fn acp_kill_tree_policy_matches_subcommand_and_remote_flag() {
        assert!(!should_kill_tree_on_acp_exit_with(&args(&["hub"]), || false));
        assert!(!should_kill_tree_on_acp_exit_with(&args(&["hub"]), || true));
        assert!(should_kill_tree_on_acp_exit_with(&args(&["server"]), || false));
        assert!(!should_kill_tree_on_acp_exit_with(&args(&["server"]), || true));
        assert!(should_kill_tree_on_acp_exit_with(&args(&["serve"]), || false));
        assert!(!should_kill_tree_on_acp_exit_with(&args(&["serve"]), || true));
        // One-shot commands always clean up their process tree even when remote is enabled.
        assert!(should_kill_tree_on_acp_exit_with(&args(&["agents"]), || true));
        assert!(should_kill_tree_on_acp_exit_with(&args(&["doctor"]), || true));
        assert!(should_kill_tree_on_acp_exit_with(&args(&["quota"]), || true));
    }

    #[test]
    fn layout_entries_use_native_separators() {
        let root = PathBuf::from(r"D:\ZCode");
        let layout = layout_in_with(root.clone(), None, None);
        assert_eq!(
            layout.cli_entry,
            PathBuf::from(r"D:\ZCode\node_modules\zcode-app-cli\bin\zcode.js")
        );
        assert_eq!(
            layout.acp_entry,
            PathBuf::from(r"D:\ZCode\node_modules\zcode-acp-server\dist\cli.js")
        );
        assert_eq!(layout.node, PathBuf::from(r"D:\ZCode\runtime\node.exe"));
        assert!(!layout.node_from_env);
        assert!(layout.invalid_node_env.is_none());
    }

    #[test]
    fn node_override_trims_quotes_and_falls_back_when_missing() {
        let fake_node = temp_path("fake-node", "exe");
        fs::write(&fake_node, b"stub").expect("write fake node");
        let root = PathBuf::from(r"D:\ZCode");

        let quoted = OsString::from(format!("  \"{}\"  ", fake_node.display()));
        let layout = layout_in_with(root.clone(), Some(&quoted), None);
        assert!(layout.node_from_env);
        assert!(layout.invalid_node_env.is_none());
        assert_eq!(layout.node, normalize_path(fake_node.clone()));

        let missing = OsString::from(r"D:\definitely-does-not-exist\node.exe");
        let fallback = layout_in_with(root.clone(), Some(&missing), None);
        assert!(!fallback.node_from_env);
        assert_eq!(fallback.node, PathBuf::from(r"D:\ZCode\runtime\node.exe"));
        assert_eq!(fallback.invalid_node_env, Some(missing));

        let blank = OsString::from("   \"\"  ");
        let blank_layout = layout_in_with(root, Some(&blank), None);
        assert!(!blank_layout.node_from_env);
        assert!(blank_layout.invalid_node_env.is_none());

        let _ = fs::remove_file(fake_node);
    }

    #[test]
    fn config_path_handles_empty_vars_and_homedrive_fallback() {
        assert_eq!(
            zcode_acp_config_path_from(
                Some(OsStr::new("  D:\\cfg  ")),
                Some(OsStr::new(r"C:\Users\alice")),
                None,
                None,
                None,
            ),
            Some(PathBuf::from(r"D:\cfg\zcode-acp\config.json"))
        );
        assert_eq!(
            zcode_acp_config_path_from(
                Some(OsStr::new("   ")),
                Some(OsStr::new("  ")),
                Some(OsStr::new("C:")),
                Some(OsStr::new(r"\Users\alice")),
                Some(OsStr::new(r"C:\fallback")),
            ),
            Some(PathBuf::from(r"C:\Users\alice\.config\zcode-acp\config.json"))
        );
        assert_eq!(
            zcode_acp_config_path_from(
                None,
                Some(OsStr::new("")),
                None,
                None,
                Some(OsStr::new(r"C:\Users\bob")),
            ),
            Some(PathBuf::from(r"C:\Users\bob\.config\zcode-acp\config.json"))
        );
    }

    #[cfg(windows)]
    #[test]
    fn strips_verbatim_prefix_safely() {
        assert_eq!(
            strip_verbatim_prefix(PathBuf::from(r"\\?\D:\Tools\ZCode\runtime\node.exe")),
            PathBuf::from(r"D:\Tools\ZCode\runtime\node.exe")
        );
        assert_eq!(
            strip_verbatim_prefix(PathBuf::from(r"\\?\UNC\server\share\ZCode")),
            PathBuf::from(r"\\server\share\ZCode")
        );
        assert_eq!(
            strip_verbatim_prefix(PathBuf::from(r"\\?\unc\server\share\ZCode")),
            PathBuf::from(r"\\server\share\ZCode")
        );
        assert_eq!(
            strip_verbatim_prefix(PathBuf::from(r"D:\Tools\ZCode")),
            PathBuf::from(r"D:\Tools\ZCode")
        );
        // Device paths must not be corrupted into relative paths.
        assert_eq!(
            strip_verbatim_prefix(PathBuf::from(r"\\?\Volume{01234567-89ab-cdef-0123-456789abcdef}\ZCode")),
            PathBuf::from(r"\\?\Volume{01234567-89ab-cdef-0123-456789abcdef}\ZCode")
        );
    }

    #[test]
    fn remote_config_enabled_wins_over_env() {
        let enabled = temp_config("enabled", r#"{"remote":{"enabled":true}}"#);
        let disabled = temp_config("disabled", r#"{"remote":{"enabled":false}}"#);
        assert!(remote_access_enabled_with(Some(&enabled), Some("0")));
        assert!(!remote_access_enabled_with(Some(&disabled), Some("1")));
        let _ = fs::remove_file(enabled);
        let _ = fs::remove_file(disabled);
    }

    #[test]
    fn remote_env_used_when_config_missing_or_no_flag() {
        let missing = env::temp_dir().join("zcode-launcher-missing-config.json");
        assert!(remote_access_enabled_with(Some(&missing), Some("1")));
        assert!(remote_access_enabled_with(Some(&missing), Some(" TRUE ")));
        assert!(!remote_access_enabled_with(Some(&missing), Some("0")));
        assert!(!remote_access_enabled_with(None, None));
    }
}
