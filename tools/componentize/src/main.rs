// Wraps a core wasm module (built with wit-bindgen) as a WebAssembly component,
// like `wasm-tools component new`, and validates the result.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() != 3 { eprintln!("usage: componentize <in.wasm> <out.wasm>"); std::process::exit(2); }
    let module = std::fs::read(&a[1]).expect("read input");
    let comp = wit_component::ComponentEncoder::default()
        .module(&module).expect("module")
        .validate(true)
        .encode().expect("encode");
    wasmparser::Validator::new_with_features(wasmparser::WasmFeatures::all())
        .validate_all(&comp).expect("validate");
    std::fs::write(&a[2], &comp).expect("write");
    println!("component written: {} ({} bytes)", a[2], comp.len());
}
