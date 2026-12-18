//! Embute os catálogos de idiomas (`lang/*.json`) só com as chaves que o núcleo
//! e as páginas de `ui/` usam, compactados. Ver `lang/gerar.rs`.
include!("lang/gerar.rs");

use std::{collections::BTreeSet, fs, path::PathBuf};

fn main() {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed=lang");
    println!("cargo:rerun-if-changed=ui");
    println!("cargo:rerun-if-changed=src");
    let mut all = BTreeSet::new();
    // Páginas: o próprio HTML (t("…") e data-t) e os scripts que ela carrega.
    let mut pages = Vec::new();
    let mut names: Vec<_> = fs::read_dir(root.join("ui")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".html")).collect();
    names.sort();
    for name in names {
        let html = fs::read_to_string(root.join("ui").join(&name)).unwrap();
        let mut keys = BTreeSet::new();
        gerar::scan_calls(&html, &["t", "tn", "texto"], &mut keys);
        gerar::scan_static(&html, &mut keys);
        for s in gerar::page_scripts(&html) {
            if let Ok(js) = fs::read_to_string(root.join("ui").join(&s)) {
                gerar::scan_calls(&js, &["t", "tn", "texto"], &mut keys);
            }
        }
        all.extend(keys.iter().cloned());
        pages.push((name, keys));
    }
    // O próprio núcleo: avisos e mensagens da Faísca.
    let mut files = Vec::new();
    gerar::rust_files(&root.join("src"), &mut files);
    for f in files {
        gerar::scan_calls(&fs::read_to_string(f).unwrap(), &["tr", "trf", "texto"], &mut all);
    }
    let catalogs = gerar::catalogs(&root.join("lang"));
    gerar::write(&out, &all, &catalogs, &pages);
}
