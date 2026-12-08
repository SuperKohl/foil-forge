//! Runs the built foil-forge component in Wasmtime with a recording stand-in for SolidCraft:
//! checks that it links against the command-plugin world, that every command it calls is listed
//! in the manifest, and reports fuel and host calls against the manifest's limits.
//!
//! usage: harness <plugin folder> <entry> '<params json>' [--dump]

use serde_json::{json, Value};
use wasmtime::component::{Component, Linker};
use wasmtime::{Config, Engine, Store};

wasmtime::component::bindgen!({ path: "../../src/wit", world: "command-plugin" });

use craft::plugin::types::PluginError;

struct State {
    allowed: Vec<String>,
    calls: Vec<(String, Value)>,
    next_sketch: u64,
    in_sketch: bool,
    /// Curve ids in the open sketch, as the app names them (not as a caller asks).
    curves: Vec<String>,
    next_curve: u64,
    problems: Vec<String>,
}

impl craft::plugin::types::Host for State {}

impl craft::plugin::commands::Host for State {
    fn run(&mut self, command: String, args: String) -> Result<String, PluginError> {
        let args: Value = match serde_json::from_str(&args) {
            Ok(v) => v,
            Err(e) => {
                self.problems.push(format!("{command}: arguments are not JSON: {e}"));
                return Err(PluginError::InvalidInput(craft::plugin::types::FieldFailure { field: "args".into(), reason: e.to_string() }));
            }
        };
        if !self.allowed.contains(&command) {
            self.problems.push(format!("{command} is not listed in runtime.commands"));
        }
        // Light stand-ins for the checks SolidCraft makes on these commands.
        match command.as_str() {
            "sketch.create" => {
                if self.in_sketch {
                    self.problems.push("sketch.create while a sketch is open".into());
                }
                self.in_sketch = true;
                self.curves.clear();
            }
            "sketch.finish" => self.in_sketch = false,
            "sketch.spline.fit_point" => {
                let n = args["points"].as_array().map_or(0, |a| a.len());
                if !(2..=500).contains(&n) {
                    self.problems.push(format!("spline with {n} points (2..500)"));
                }
                if let Some(a) = args["points"].as_array() {
                    for w in a.windows(2) {
                        if w[0] == w[1] {
                            self.problems.push("consecutive spline points are equal".into());
                        }
                    }
                }
                if !self.in_sketch {
                    self.problems.push("spline outside a sketch".into());
                }
            }
            "sketch.line" => {
                if !self.in_sketch {
                    self.problems.push("line outside a sketch".into());
                }
                // Point references must name a point of a curve in this sketch.
                for p in args["points"].as_array().into_iter().flatten() {
                    if let Some(r) = p.as_str() {
                        let ok = r.rsplit_once('.').is_some_and(|(c, role)| {
                            self.curves.iter().any(|k| k == c) && matches!(role, "start" | "end" | "center")
                        });
                        if !ok {
                            self.problems.push(format!("sketch.line: unknown sketch point `{r}`"));
                        }
                    }
                }
            }
            "solid.loft" => {
                let n = args["sections"].as_array().map_or(0, |a| a.len());
                if !(2..=50).contains(&n) {
                    self.problems.push(format!("loft with {n} sections (2..50)"));
                }
            }
            _ => {}
        }
        self.calls.push((command.clone(), args));
        let reply = if command == "sketch.create" {
            self.next_sketch += 1;
            json!({"sketch": self.next_sketch})
        } else if command.starts_with("sketch.spline") || command == "sketch.line" {
            // The app picks curve ids itself; `ids` in the arguments does not name a spline.
            self.next_curve += 1;
            let id = format!("s{}", self.next_curve);
            self.curves.push(id.clone());
            // As the command reference documents: `created: {points, curves, constraints, dimensions}`.
            json!({"created": {"points": [format!("{id}.start"), format!("{id}.end")], "curves": [id], "constraints": [], "dimensions": []}})
        } else {
            json!({"ok": true})
        };
        Ok(reply.to_string())
    }
}

impl craft::plugin::forms::Host for State {
    fn open(&mut self, _entry: String, _params: String) -> Result<(), PluginError> {
        self.problems.push("forms.open called".into());
        Ok(())
    }
}
impl craft::plugin::user_storage::Host for State {
    fn get(&mut self, _k: String) -> Result<Option<String>, PluginError> { Ok(None) }
    fn set(&mut self, _k: String, _v: String) -> Result<(), PluginError> { Ok(()) }
    fn remove(&mut self, _k: String) -> Result<bool, PluginError> { Ok(false) }
    fn list(&mut self) -> Result<Vec<String>, PluginError> { Ok(vec![]) }
}
impl craft::plugin::design_state::Host for State {
    fn get_token(&mut self) -> Result<String, PluginError> { Ok("null".into()) }
}
impl craft::plugin::log::Host for State {
    fn log(&mut self, _level: craft::plugin::log::Level, message: String) { eprintln!("log: {message}"); }
}
impl craft::plugin::control::Host for State {
    fn progress(&mut self, _f: f32, _m: String) {}
    fn cancelled(&mut self) -> bool { false }
}
impl craft::plugin::files::Host for State {
    fn read_file(&mut self, _g: String, _p: String) -> Result<Vec<u8>, PluginError> { Err(PluginError::Cancelled) }
    fn write_file(&mut self, _g: String, _p: String, _d: Vec<u8>) -> Result<(), PluginError> { Err(PluginError::Cancelled) }
}
impl craft::plugin::clock::Host for State {
    fn now(&mut self) -> u64 { 0 }
}
impl craft::plugin::storage::Host for State {
    fn put_blob(&mut self, _n: String, _d: Vec<u8>, _c: bool, _a: bool) -> Result<u64, PluginError> { Err(PluginError::Cancelled) }
    fn get_blob(&mut self, _p: Option<String>, _n: String, _o: u64, _l: u32) -> Result<Vec<u8>, PluginError> { Ok(vec![]) }
    fn get_document(&mut self, _p: Option<String>, _o: u64, _l: u32) -> Result<Vec<u8>, PluginError> { Ok(vec![]) }
}

fn main() -> wasmtime::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    if a.len() < 4 {
        eprintln!("usage: harness <plugin folder> <entry> '<params json>' [--dump]");
        std::process::exit(2);
    }
    let folder = std::path::Path::new(&a[1]);
    let manifest: Value = serde_json::from_slice(&std::fs::read(folder.join("plugin.json"))?)?;
    let rt = &manifest["runtime"];
    let allowed: Vec<String> = rt["commands"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
    let fuel_limit = rt["limits"]["fuel"].as_u64().unwrap_or(10_000_000);
    let host_call_limit = rt["limits"]["host_calls"].as_u64().unwrap_or(256);
    let module = folder.join(rt["module"].as_str().unwrap());

    let mut config = Config::new();
    config.wasm_component_model(true);
    config.consume_fuel(true);
    let engine = Engine::new(&config)?;
    let component = Component::from_file(&engine, &module)?;
    let mut linker = Linker::<State>::new(&engine);
    CommandPlugin::add_to_linker(&mut linker, |s: &mut State| s)?;
    let mut store = Store::new(&engine, State { allowed, calls: vec![], next_sketch: 0, in_sketch: false, curves: vec![], next_curve: 0, problems: vec![] });
    store.set_fuel(fuel_limit)?;
    let started = std::time::Instant::now();
    let plugin = CommandPlugin::instantiate(&mut store, &component, &linker)?;
    let result = plugin.craft_plugin_entry().call_execute(&mut store, &a[2], &a[3])?;
    let elapsed = started.elapsed();
    let used = fuel_limit - store.get_fuel()?;
    let st = store.data();

    let mut counts = std::collections::BTreeMap::new();
    for (c, _) in &st.calls {
        *counts.entry(c.as_str()).or_insert(0) += 1;
    }
    println!("entry {}: {} host calls {:?}", a[2], st.calls.len(), counts);
    println!("fuel {used} of {fuel_limit} ({:.1} %), {:.0} ms in this harness", used as f64 * 100.0 / fuel_limit as f64, elapsed.as_secs_f64() * 1000.0);
    let mut problems = st.problems.clone();
    if st.calls.len() as u64 > host_call_limit {
        problems.push(format!("{} host calls exceed the limit {host_call_limit}", st.calls.len()));
    }
    if st.in_sketch {
        problems.push("a sketch was left open".into());
    }
    match result {
        Ok(json_text) => {
            let v: Value = serde_json::from_str(&json_text)?;
            let mut shown = v.clone();
            if let Some(o) = shown.as_object_mut() {
                o.remove("stations");
                o.remove("inviscid_polar");
                o.remove("fluid");
            }
            println!("result: {shown}");
        }
        Err(e) => println!("plugin error: {e:?}"),
    }
    if a.iter().any(|x| x == "--dump") {
        for (c, args) in &st.calls {
            let s = args.to_string();
            println!("  {c} {}", if s.len() > 300 { format!("{}…", &s[..300]) } else { s });
        }
    }
    if problems.is_empty() {
        println!("checks: ok");
    } else {
        for p in &problems {
            println!("PROBLEM: {p}");
        }
        std::process::exit(1);
    }
    Ok(())
}
