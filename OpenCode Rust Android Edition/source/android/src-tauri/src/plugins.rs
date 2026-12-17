//! Pure, opt-in WebAssembly tools. No WASI imports or project handles.
use crate::files;
use anyhow::{Context, Result, ensure};
use opencode_ai::Tool;
use serde_json::{Value, json};
use std::{fs, path::Path};
use wasmi::{Config, Engine, Linker, Module, Store, StoreLimitsBuilder};

fn valid(id: &str) -> bool {
    !id.is_empty() && id.len() <= 50 && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

pub fn declarations(root: &Path, tools: &mut Vec<Tool>) -> Result<()> {
    let dir = files::resolve(root, ".opencode/plugins")?;
    if !dir.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(dir)?.flatten().take(64) {
        let file = entry.file_name();
        let Some(name) = file
            .to_str()
            .and_then(|s| s.strip_suffix(".wasm"))
            .filter(|n| valid(n))
        else {
            continue;
        };
        if !entry.file_type()?.is_file() {
            continue;
        }
        let description = files::read(root, &format!(".opencode/plugins/{name}.txt"))
            .unwrap_or_else(|_| format!("Local WebAssembly tool {name}"));
        tools.push(Tool::raw(format!("wasm_{name}"),description.chars().take(300).collect::<String>(),json!({"type":"object","properties":{"text":{"type":"string"}},"required":["text"],"additionalProperties":false})));
    }
    Ok(())
}

pub fn call(root: &Path, id: &str, args: &Value) -> Result<String> {
    ensure!(valid(id), "Invalid extension name");
    let path = files::resolve(root, &format!(".opencode/plugins/{id}.wasm"))?;
    ensure!(
        path.is_file() && path.metadata()?.len() <= files::MAX,
        "Invalid extension size"
    );
    let text = args["text"].as_str().context("Expected text input")?;
    ensure!(text.len() <= 65536, "Input exceeds 64 KiB");
    let mut config = Config::default();
    config.consume_fuel(true);
    let engine = Engine::new(&config);
    let module = Module::new(&engine, fs::read(path)?)?;
    let limits = StoreLimitsBuilder::new()
        .memory_size(8 * 1024 * 1024)
        .memories(1)
        .tables(1)
        .table_elements(4096)
        .build();
    let mut store = Store::new(&engine, limits);
    store.limiter(|s| s);
    store.set_fuel(2_000_000)?;
    let instance = Linker::new(&engine).instantiate_and_start(&mut store, &module)?;
    let memory = instance
        .get_memory(&store, "memory")
        .context("No exported memory")?;
    memory.write(&mut store, 0, text.as_bytes())?;
    let length = instance
        .get_typed_func::<i32, i32>(&store, "run")?
        .call(&mut store, text.len() as i32)?;
    ensure!((0..=65536).contains(&length), "Invalid output size");
    let mut result = vec![0; length as usize];
    memory.read(&store, 0, &mut result)?;
    Ok(String::from_utf8(result)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn isolated_tool() -> Result<()> {
        // (module (memory (export "memory") 1) (func (export "run") (param i32) (result i32) local.get 0))
        let binary=b"\0asm\x01\0\0\0\x01\x06\x01\x60\x01\x7f\x01\x7f\x03\x02\x01\0\x05\x03\x01\0\x01\x07\x10\x02\x06memory\x02\0\x03run\0\0\x0a\x06\x01\x04\0\x20\0\x0b";
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        fs::create_dir_all(root.join(".opencode/plugins"))?;
        fs::write(root.join(".opencode/plugins/echo.wasm"), binary)?;
        assert_eq!(call(root, "echo", &json!({"text":"тест"}))?, "тест");
        assert!(call(root, "../echo", &json!({"text":"a"})).is_err());
        Ok(())
    }
}
