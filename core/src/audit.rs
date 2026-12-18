//! Registro de atividade: cada ferramenta que um agente usa vira uma linha em
//! `atividade.jsonl`, com quem pediu. Guarda o nome da ação, nunca o conteúdo
//! (nem caminho de arquivo, nem comando). Passou de 2 MB, o arquivo vira
//! `atividade.1.jsonl` e começa de novo: no máximo cerca de 4 MB no disco.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::sync::Mutex;

const LIMIT: u64 = 2 << 20;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub ts: u64,
    pub tarefa: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agente: Option<String>,
    pub ferramenta: String,
    /// "usou" quando o agente pede a ferramenta; "falhou" quando ela volta com erro;
    /// "aprovou", "recusou" ou "sem resposta" nas aprovações (`ferramenta` é a ação).
    pub resultado: String,
    /// pessoa, faisca (a Faísca delegou), missao, repasse (um agente chamou outro) ou rotina (`routines.rs`).
    pub quem: String,
    /// Nas aprovações: once, conversation ou always.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub escopo: Option<String>,
}

pub struct Audit {
    path: PathBuf,
    lock: Mutex<()>,
}

impl Audit {
    pub fn new(home: &std::path::Path) -> Self {
        Self { path: home.join("atividade.jsonl"), lock: Mutex::new(()) }
    }

    pub fn record(&self, e: &Entry) {
        let Ok(_g) = self.lock.lock() else { return };
        if fs::metadata(&self.path).is_ok_and(|m| m.len() > LIMIT) {
            let _ = fs::rename(&self.path, self.path.with_extension("1.jsonl"));
        }
        let Ok(line) = serde_json::to_string(e) else { return };
        if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(&self.path) {
            let _ = writeln!(f, "{line}");
        }
    }

    /// As últimas `limit` linhas, da mais nova para a mais velha, opcionalmente
    /// só de quem pediu (`quem`).
    pub fn recent(&self, quem: Option<&str>, limit: usize) -> Vec<Entry> {
        let _g = self.lock.lock();
        let mut out = Vec::new();
        for path in [self.path.with_extension("1.jsonl"), self.path.clone()] {
            let Ok(f) = fs::File::open(&path) else { continue };
            out.extend(
                BufReader::new(f)
                    .lines()
                    .map_while(Result::ok)
                    .filter_map(|l| serde_json::from_str::<Entry>(&l).ok())
                    .filter(|e| quem.is_none_or(|q| e.quem == q)),
            );
        }
        out.reverse();
        out.truncate(limit);
        out
    }
}

/// O que uma linha de `stream-json` diz sobre ferramentas: as pedidas pelo
/// agente (`tool_use`, id e nome) e os ids das que voltaram com erro (`tool_result`).
pub fn tools_in(line: &str) -> (Vec<(String, String)>, Vec<String>) {
    let none = (Vec::new(), Vec::new());
    if !line.contains("\"tool_") {
        return none;
    }
    let Ok(v) = serde_json::from_str::<Value>(line) else { return none };
    let Some(content) = v["message"]["content"].as_array() else { return none };
    let id = |c: &Value, k: &str| c[k].as_str().unwrap_or("").to_string();
    let used = content
        .iter()
        .filter(|c| c["type"] == "tool_use")
        .filter_map(|c| Some((id(c, "id"), c["name"].as_str()?.chars().take(80).collect())))
        .collect();
    let failed = content.iter().filter(|c| c["type"] == "tool_result" && c["is_error"] == true).map(|c| id(c, "tool_use_id")).collect();
    (used, failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(n: u64, quem: &str) -> Entry {
        Entry { ts: n, tarefa: format!("t{n}"), agente: Some("a1".into()), ferramenta: "Edit".into(), resultado: "usou".into(), quem: quem.into(), escopo: None }
    }

    #[test]
    fn grava_filtra_e_vira_o_arquivo() {
        let dir = std::env::temp_dir().join(format!("oficina-audit-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let a = Audit::new(&dir);
        a.record(&entry(1, "pessoa"));
        a.record(&entry(2, "missao"));
        a.record(&entry(3, "pessoa"));
        let all = a.recent(None, 10);
        assert_eq!(all.iter().map(|e| e.ts).collect::<Vec<_>>(), vec![3, 2, 1], "mais nova primeiro");
        assert_eq!(a.recent(Some("missao"), 10), vec![entry(2, "missao")]);
        assert_eq!(a.recent(None, 1).len(), 1);

        // Passou do limite: o atual vira .1 e a leitura junta os dois.
        fs::write(&a.path, "x".repeat(LIMIT as usize + 1)).unwrap();
        a.record(&entry(4, "repasse"));
        assert!(dir.join("atividade.1.jsonl").exists());
        assert!(fs::metadata(&a.path).unwrap().len() < 1000);
        assert_eq!(a.recent(None, 10)[0].ts, 4);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn so_o_nome_da_ferramenta_sai_da_linha() {
        let pede = r#"{"type":"assistant","message":{"content":[{"type":"text","text":"vou ler"},{"type":"tool_use","id":"x","name":"Read","input":{"file_path":"C:/segredo.txt"}},{"type":"tool_use","name":"Bash","input":{"command":"rm -rf /"}}]}}"#;
        let (used, _) = tools_in(pede);
        assert_eq!(used, vec![("x".to_string(), "Read".to_string()), (String::new(), "Bash".to_string())]);
        let volta = r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"x","is_error":true,"content":"negado"},{"type":"tool_result","content":"ok"}]}}"#;
        assert_eq!(tools_in(volta), (vec![], vec!["x".to_string()]));
        assert_eq!(tools_in(r#"{"type":"stream_event","event":{}}"#), (vec![], vec![]));
        assert_eq!(tools_in("lixo \"tool_"), (vec![], vec![]));
    }
}
