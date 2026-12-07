//! `kcu_pluginctl` - command line front door for the plugin runtime.
//!
//! Examples:
//!   kcu_pluginctl help
//!   kcu_pluginctl list-apis
//!   kcu_pluginctl call-host host.uuid.v5 '{"name":"seed"}'
//!   kcu_pluginctl model invoke model.translate '{"text":"hello"}'
//!   kcu_pluginctl dump
use kcu_core::plugins::cli::run;
use kcu_core::plugins::runtime::PluginRuntime;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut rt = PluginRuntime::new();
    let res = run(&mut rt, &args);
    let line = serde_json::to_string(&res.output)
        .unwrap_or_else(|_| "{\"ok\":false,\"error\":\"serialize\"}".to_string());
    println!("{}", line);
    if !res.ok {
        std::process::exit(2);
    }
}
