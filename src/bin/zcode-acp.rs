//! `zcode-acp.exe` — portable ZCode ACP server launcher.
//!
//! Bare invocation and host flags (e.g. `--backend antigravity`) run the stdio
//! `server` subcommand; explicit subcommands (`doctor`, `agents`, `quota`,
//! `setup`, `hub`, ...) pass through unchanged.

use std::env;
use std::ffi::OsString;
use std::io::{self, Write};
use std::process;

use zcode_launcher::{Launch, acp_args, layout, run, should_kill_tree_on_acp_exit};

fn main() {
    let args = acp_args(env::args_os().skip(1).collect());
    let kill_tree_on_exit = should_kill_tree_on_acp_exit(&args);
    let result = layout().and_then(|layout| {
        let envs = vec![
            (
                OsString::from("ZCODE_BIN"),
                layout.cli_entry.clone().into_os_string(),
            ),
            (OsString::from("ZCODE_ACP_RUNTIME"), OsString::from("node")),
        ];
        run(Launch {
            node: layout.node,
            node_from_env: layout.node_from_env,
            invalid_node_env: layout.invalid_node_env,
            entry: layout.acp_entry,
            args,
            envs,
            kill_tree_on_exit,
        })
    });
    match result {
        Ok(code) => process::exit(code),
        Err(message) => {
            let _ = writeln!(io::stderr(), "zcode-acp: {message}");
            process::exit(1);
        }
    }
}
