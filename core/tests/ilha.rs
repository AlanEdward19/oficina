//! Roda os testes da lógica da ilha (`tests/ilha.test.js`) com o Node, se houver.
//! Nos runners da CI (Mac, Windows e Linux) o Node vem instalado.

use std::process::Command;

#[test]
fn logica_da_ilha() {
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/ilha.test.js");
    let out = match Command::new("node").arg(script).output() {
        Ok(o) => o,
        Err(_) => {
            eprintln!("sem node: testes da ilha pulados");
            return;
        }
    };
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success(), "{text}");
    assert!(text.contains("testes da ilha ok"), "{text}");
}
