//! `zcode.exe` — portable ZCode CLI launcher (TUI / login / headless).

use std::env;
use std::io::{self, Write};
use std::process;

use zcode_launcher::{Launch, layout, run};

fn main() {
    let args = env::args_os().skip(1).collect();
    let result = layout().and_then(|layout| {
        run(Launch {
            node: layout.node,
            node_from_env: layout.node_from_env,
            invalid_node_env: layout.invalid_node_env,
            entry: layout.cli_entry,
            args,
            envs: Vec::new(),
            kill_tree_on_exit: true,
        })
    });
    match result {
        Ok(code) => process::exit(code),
        Err(message) => {
            let _ = writeln!(io::stderr(), "zcode: {message}");
            process::exit(1);
        }
    }
}
