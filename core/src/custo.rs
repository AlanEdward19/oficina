//! Custo por tarefa: quantos tokens cada tarefa gastou, para a ilha dizer quanto
//! do limite da sessão cada agente usou.
//!
//! O número vem da última linha do `claude -p` (`"type":"result"`, campo
//! `usage`), contado como em `usage.rs`: entrada, saída e criação de cache. Só
//! números ficam guardados (`custos.json`), nada do texto, e só por 8 dias.

use serde_json::Value;
use std::{collections::HashMap, fs, path::PathBuf, sync::Mutex};

/// Quanto tempo um custo fica guardado (ms).
const KEEP_MS: u64 = 8 * 24 * 3600 * 1000;
/// A janela do limite da sessão do Claude.
pub const SESSION_MS: u64 = 5 * 3600 * 1000;

pub struct Custos {
    path: PathBuf,
    /// tarefa → (quando terminou, ms; tokens).
    map: Mutex<HashMap<String, (u64, u64)>>,
}

impl Custos {
    pub fn open(path: PathBuf, now_ms: u64) -> Self {
        let mut map: HashMap<String, (u64, u64)> = fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        map.retain(|_, (at, _)| now_ms.saturating_sub(*at) < KEEP_MS);
        Self { path, map: Mutex::new(map) }
    }

    /// Soma os tokens de mais uma rodada da tarefa (uma tarefa retomada roda de novo).
    pub fn add(&self, task: &str, tokens: u64, now_ms: u64) {
        if tokens == 0 {
            return;
        }
        let mut map = self.map.lock().unwrap();
        let e = map.entry(task.to_string()).or_default();
        *e = (now_ms, e.1 + tokens);
        map.retain(|_, (at, _)| now_ms.saturating_sub(*at) < KEEP_MS);
        if let Ok(json) = serde_json::to_vec(&*map) {
            let _ = fs::write(&self.path, json);
        }
    }

    /// Tokens das tarefas `ids` que terminaram desde `from_ms`.
    pub fn since<'a>(&self, ids: impl Iterator<Item = &'a str>, from_ms: u64) -> u64 {
        let map = self.map.lock().unwrap();
        ids.filter_map(|id| map.get(id)).filter(|(at, _)| *at >= from_ms).map(|(_, n)| n).sum()
    }
}

/// Os tokens de uma linha `result` do `stream-json`; nada para as outras.
pub fn tokens_of(line: &str) -> Option<u64> {
    if !line.contains("\"type\":\"result\"") {
        return None;
    }
    let v: Value = serde_json::from_str(line).ok()?;
    let u = v.get("usage")?;
    let n = |k: &str| u[k].as_u64().unwrap_or(0);
    Some(n("input_tokens") + n("output_tokens") + n("cache_creation_input_tokens"))
}

/// Quanto do limite da sessão (em %) um agente gastou: a parte dele nos tokens
/// da janela, vezes o quanto da sessão já foi usado. Sem limite lido ou sem
/// tokens na janela, não dá para dizer.
pub fn share(agent: u64, window: u64, session_percent: Option<f64>) -> Option<f32> {
    let pct = session_percent?;
    if agent == 0 || window == 0 {
        return None;
    }
    Some(((agent as f64 / window as f64).min(1.0) * pct) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("oficina-custo-{name}-{}", std::process::id()));
        let _ = fs::create_dir_all(&d);
        d.join("custos.json")
    }

    #[test]
    fn le_os_tokens_da_linha_result() {
        let line = r#"{"type":"result","result":"ok","is_error":false,"usage":{"input_tokens":10,"output_tokens":200,"cache_creation_input_tokens":40,"cache_read_input_tokens":9000}}"#;
        // Leitura de cache não conta, como no uso local (usage.rs).
        assert_eq!(tokens_of(line), Some(250));
        assert_eq!(tokens_of(r#"{"type":"result","result":"ok"}"#), None);
        assert_eq!(tokens_of(r#"{"type":"assistant","usage":{"output_tokens":5}}"#), None);
        assert_eq!(tokens_of("não é json"), None);
    }

    #[test]
    fn soma_por_tarefa_guarda_e_esquece_o_antigo() {
        let p = tmp("soma");
        let _ = fs::remove_file(&p);
        let c = Custos::open(p.clone(), 1_000);
        c.add("t1", 100, 1_000);
        c.add("t1", 50, 2_000);
        c.add("t2", 30, 3_000);
        c.add("t3", 0, 3_000);
        assert_eq!(c.since(["t1", "t2", "t3"].into_iter(), 0), 180);
        // A janela conta pela hora em que a tarefa terminou.
        assert_eq!(c.since(["t1", "t2"].into_iter(), 2_500), 30);
        // Abre de novo do disco; depois de 8 dias, some.
        let again = Custos::open(p.clone(), 3_000);
        assert_eq!(again.since(["t1"].into_iter(), 0), 150);
        let later = Custos::open(p, 3_000 + KEEP_MS);
        assert_eq!(later.since(["t1", "t2"].into_iter(), 0), 0);
    }

    #[test]
    fn parte_do_limite_da_sessao() {
        assert_eq!(share(250, 1000, Some(40.0)), Some(10.0));
        // Mais tokens que a janela (o uso local ainda não viu a tarefa): no máximo o total.
        assert_eq!(share(2000, 1000, Some(40.0)), Some(40.0));
        assert_eq!(share(250, 1000, None), None);
        assert_eq!(share(0, 1000, Some(40.0)), None);
        assert_eq!(share(10, 0, Some(40.0)), None);
    }
}
