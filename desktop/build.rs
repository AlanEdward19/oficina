//! Embute os catálogos de idiomas (`../core/lang/*.json`) só com os textos que
//! o app de desktop usa (`tr` e `trf`), compactados. Ver `core/lang/gerar.rs`.
include!("../core/lang/gerar.rs");

use std::{collections::BTreeSet, fs, path::PathBuf};

fn main() {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=../core/lang");
    let mut keys = BTreeSet::new();
    let mut files = Vec::new();
    gerar::rust_files(&root.join("src"), &mut files);
    for f in files {
        gerar::scan_calls(&fs::read_to_string(f).unwrap(), &["tr", "trf"], &mut keys);
    }
    let catalogs = gerar::catalogs(&root.join("../core/lang"));
    gerar::write(&out, &keys, &catalogs, &[]);
}
