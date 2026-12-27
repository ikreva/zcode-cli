use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const ZCODE_EXE: &str = env!("CARGO_BIN_EXE_zcode");
const ZCODE_ACP_EXE: &str = env!("CARGO_BIN_EXE_zcode-acp");

struct TempDir(PathBuf);

impl TempDir {
    fn new(prefix: &str) -> Self {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock")
            .as_nanos();
        let dir = env::temp_dir().join(format!(
            "zcode-rs-it-{prefix}-{}-{unique}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn find_node() -> Option<PathBuf> {
    let bundled = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("dist")
        .join("ZCode")
        .join("runtime")
        .join("node.exe");
    if bundled.is_file() {
        return Some(bundled);
    }
    let output = Command::new("where.exe").arg("node.exe").output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(PathBuf::from)
        .find(|p| p.is_file())
}

fn setup_fake_portable(root: &Path, cli_js: &str, acp_js: &str) {
    let cli_path = root
        .join("node_modules")
        .join("zcode-app-cli")
        .join("bin")
        .join("zcode.js");
    let acp_path = root
        .join("node_modules")
        .join("zcode-acp-server")
        .join("dist")
        .join("cli.js");
    fs::create_dir_all(cli_path.parent().unwrap()).expect("create cli dir");
    fs::create_dir_all(acp_path.parent().unwrap()).expect("create acp dir");
    fs::write(&cli_path, cli_js).expect("write cli.js");
    fs::write(&acp_path, acp_js).expect("write cli.js");
    fs::copy(ZCODE_EXE, root.join("zcode.exe")).expect("copy zcode.exe");
    fs::copy(ZCODE_ACP_EXE, root.join("zcode-acp.exe")).expect("copy zcode-acp.exe");
}

#[test]
fn missing_runtime_reports_clear_error_including_invalid_zcode_node() {
    let tmp = TempDir::new("missing-node");
    setup_fake_portable(tmp.path(), "", "");

    let output = Command::new(tmp.path().join("zcode.exe"))
        .env("ZCODE_NODE", r"C:\definitely-missing\node.exe")
        .output()
        .expect("spawn zcode.exe");

    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("bundled Node runtime"),
        "unexpected stderr: {stderr}"
    );
    assert!(
        stderr.contains(r"C:\definitely-missing\node.exe"),
        "expected invalid ZCODE_NODE mention in stderr: {stderr}"
    );
}

#[test]
fn zcode_and_zcode_acp_forward_args_envs_unicode_and_exit_code() {
    let Some(node) = find_node() else {
        eprintln!("skipping Node-backed integration test: node.exe not found");
        return;
    };

    // Include spaces and non-ASCII characters in the portable folder path.
    let tmp = TempDir::new("便携 目录 (test)");
    let script = r#"
const payload = {
  argv: process.argv.slice(2),
  ZCODE_NODE: process.env.ZCODE_NODE ?? null,
  ZCODE_BIN: process.env.ZCODE_BIN ?? null,
  ZCODE_ACP_RUNTIME: process.env.ZCODE_ACP_RUNTIME ?? null,
};
process.stdout.write(JSON.stringify(payload) + "\n");
process.exit(Number(process.env.TEST_EXIT_CODE || 0));
"#;
    setup_fake_portable(tmp.path(), script, script);

    // 1. zcode.exe forwards arguments verbatim and propagates exit code 42.
    let quoted_node = format!("\"{}\"", node.display());
    let out = Command::new(tmp.path().join("zcode.exe"))
        .args(["-p", "你好 world", "--flag=a b"])
        .env("ZCODE_NODE", &quoted_node)
        .env("TEST_EXIT_CODE", "42")
        .output()
        .expect("run zcode.exe");
    assert_eq!(out.status.code(), Some(42));
    let json: serde_json::Value =
        serde_json::from_slice(&out.stdout).expect("parse zcode.exe stdout json");
    assert_eq!(json["argv"], serde_json::json!(["-p", "你好 world", "--flag=a b"]));
    assert!(json["ZCODE_NODE"].as_str().unwrap().ends_with("node.exe"));

    // 2. zcode-acp.exe bare invocation routes to `server` and injects ZCODE_BIN + ZCODE_ACP_RUNTIME.
    let out = Command::new(tmp.path().join("zcode-acp.exe"))
        .env("ZCODE_NODE", &node)
        .output()
        .expect("run zcode-acp.exe");
    assert_eq!(out.status.code(), Some(0));
    let json: serde_json::Value =
        serde_json::from_slice(&out.stdout).expect("parse zcode-acp.exe stdout json");
    assert_eq!(json["argv"], serde_json::json!(["server"]));
    assert_eq!(json["ZCODE_ACP_RUNTIME"], "node");
    assert!(
        json["ZCODE_BIN"]
            .as_str()
            .unwrap()
            .ends_with(r"node_modules\zcode-app-cli\bin\zcode.js")
    );

    // 3. zcode-acp.exe routes host flags to `server` and passes subcommands through.
    let out = Command::new(tmp.path().join("zcode-acp.exe"))
        .args(["--backend", "antigravity"])
        .env("ZCODE_NODE", &node)
        .output()
        .expect("run zcode-acp.exe --backend");
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).expect("parse json");
    assert_eq!(
        json["argv"],
        serde_json::json!(["server", "--backend", "antigravity"])
    );

    let out = Command::new(tmp.path().join("zcode-acp.exe"))
        .args(["doctor"])
        .env("ZCODE_NODE", &node)
        .output()
        .expect("run zcode-acp.exe doctor");
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).expect("parse json");
    assert_eq!(json["argv"], serde_json::json!(["doctor"]));
}

#[cfg(windows)]
fn pid_is_alive(pid: u32) -> bool {
    let out = Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"])
        .output();
    match out {
        Ok(output) => {
            let text = String::from_utf8_lossy(&output.stdout);
            text.contains(&format!("\"{pid}\""))
        }
        Err(_) => false,
    }
}

#[cfg(windows)]
fn wait_until(timeout: Duration, mut pred: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if pred() {
            return true;
        }
        thread::sleep(Duration::from_millis(50));
    }
    pred()
}

#[cfg(windows)]
#[test]
fn kill_on_close_job_terminates_grandchild_when_launcher_is_killed() {
    let Some(node) = find_node() else {
        eprintln!("skipping Job Object integration test: node.exe not found");
        return;
    };

    let tmp = TempDir::new("job-kill");
    let pid_file = tmp.path().join("grandchild.pid");
    let script = format!(
        r#"
const {{ spawn }} = require("node:child_process");
const {{ writeFileSync }} = require("node:fs");
const grand = spawn(process.execPath, ["-e", "setInterval(() => {{}}, 1000)"], {{ stdio: "ignore" }});
writeFileSync({}, String(grand.pid));
setInterval(() => {{}}, 1000);
"#,
        serde_json::to_string(&pid_file.to_string_lossy().to_string()).unwrap()
    );
    setup_fake_portable(tmp.path(), &script, "");

    let mut launcher = Command::new(tmp.path().join("zcode.exe"))
        .env("ZCODE_NODE", &node)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn zcode.exe");

    assert!(
        wait_until(Duration::from_secs(10), || pid_file.is_file()),
        "grandchild did not write pid file in time"
    );
    let grandchild_pid: u32 = fs::read_to_string(&pid_file)
        .expect("read pid")
        .trim()
        .parse()
        .expect("parse pid");
    assert!(
        pid_is_alive(grandchild_pid),
        "expected grandchild {grandchild_pid} to be alive"
    );

    // Hard-kill the launcher (TerminateProcess) and verify the Job Object cleans up the grandchild.
    launcher.kill().expect("kill launcher");
    let _ = launcher.wait();

    let dead = wait_until(Duration::from_secs(5), || !pid_is_alive(grandchild_pid));
    if !dead {
        let _ = Command::new("taskkill")
            .args(["/F", "/PID", &grandchild_pid.to_string()])
            .status();
    }
    assert!(
        dead,
        "expected KillOnCloseJob to terminate grandchild {grandchild_pid} when launcher died"
    );
}
