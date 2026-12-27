// Portable smoke test: spawns a zcode-acp.exe from a neutral directory and
// performs only the ACP `initialize` handshake (no session, no credentials needed).
//
// Usage: node verify-portable.mjs [path\to\zcode-acp.exe]
// Defaults to dist\ZCode\zcode-acp.exe next to this script.
import { existsSync } from "node:fs";
import { spawn } from "node:child_process";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { tmpdir } from "node:os";

const root = dirname(fileURLToPath(import.meta.url));
const launcher = process.argv[2]
  ? resolve(process.argv[2])
  : join(root, "dist", "ZCode", "zcode-acp.exe");

if (!existsSync(launcher)) {
  console.error(`FAIL: launcher not found: ${launcher}`);
  process.exit(1);
}

const child = spawn(launcher, [], {
  cwd: tmpdir(),
  stdio: ["pipe", "pipe", "pipe"],
  windowsHide: true,
});

let stdout = "";
let stderr = "";
let settled = false;
let exited = false;

function finish(code, message) {
  if (settled) return;
  settled = true;
  clearTimeout(timer);
  if (message) (code === 0 ? console.log : console.error)(message);
  if (code !== 0 && stderr.trim()) console.error(stderr.trim());
  try { child.stdin.end(); } catch {}
  if (exited) {
    process.exit(code);
  }
  const killTimer = setTimeout(() => {
    try { child.kill(); } catch {}
    process.exit(code);
  }, 1500);
  killTimer.unref();
  child.once("exit", () => {
    clearTimeout(killTimer);
    process.exit(code);
  });
}

const timer = setTimeout(() => finish(1, "FAIL: timed out waiting for ACP initialize response"), 30000);

child.stdin.on("error", () => {
  // Ignore EPIPE when the child exits before stdin write finishes; handled by `exit`.
});
child.on("error", (error) => finish(1, `FAIL: could not spawn ${launcher}: ${error.message}`));
child.on("exit", (code, signal) => {
  exited = true;
  if (!settled) {
    const why = signal ? `signal ${signal}` : `exit code ${code}`;
    finish(1, `FAIL: ${launcher} exited prematurely (${why}) before ACP initialize response`);
  }
});
child.stderr.setEncoding("utf8");
child.stderr.on("data", (chunk) => { stderr += chunk; });
child.stdout.setEncoding("utf8");
child.stdout.on("data", (chunk) => {
  stdout += chunk;
  let newline;
  while ((newline = stdout.indexOf("\n")) >= 0) {
    const line = stdout.slice(0, newline).trim();
    stdout = stdout.slice(newline + 1);
    if (!line) continue;
    let message;
    try { message = JSON.parse(line); } catch { continue; }
    if (message.id !== 1) continue;
    if (message.error) {
      finish(1, `FAIL: initialize returned error: ${JSON.stringify(message.error)}`);
      return;
    }
    const info = message.result?.agentInfo ?? {};
    const protocol = message.result?.protocolVersion;
    if (protocol !== 1) {
      finish(1, `FAIL: unexpected protocolVersion ${protocol}`);
      return;
    }
    finish(0, `OK: ${info.title || info.name} ${info.version || ""} (ACP v${protocol}) via ${launcher}`);
  }
});

child.stdin.write(JSON.stringify({
  jsonrpc: "2.0",
  id: 1,
  method: "initialize",
  params: {
    protocolVersion: 1,
    clientCapabilities: { fs: { readTextFile: false, writeTextFile: false }, terminal: false },
    clientInfo: { name: "verify-portable", version: "1.0.0" },
  },
}) + "\n");
