//! Põe os arquivos da Oficina dentro do instalador. Eles vêm da pasta que o
//! `scripts/build-windows.sh` monta (`build/Oficina-Windows`), ou de
//! `OFICINA_PAYLOAD`. Sem a pasta o instalador compila vazio (para os testes)
//! e só avisa que não tem o que instalar.
use std::{env, fs, path::PathBuf};

const FILES: [&str; 3] = ["Oficina.exe", "oficinad.exe", "WebView2Loader.dll"];

fn main() {
    println!("cargo:rerun-if-env-changed=OFICINA_PAYLOAD");
    println!("cargo:rerun-if-env-changed=OFICINA_BUILD");
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let dir = env::var_os("OFICINA_PAYLOAD").map(PathBuf::from).unwrap_or_else(|| manifest.join("../build/Oficina-Windows"));
    let mut out = String::from("pub const FILES: &[(&str, &[u8])] = &[\n");
    for name in FILES {
        let path = dir.join(name);
        println!("cargo:rerun-if-changed={}", path.display());
        if let Ok(path) = fs::canonicalize(&path) {
            out.push_str(&format!("    ({name:?}, include_bytes!({:?})),\n", path.display().to_string()));
        }
    }
    out.push_str("];\n");
    fs::write(PathBuf::from(env::var("OUT_DIR").unwrap()).join("payload.rs"), out).unwrap();
}
