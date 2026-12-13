//! Uso do Codex e do OpenCode, lido dos arquivos que cada um já grava no computador.
//! Dos logs só saem números: nada do conteúdo das conversas é guardado nem enviado.

use crate::usage::{now, parse_ts};
use serde::Serialize;
use serde_json::Value;
use std::{
    fs,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, SystemTime},
};

const DAY: u64 = 86_400;
const WEEK: u64 = 7 * DAY;
/// Arquivos mais velhos que isso nem são abertos.
const LOOK_BACK: u64 = 8 * DAY;
const CACHE_SECS: u64 = 60;

#[derive(Clone, Default, Serialize, Debug, PartialEq)]
pub struct AgentLimit {
    /// "5h" ou "semana".
    pub kind: String,
    pub percent: f64,
    pub resets_at: Option<u64>,
}

#[derive(Clone, Default, Serialize, Debug, PartialEq)]
pub struct ProviderUse {
    pub name: String,
    pub tokens: u64,
    pub cost: f64,
}

#[derive(Clone, Default, Serialize, Debug, PartialEq)]
pub struct AgentUse {
    /// Achou a pasta do programa neste computador.
    pub found: bool,
    pub today: u64,
    pub week: u64,
    pub cost_today: f64,
    pub cost_week: f64,
    pub limits: Vec<AgentLimit>,
    pub providers: Vec<ProviderUse>,
}

#[derive(Clone, Default, Serialize)]
pub struct Agents {
    pub codex: AgentUse,
    pub opencode: AgentUse,
    pub updated_at: u64,
}

static CACHE: Mutex<Option<Agents>> = Mutex::new(None);

/// Responde do cache por um minuto: o widget pode pedir à vontade.
pub fn read() -> Agents {
    let t = now();
    if let Some(c) = CACHE.lock().unwrap().as_ref().filter(|c| t.saturating_sub(c.updated_at) < CACHE_SECS) {
        return c.clone();
    }
    let day = crate::usage::day_start(t);
    let a = Agents {
        codex: codex(&codex_home(), t, day),
        opencode: opencode(&opencode_home(), t, day),
        updated_at: t,
    };
    *CACHE.lock().unwrap() = Some(a.clone());
    a
}

fn codex_home() -> PathBuf {
    std::env::var_os("CODEX_HOME").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| crate::platform::home_dir().join(".codex"))
}

/// O OpenCode usa a pasta de dados do XDG em todos os sistemas.
fn opencode_home() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| crate::platform::home_dir().join(".local/share"))
        .join("opencode")
}

/// Arquivos com a extensão pedida, mexidos nos últimos dias, até `depth` pastas abaixo.
fn recent_files(dir: &Path, ext: &str, depth: usize, since: SystemTime, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let Ok(kind) = e.file_type() else { continue };
        let p = e.path();
        if kind.is_dir() {
            if depth > 0 {
                recent_files(&p, ext, depth - 1, since, out);
            }
        } else if kind.is_file()
            && p.extension().is_some_and(|x| x == ext)
            && e.metadata().and_then(|m| m.modified()).is_ok_and(|m| m >= since)
        {
            out.push(p);
        }
    }
}

fn since(t: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(t.saturating_sub(LOOK_BACK))
}

fn num(v: &Value) -> u64 {
    v.as_u64().or_else(|| v.as_f64().map(|f| f.max(0.0) as u64)).unwrap_or(0)
}

/// Codex: `sessions/AAAA/MM/DD/rollout-*.jsonl`, com eventos `token_count`.
pub fn codex(home: &Path, t: u64, day: u64) -> AgentUse {
    let sessions = home.join("sessions");
    let mut out = AgentUse { found: sessions.is_dir(), ..Default::default() };
    let mut files = vec![];
    recent_files(&sessions, "jsonl", 4, since(t), &mut files);
    // Os limites mais novos valem; guardo o horário de cada leitura.
    let mut latest: Option<(u64, Vec<AgentLimit>)> = None;
    for f in files {
        let Ok(file) = fs::File::open(&f) else { continue };
        for line in BufReader::new(file).lines().map_while(Result::ok) {
            if !line.contains("token_count") {
                continue;
            }
            let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
            let p = &v["payload"];
            if p["type"] != "token_count" {
                continue;
            }
            let Some(ts) = v["timestamp"].as_str().and_then(parse_ts) else { continue };
            let last = &p["info"]["last_token_usage"];
            let tokens = if last["total_tokens"].is_number() { num(&last["total_tokens"]) } else { num(&last["input_tokens"]) + num(&last["output_tokens"]) };
            if ts + WEEK > t {
                out.week += tokens;
            }
            if ts >= day {
                out.today += tokens;
            }
            let limits = codex_limits(&p["rate_limits"], ts);
            if !limits.is_empty() && latest.as_ref().is_none_or(|(at, _)| ts >= *at) {
                latest = Some((ts, limits));
            }
        }
    }
    if let Some((_, l)) = latest {
        // Uma janela que já virou volta para zero.
        out.limits = l.into_iter().map(|mut x| {
            if x.resets_at.is_some_and(|r| r <= t) {
                x.percent = 0.0;
                x.resets_at = None;
            }
            x
        }).collect();
    }
    out
}

fn codex_limits(r: &Value, ts: u64) -> Vec<AgentLimit> {
    ["primary", "secondary"]
        .iter()
        .filter_map(|k| {
            let w = &r[*k];
            let percent = w["used_percent"].as_f64()?;
            let minutes = num(&w["window_minutes"]);
            let resets_at = w["resets_at"].as_u64().or_else(|| w["resets_in_seconds"].as_u64().map(|s| ts + s));
            Some(AgentLimit { kind: if minutes > 0 && minutes <= 360 { "5h" } else { "semana" }.into(), percent: percent.clamp(0.0, 100.0), resets_at })
        })
        .collect()
}

/// OpenCode: uma mensagem por arquivo em `storage/message/<sessão>/<id>.json`.
pub fn opencode(home: &Path, t: u64, day: u64) -> AgentUse {
    let dir = home.join("storage/message");
    let mut out = AgentUse { found: home.is_dir(), ..Default::default() };
    let mut files = vec![];
    recent_files(&dir, "json", 2, since(t), &mut files);
    let mut providers: Vec<ProviderUse> = vec![];
    for f in files {
        let Ok(text) = fs::read_to_string(&f) else { continue };
        let Ok(v) = serde_json::from_str::<Value>(&text) else { continue };
        if v["role"] != "assistant" {
            continue;
        }
        let ts = num(&v["time"]["created"]) / 1000;
        if ts + WEEK <= t {
            continue;
        }
        let k = &v["tokens"];
        let tokens = num(&k["input"]) + num(&k["output"]) + num(&k["reasoning"]);
        let cost = v["cost"].as_f64().unwrap_or(0.0).max(0.0);
        out.week += tokens;
        out.cost_week += cost;
        if ts >= day {
            out.today += tokens;
            out.cost_today += cost;
        }
        let name = v["providerID"].as_str().unwrap_or("outro").to_string();
        match providers.iter_mut().find(|p| p.name == name) {
            Some(p) => {
                p.tokens += tokens;
                p.cost += cost;
            }
            None => providers.push(ProviderUse { name, tokens, cost }),
        }
    }
    providers.sort_by(|a, b| b.tokens.cmp(&a.tokens));
    out.providers = providers;
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("oficina-agentes-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn iso(ts: u64) -> String {
        let days = ts / DAY;
        let (y, m, d) = civil(days as i64);
        let s = ts % DAY;
        format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.000Z", s / 3600, s / 60 % 60, s % 60)
    }

    /// Dias desde 1970 para data (algoritmo de Howard Hinnant).
    fn civil(z: i64) -> (i64, u32, u32) {
        let z = z + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        (yoe + era * 400 + i64::from(m <= 2), m, d)
    }

    #[test]
    fn codex_soma_tokens_e_le_os_limites_mais_novos() {
        let home = tmp("codex");
        let dir = home.join("sessions/2026/12/13");
        fs::create_dir_all(&dir).unwrap();
        let t = now();
        let day = t - 3600;
        let line = |ts: u64, total: u64, p5: f64, pw: f64| {
            format!(
                r#"{{"timestamp":"{}","type":"event_msg","payload":{{"type":"token_count","info":{{"last_token_usage":{{"input_tokens":1,"output_tokens":1,"total_tokens":{total}}}}},"rate_limits":{{"primary":{{"used_percent":{p5},"window_minutes":300,"resets_in_seconds":3600}},"secondary":{{"used_percent":{pw},"window_minutes":10080,"resets_at":{}}}}}}}}}"#,
                iso(ts),
                t + 3 * DAY
            )
        };
        let body = [
            line(t - 2 * DAY, 500, 90.0, 10.0),
            r#"{"timestamp":"x","type":"response_item","payload":{"type":"message","content":"segredo"}}"#.into(),
            line(t - 600, 1200, 42.0, 18.0),
            line(t - 1200, 300, 30.0, 17.0),
        ]
        .join("\n");
        fs::write(dir.join("rollout-a.jsonl"), body).unwrap();
        let u = codex(&home, t, day);
        assert!(u.found);
        assert_eq!(u.today, 1500);
        assert_eq!(u.week, 2000);
        assert_eq!(u.limits.len(), 2);
        assert_eq!(u.limits[0].kind, "5h");
        assert_eq!(u.limits[0].percent, 42.0);
        assert_eq!(u.limits[1].kind, "semana");
        assert_eq!(u.limits[1].percent, 18.0);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn codex_janela_vencida_volta_a_zero() {
        let home = tmp("codex-vencido");
        let dir = home.join("sessions/2026/12/13");
        fs::create_dir_all(&dir).unwrap();
        let t = now();
        let l = format!(
            r#"{{"timestamp":"{}","type":"event_msg","payload":{{"type":"token_count","info":null,"rate_limits":{{"primary":{{"used_percent":77,"window_minutes":300,"resets_in_seconds":60}}}}}}}}"#,
            iso(t - 3600)
        );
        fs::write(dir.join("rollout-b.jsonl"), l).unwrap();
        let u = codex(&home, t, t - 7200);
        assert_eq!(u.limits, vec![AgentLimit { kind: "5h".into(), percent: 0.0, resets_at: None }]);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn opencode_soma_por_provedor_e_ignora_o_usuario() {
        let home = tmp("opencode");
        let dir = home.join("storage/message/ses_1");
        fs::create_dir_all(&dir).unwrap();
        let t = now();
        let msg = |id: &str, role: &str, prov: &str, ts: u64, tokens: u64, cost: f64| {
            fs::write(
                dir.join(format!("{id}.json")),
                format!(r#"{{"role":"{role}","providerID":"{prov}","cost":{cost},"tokens":{{"input":{tokens},"output":0,"reasoning":0,"cache":{{"read":999,"write":0}}}},"time":{{"created":{}}}}}"#, ts * 1000),
            )
            .unwrap();
        };
        msg("a", "assistant", "anthropic", t - 60, 1000, 0.5);
        msg("b", "assistant", "openai", t - 2 * DAY, 400, 0.25);
        msg("c", "user", "anthropic", t - 60, 5000, 9.0);
        msg("d", "assistant", "anthropic", t - 9 * DAY, 7000, 3.0);
        let u = opencode(&home, t, t - 3600);
        assert!(u.found);
        assert_eq!(u.today, 1000);
        assert_eq!(u.week, 1400);
        assert!((u.cost_today - 0.5).abs() < 1e-9);
        assert!((u.cost_week - 0.75).abs() < 1e-9);
        assert_eq!(u.providers.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["anthropic", "openai"]);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn sem_pasta_nao_achou() {
        let home = tmp("vazio").join("nao-existe");
        assert!(!codex(&home, now(), now()).found);
        assert!(!opencode(&home, now(), now()).found);
    }
}
