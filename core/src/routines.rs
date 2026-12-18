//! Rotinas: um agente (ou uma equipe) com hora marcada. "Revisar os PRs às 9h
//! nos dias úteis" vira uma instrução, um projeto e um horário (todo dia, dias
//! úteis, toda semana ou uma vez), guardados em `rotinas.json`.
//!
//! O agendador não confere nada de tempos em tempos: calcula o próximo disparo
//! de todas as rotinas e dorme até ele, num timer só. Acorda antes quando uma
//! rotina muda (`wake`) ou quando o relógio, o fuso ou a suspensão do PC tiram
//! a conta do lugar (`clock_check`, chamado pelo ciclo da mente, que já existe).
//!
//! Disparo perdido (PC desligado ou dormindo na hora): roda uma vez ao voltar,
//! se ainda for o mesmo dia; senão, pula e fica anotado.
//!
//! Quem roda é o agente de sempre, na conversa dele: a ilha mostra pela
//! presença (`/v1/agents`). Valem os limites das missões (no máximo
//! `MAX_MISSIONS` trabalhos andando) e a regra de fadiga: depois de
//! `MAX_FAILS` falhas seguidas a rotina pausa sozinha e diz por quê.

use crate::engine::Engine;
use crate::factory::MAX_MISSIONS;
use crate::lang::{tr, trf};
use crate::router::Need;
use crate::store::{Status, Target};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::Notify;

/// Rotinas guardadas, no máximo.
pub const MAX_ROUTINES: usize = 40;
/// Falhas seguidas até a rotina pausar sozinha.
pub const MAX_FAILS: u32 = 3;
/// Atraso que ainda conta como "na hora" (o timer e o PC não são exatos).
const GRACE: i64 = 10 * 60;
const DAY: i64 = 86_400;

// MARK: Horário

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Todo dia.
    Diaria,
    /// Segunda a sexta.
    Uteis,
    /// Nos dias da semana em `dias`.
    Semanal,
    /// Só na `data`.
    UmaVez,
}

/// Quando a rotina roda, na hora local.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct When {
    pub tipo: Kind,
    pub hora: u32,
    pub minuto: u32,
    /// Dias da semana para `semanal`: 0 = domingo … 6 = sábado (como o `getDay` do JavaScript).
    #[serde(default)]
    pub dias: Vec<u8>,
    /// `AAAA-MM-DD` para `uma_vez`.
    #[serde(default)]
    pub data: Option<String>,
}

/// Dias desde 1970-01-01 de uma data (algoritmo de Hinnant).
pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let (m, d) = (m as i64, d as i64);
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// A data de um dia contado desde 1970-01-01.
pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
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

/// 0 = domingo … 6 = sábado. 1970-01-01 foi uma quinta.
pub fn weekday(day: i64) -> u8 {
    (day + 4).rem_euclid(7) as u8
}

fn parse_date(s: &str) -> Option<i64> {
    let mut p = s.trim().splitn(3, '-');
    let y: i64 = p.next()?.parse().ok()?;
    let m: u32 = p.next()?.parse().ok()?;
    let d: u32 = p.next()?.parse().ok()?;
    if !(1..=12).contains(&m) || d == 0 || d > 31 {
        return None;
    }
    let day = days_from_civil(y, m, d);
    // 31 de fevereiro não existe: a volta tem de dar a mesma data.
    (civil_from_days(day) == (y, m, d)).then_some(day)
}

/// O dia local (desde 1970) de um instante.
fn local_day(t: i64, tz: &dyn Fn(i64) -> i64) -> i64 {
    (t + tz(t)).div_euclid(DAY)
}

/// O instante de uma hora local (segundos desde 1970, contados no relógio da
/// parede). Hora que não existe (o relógio pulou no horário de verão) vira a
/// mesma hora depois do pulo; hora que acontece duas vezes vale a primeira.
pub fn local_to_utc(local: i64, tz: &dyn Fn(i64) -> i64) -> i64 {
    let (before, after) = (tz(local - DAY), tz(local + DAY));
    let ok = |c: i64| c + tz(c) == local;
    let (a, b) = (local - before, local - after);
    match (ok(a), ok(b)) {
        (true, true) => a.min(b),
        (true, false) => a,
        (false, true) => b,
        (false, false) => local - before,
    }
}

impl When {
    pub fn check(&self) -> Result<(), String> {
        if self.hora > 23 || self.minuto > 59 {
            return Err(tr("Hora inválida."));
        }
        match self.tipo {
            Kind::Semanal if self.dias.is_empty() || self.dias.iter().any(|d| *d > 6) => Err(tr("Escolha pelo menos um dia da semana.")),
            Kind::UmaVez if self.data.as_deref().and_then(parse_date).is_none() => Err(tr("Escolha uma data válida.")),
            _ => Ok(()),
        }
    }

    fn matches(&self, day: i64) -> bool {
        match self.tipo {
            Kind::Diaria => true,
            Kind::Uteis => (1..=5).contains(&weekday(day)),
            Kind::Semanal => self.dias.contains(&weekday(day)),
            Kind::UmaVez => self.data.as_deref().and_then(parse_date) == Some(day),
        }
    }

    fn at(&self, day: i64, tz: &dyn Fn(i64) -> i64) -> i64 {
        local_to_utc(day * DAY + self.hora as i64 * 3600 + self.minuto as i64 * 60, tz)
    }

    /// O primeiro disparo depois de `t` (segundos, UTC).
    pub fn next_after(&self, t: i64, tz: &dyn Fn(i64) -> i64) -> Option<i64> {
        let today = local_day(t, tz);
        (today - 1..=today + 370).filter(|d| self.matches(*d)).map(|d| self.at(d, tz)).find(|u| *u > t)
    }

    /// O último disparo em `(from, to]`, se houve.
    pub fn last_in(&self, from: i64, to: i64, tz: &dyn Fn(i64) -> i64) -> Option<i64> {
        if to <= from {
            return None;
        }
        let (first, last) = (local_day(from, tz) - 1, local_day(to, tz) + 1);
        let first = first.max(last - 400);
        (first..=last).rev().filter(|d| self.matches(*d)).map(|d| self.at(d, tz)).find(|u| *u > from && *u <= to)
    }
}

/// O que fazer com um disparo que já passou.
#[derive(Debug, PartialEq)]
pub enum Due {
    /// Nada venceu desde a última olhada.
    Nothing,
    /// Roda agora. `true` quando atrasado (o PC estava desligado ou dormindo).
    Run(bool),
    /// Passou e já não é o mesmo dia: pula.
    Skip,
}

/// Disparo perdido roda uma vez ao voltar, se ainda for o mesmo dia; senão, pula.
pub fn due(when: &When, base: i64, now: i64, tz: &dyn Fn(i64) -> i64) -> Due {
    let Some(slot) = when.last_in(base, now, tz) else { return Due::Nothing };
    if now - slot <= GRACE {
        Due::Run(false)
    } else if local_day(slot, tz) == local_day(now, tz) {
        Due::Run(true)
    } else {
        Due::Skip
    }
}

// MARK: Rotinas

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Run {
    /// Quando (ms).
    pub ts: u64,
    pub tarefa: Option<String>,
    /// rodando, concluida, falhou, cancelada ou pulada.
    pub resultado: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motivo: Option<String>,
    /// Rodou depois da hora (o PC estava desligado ou dormindo).
    #[serde(default)]
    pub atrasada: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Routine {
    pub id: String,
    pub agente: Option<String>,
    pub equipe: Option<String>,
    pub instrucao: String,
    /// Pasta de trabalho; sem ela, a do agente.
    pub projeto: Option<String>,
    pub quando: When,
    /// Sem isso o agente só lê: nada muda sem ninguém olhando.
    #[serde(default)]
    pub pode_alterar: bool,
    #[serde(default)]
    pub pausada: bool,
    /// Por que pausou sozinha ou encerrou.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motivo: Option<String>,
    /// "Uma vez" que já rodou ou passou.
    #[serde(default)]
    pub encerrada: bool,
    pub criada: u64,
    /// Disparos até aqui (segundos) já foram tratados.
    #[serde(default)]
    pub base: i64,
    #[serde(default)]
    pub ultima: Option<Run>,
    #[serde(default)]
    pub falhas_seguidas: u32,
}

/// Pedido para criar ou editar uma rotina.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct RoutineSpec {
    pub agente: Option<String>,
    pub equipe: Option<String>,
    pub instrucao: String,
    pub projeto: Option<String>,
    pub quando: Option<When>,
    pub pode_alterar: bool,
}

/// O que o agendador decidiu numa olhada.
#[derive(Debug, Default, PartialEq)]
pub struct Plan {
    /// Rodar agora: (id, atrasada).
    pub fire: Vec<(String, bool)>,
    /// Pulados porque o dia já passou.
    pub skipped: Vec<String>,
    /// O próximo disparo de todas (segundos).
    pub next: Option<i64>,
}

/// Cabe mais um trabalho? Missões andando e rotinas rodando dividem o mesmo limite.
pub fn room(missions: usize, routines: usize) -> Result<(), String> {
    if missions + routines >= MAX_MISSIONS {
        return Err(trf("Já há {0} trabalhos em andamento (o limite é {1}).", &[&(missions + routines), &MAX_MISSIONS]));
    }
    Ok(())
}

impl Routine {
    /// Anota como terminou e aplica a regra de fadiga. Devolve `true` se pausou agora.
    pub fn finished(&mut self, status: Status, now_ms: u64) -> bool {
        let resultado = match status {
            Status::Done => "concluida",
            Status::Cancelled => "cancelada",
            _ => "falhou",
        };
        if let Some(u) = self.ultima.as_mut() {
            u.resultado = resultado.into();
            u.ts = now_ms;
        }
        match status {
            Status::Done => self.falhas_seguidas = 0,
            Status::Cancelled => {}
            _ => self.falhas_seguidas += 1,
        }
        if self.falhas_seguidas >= MAX_FAILS && !self.pausada {
            self.pausada = true;
            self.motivo = Some(trf("Pausada depois de {0} falhas seguidas.", &[&MAX_FAILS]));
            return true;
        }
        false
    }
}

/// Relógio visto na última olhada, para notar pulos (suspensão, hora trocada) e fuso novo.
struct Seen {
    wall: i64,
    mono: Instant,
    offset: i64,
    tz_checked: Instant,
}

pub struct Routines {
    list: Mutex<Vec<Routine>>,
    path: PathBuf,
    /// Acorda o agendador: rotina mudou, relógio pulou ou fuso trocou.
    pub wake: Notify,
    seen: Mutex<Option<Seen>>,
    /// Tarefas rodando por rotina: id da tarefa → (rotina, conversa, pasta, só leitura).
    running: Mutex<HashMap<String, Live>>,
}

#[derive(Clone)]
struct Live {
    routine: String,
    conversation: String,
    dir: Option<PathBuf>,
    read_only: bool,
}

pub fn wall_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// O fuso do computador: segundos a leste de UTC naquele instante.
pub fn system_zone(t: i64) -> i64 {
    crate::platform::local_time(t.max(0) as u64).offset
}

/// Relê o fuso do sistema (a biblioteca C guarda o da abertura).
fn reload_zone() {
    #[cfg(unix)]
    {
        unsafe extern "C" {
            fn tzset();
        }
        // SAFETY: sem argumentos; só relê o fuso.
        unsafe { tzset() };
    }
    #[cfg(windows)]
    {
        unsafe extern "C" {
            fn _tzset();
        }
        // SAFETY: idem.
        unsafe { _tzset() };
    }
}

fn new_id() -> String {
    format!("r{:x}", crate::conv::next_id())
}

impl Routines {
    pub fn open(path: PathBuf) -> Self {
        let list: Vec<Routine> = fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Self { list: Mutex::new(list), path, wake: Notify::new(), seen: Mutex::new(None), running: Default::default() }
    }

    fn save(&self, list: &[Routine]) {
        if let Ok(bytes) = serde_json::to_vec(list) {
            let tmp = self.path.with_extension("tmp");
            if fs::write(&tmp, bytes).is_ok() {
                let _ = fs::rename(tmp, &self.path);
            }
        }
    }

    pub fn all(&self) -> Vec<Routine> {
        self.list.lock().unwrap().clone()
    }

    pub fn get(&self, id: &str) -> Option<Routine> {
        self.list.lock().unwrap().iter().find(|r| r.id == id).cloned()
    }

    fn insert(&self, r: Routine) -> Result<(), String> {
        let mut l = self.list.lock().unwrap();
        if l.len() >= MAX_ROUTINES {
            return Err(trf("Já há {0} rotinas (o limite). Apague uma antes.", &[&MAX_ROUTINES]));
        }
        l.push(r);
        self.save(&l);
        drop(l);
        self.wake.notify_one();
        Ok(())
    }

    pub fn update(&self, id: &str, f: impl FnOnce(&mut Routine)) -> Option<Routine> {
        let mut l = self.list.lock().unwrap();
        let r = l.iter_mut().find(|r| r.id == id)?;
        f(r);
        let out = r.clone();
        self.save(&l);
        drop(l);
        self.wake.notify_one();
        Some(out)
    }

    fn remove(&self, id: &str) -> Option<Routine> {
        let mut l = self.list.lock().unwrap();
        let i = l.iter().position(|r| r.id == id)?;
        let r = l.remove(i);
        self.save(&l);
        drop(l);
        self.wake.notify_one();
        Some(r)
    }

    /// Uma olhada: o que vence agora, o que passou do dia e quando olhar de novo.
    pub fn plan(&self, now: i64, tz: &dyn Fn(i64) -> i64) -> Plan {
        let mut l = self.list.lock().unwrap();
        let mut plan = Plan::default();
        let mut changed = false;
        for r in l.iter_mut() {
            if r.encerrada {
                continue;
            }
            if !r.pausada {
                match due(&r.quando, r.base, now, tz) {
                    Due::Run(late) => plan.fire.push((r.id.clone(), late)),
                    Due::Skip => {
                        plan.skipped.push(r.id.clone());
                        r.ultima = Some(Run {
                            ts: now as u64 * 1000,
                            tarefa: None,
                            resultado: "pulada".into(),
                            motivo: Some(tr("O computador estava desligado ou dormindo na hora, e o dia já tinha passado.")),
                            atrasada: false,
                        });
                    }
                    Due::Nothing => {}
                }
            }
            if r.base != now {
                r.base = now;
                changed = true;
            }
            // "Uma vez" sem disparo pela frente acabou (rodou, pulou ou a data passou pausada).
            let next = r.quando.next_after(now, tz);
            if r.quando.tipo == Kind::UmaVez && next.is_none() {
                r.encerrada = true;
                changed = true;
                continue;
            }
            if !r.pausada {
                plan.next = match (plan.next, next) {
                    (Some(a), Some(b)) => Some(a.min(b)),
                    (a, b) => a.or(b),
                };
            }
        }
        if changed || !plan.skipped.is_empty() {
            self.save(&l);
        }
        plan
    }

    /// Chamado pelo ciclo da mente (que já existe): acorda o agendador se o
    /// relógio pulou (suspensão, hora trocada à mão) ou se o fuso mudou.
    pub fn clock_check(&self) {
        let (wall, mono) = (wall_ms() as i64 / 1000, Instant::now());
        let mut seen = self.seen.lock().unwrap();
        let Some(s) = seen.as_mut() else {
            *seen = Some(Seen { wall, mono, offset: system_zone(wall), tz_checked: mono });
            return;
        };
        let drift = (wall - s.wall) - mono.duration_since(s.mono).as_secs() as i64;
        let mut wake = drift.abs() > 20;
        // O fuso é relido uma vez por minuto: barato e sem fio novo.
        if mono.duration_since(s.tz_checked) >= Duration::from_secs(60) || wake {
            reload_zone();
            let offset = system_zone(wall);
            wake |= offset != s.offset;
            s.offset = offset;
            s.tz_checked = mono;
        }
        s.wall = wall;
        s.mono = mono;
        if wake {
            self.wake.notify_one();
        }
    }

    fn start_run(&self, task: &str, live: Live) {
        self.running.lock().unwrap().insert(task.to_string(), live);
    }

    fn end_run(&self, task: &str) {
        self.running.lock().unwrap().remove(task);
    }

    /// Quantas rotinas estão rodando agora.
    pub fn in_flight(&self) -> usize {
        let r = self.running.lock().unwrap();
        let mut ids: Vec<&String> = r.values().map(|l| &l.routine).collect();
        ids.sort();
        ids.dedup();
        ids.len()
    }

    fn live_for(&self, task: &str, conversation: Option<&str>) -> Option<Live> {
        let r = self.running.lock().unwrap();
        r.get(task).or_else(|| conversation.filter(|c| !c.is_empty()).and_then(|c| r.values().find(|l| l.conversation == c))).cloned()
    }

    /// A tarefa saiu de uma rotina? (para a Atividade dizer `rotina`).
    pub fn owns(&self, task: &str, conversation: Option<&str>) -> bool {
        self.live_for(task, conversation).is_some()
    }

    /// Pasta e modo da rotina que pediu a tarefa, se foi uma: (pasta, só leitura).
    pub fn run_mode(&self, task: &str, conversation: Option<&str>) -> (Option<PathBuf>, bool) {
        self.live_for(task, conversation).map_or((None, false), |l| (l.dir, l.read_only))
    }
}

// MARK: No motor

/// Como a rotina começou.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Fire {
    /// Na hora marcada.
    OnTime,
    /// Depois da hora, ao voltar (mesmo dia).
    Late,
    /// "Rodar agora".
    Now,
}

impl Engine {
    fn note(&self, tarefa: &str, agente: Option<String>, resultado: &str, quem: &str) {
        self.audit.record(&crate::audit::Entry {
            ts: wall_ms(),
            tarefa: tarefa.to_string(),
            agente,
            ferramenta: "Rotina".into(),
            resultado: resultado.into(),
            quem: quem.into(),
            escopo: None,
        });
    }

    fn check_spec(&self, spec: &RoutineSpec) -> Result<(Option<String>, Option<String>, String, Option<String>, When), String> {
        let instrucao: String = spec.instrucao.trim().chars().take(2000).collect();
        if instrucao.is_empty() {
            return Err(tr("Diga o que o agente deve fazer."));
        }
        let agente = spec.agente.clone().filter(|a| !a.is_empty());
        let equipe = spec.equipe.clone().filter(|e| !e.is_empty());
        match (&agente, &equipe) {
            (Some(a), None) if self.factory.agent(a).is_some() => {}
            (None, Some(e)) if self.factory.team(e).is_some() => {}
            (None, None) => return Err(tr("Escolha um agente ou uma equipe.")),
            _ => return Err(tr("Esse agente ou equipe não existe.")),
        }
        let quando = spec.quando.clone().ok_or_else(|| tr("Escolha quando a rotina roda."))?;
        quando.check()?;
        let projeto = spec.projeto.clone().map(|p| p.trim().to_string()).filter(|p| !p.is_empty());
        if projeto.as_deref().is_some_and(|p| !std::path::Path::new(p).is_dir()) {
            return Err(tr("Essa pasta de projeto não existe."));
        }
        Ok((agente, equipe, instrucao, projeto, quando))
    }

    pub fn create_routine(&self, spec: RoutineSpec) -> Result<Routine, String> {
        let (agente, equipe, instrucao, projeto, quando) = self.check_spec(&spec)?;
        let now = wall_ms() as i64 / 1000;
        if quando.next_after(now, &system_zone).is_none() {
            return Err(tr("Essa data já passou."));
        }
        let r = Routine {
            id: new_id(),
            agente,
            equipe,
            instrucao,
            projeto,
            quando,
            pode_alterar: spec.pode_alterar,
            pausada: false,
            motivo: None,
            encerrada: false,
            criada: now as u64,
            base: now,
            ultima: None,
            falhas_seguidas: 0,
        };
        self.routines.insert(r.clone())?;
        self.note(&r.id, r.agente.clone(), "criou", "pessoa");
        Ok(r)
    }

    pub fn edit_routine(&self, id: &str, spec: RoutineSpec) -> Result<Routine, String> {
        let (agente, equipe, instrucao, projeto, quando) = self.check_spec(&spec)?;
        let now = wall_ms() as i64 / 1000;
        if quando.next_after(now, &system_zone).is_none() {
            return Err(tr("Essa data já passou."));
        }
        let r = self
            .routines
            .update(id, |r| {
                r.agente = agente;
                r.equipe = equipe;
                r.instrucao = instrucao;
                r.projeto = projeto;
                r.quando = quando;
                r.pode_alterar = spec.pode_alterar;
                // Horário novo começa a contar agora: editar não dispara o que passou.
                r.base = now;
                r.encerrada = false;
            })
            .ok_or_else(|| tr("Essa rotina não existe."))?;
        self.note(id, r.agente.clone(), "editou", "pessoa");
        Ok(r)
    }

    pub fn delete_routine(&self, id: &str) -> bool {
        let Some(r) = self.routines.remove(id) else { return false };
        self.note(id, r.agente, "apagou", "pessoa");
        true
    }

    /// Pausar ou retomar. Retomar não roda o que passou durante a pausa.
    pub fn pause_routine(&self, id: &str, pause: bool) -> Option<Routine> {
        let now = wall_ms() as i64 / 1000;
        let r = self.routines.update(id, |r| {
            r.pausada = pause;
            r.base = now;
            if !pause {
                r.motivo = None;
                r.falhas_seguidas = 0;
            }
        })?;
        self.note(id, r.agente.clone(), if pause { "pausou" } else { "retomou" }, "pessoa");
        Some(r)
    }

    /// Dispara uma rotina: na hora, atrasada ou por "Rodar agora". Recusa às
    /// claras (agente ocupado, limite) e anota tudo na Atividade.
    pub fn fire_routine(self: &Arc<Self>, id: &str, how: Fire) -> Result<String, String> {
        let r = self.routines.get(id).ok_or_else(|| tr("Essa rotina não existe."))?;
        let quem = if how == Fire::Now { "pessoa" } else { "rotina" };
        // Pular anota na rotina só o que o agendador pulou e se nada dela está rodando:
        // "Rodar agora" recusado responde na hora, sem apagar a rodada em andamento.
        let running = self.routines.running.lock().unwrap().values().any(|l| l.routine == id);
        let skip = |motivo: String| {
            if how != Fire::Now && !running {
                self.routines.update(id, |x| {
                    x.ultima = Some(Run { ts: wall_ms(), tarefa: None, resultado: "pulada".into(), motivo: Some(motivo.clone()), atrasada: how == Fire::Late });
                });
            }
            self.note(id, r.agente.clone(), "pulou", quem);
            Err(motivo)
        };
        // Quem roda: o agente, ou a equipe pelo canal dela.
        let (conversation, members) = if let Some(aid) = &r.agente {
            let Some(a) = self.factory.agent(aid) else {
                self.routines.update(id, |x| {
                    x.pausada = true;
                    x.motivo = Some(tr("O agente desta rotina foi apagado."));
                });
                self.note(id, None, "pausou", "rotina");
                return Err(tr("O agente desta rotina foi apagado."));
            };
            (a.conversation.clone(), vec![a])
        } else {
            let Some(t) = r.equipe.as_deref().and_then(|e| self.factory.team(e)) else {
                self.routines.update(id, |x| {
                    x.pausada = true;
                    x.motivo = Some(tr("A equipe desta rotina foi apagada."));
                });
                self.note(id, None, "pausou", "rotina");
                return Err(tr("A equipe desta rotina foi apagada."));
            };
            let members: Vec<_> = self.factory.agents().into_iter().filter(|a| a.team.as_deref() == Some(t.id.as_str())).collect();
            if members.is_empty() {
                return skip(tr("A equipe ainda não tem agentes."));
            }
            (t.conversation.clone(), members)
        };
        if running {
            return skip(tr("A rodada anterior ainda não terminou."));
        }
        if let Some(a) = members.iter().find(|a| matches!(self.agent_status(a), "trabalhando" | "aguardando")) {
            return skip(trf("{0} estava ocupado.", &[&a.name]));
        }
        let missions = self.factory.agents().iter().filter(|a| a.mission.as_ref().is_some_and(|m| m.status == "rodando" || m.status == "aguardando")).count();
        if let Err(e) = room(missions, self.routines.in_flight()) {
            return skip(e);
        }
        let task = self.store.create(format!("Rotina · {}", r.instrucao), Target::Agent, None, Some(conversation.clone()));
        self.convs.touch(&conversation, None);
        if let Some(a) = &r.agente {
            self.store.update(&task.id, |t| t.agent = Some(a.clone()));
        }
        // Numa equipe, os repasses viram outras tarefas no mesmo canal: valem pela conversa.
        // Com um agente só, vale só a tarefa (uma mensagem sua na conversa dele segue normal).
        let shared = if r.equipe.is_some() { conversation } else { String::new() };
        self.routines.start_run(&task.id, Live { routine: id.to_string(), conversation: shared, dir: r.projeto.as_ref().map(PathBuf::from), read_only: !r.pode_alterar });
        self.routines.update(id, |x| {
            x.ultima = Some(Run { ts: wall_ms(), tarefa: Some(task.id.clone()), resultado: "rodando".into(), motivo: None, atrasada: how == Fire::Late });
        });
        self.note(&task.id, r.agente.clone(), if how == Fire::Late { "disparou atrasada" } else { "disparou" }, quem);
        let prompt = format!(
            "Esta é uma rotina agendada, rodando sem ninguém olhando. {}\n\n{}",
            if r.pode_alterar { "Pode alterar arquivos se precisar." } else { "Só leia: não altere nada." },
            r.instrucao
        );
        let (me, rid, tid, read_only, goal) = (self.clone(), id.to_string(), task.id.clone(), !r.pode_alterar, r.instrucao.clone());
        let team = r.equipe.clone().and_then(|e| self.factory.team(&e));
        tokio::spawn(async move {
            match (&team, members.first()) {
                (Some(t), _) => me.run_team(&tid, t, &prompt).await,
                (None, Some(a)) => {
                    me.run_agent(&tid, &a.id, &prompt, Need::plain(&goal), read_only).await;
                }
                _ => {}
            }
            me.routine_done(&rid, &tid);
        });
        Ok(task.id)
    }

    fn routine_done(&self, id: &str, task: &str) {
        self.routines.end_run(task);
        let status = self.store.get(task).map_or(Status::Failed, |t| t.status);
        let mut paused = false;
        let r = self.routines.update(id, |r| paused = r.finished(status, wall_ms()));
        let agente = r.and_then(|r| r.agente);
        let resultado = match status {
            Status::Done => "concluiu",
            Status::Cancelled => "cancelada",
            _ => "falhou",
        };
        self.note(task, agente.clone(), resultado, "rotina");
        if paused {
            self.note(id, agente, "pausou", "rotina");
        }
    }

    /// O agendador: um timer só, até o próximo disparo de todas as rotinas.
    pub async fn routines_loop(self: Arc<Self>) {
        loop {
            let now_ms = wall_ms();
            let plan = self.routines.plan(now_ms as i64 / 1000, &system_zone);
            for id in &plan.skipped {
                let agente = self.routines.get(id).and_then(|r| r.agente);
                self.note(id, agente, "pulou", "rotina");
            }
            for (id, late) in &plan.fire {
                let _ = self.fire_routine(id, if *late { Fire::Late } else { Fire::OnTime });
            }
            match plan.next {
                Some(next) => {
                    let wait = Duration::from_millis((next as u64 * 1000).saturating_sub(now_ms) + 50);
                    tokio::select! {
                        _ = tokio::time::sleep(wait) => {}
                        _ = self.routines.wake.notified() => {}
                    }
                }
                None => self.routines.wake.notified().await,
            }
        }
    }

    /// Para a Dock: as rotinas com nomes, o próximo disparo e as vezes em `[de, ate)` (ms).
    pub fn routines_view(&self, de: Option<u64>, ate: Option<u64>) -> serde_json::Value {
        let now = wall_ms();
        let agents = self.factory.agents();
        let teams = self.factory.teams();
        let list: Vec<serde_json::Value> = self
            .routines
            .all()
            .iter()
            .map(|r| {
                let mut v = serde_json::to_value(r).unwrap_or_default();
                let next = (!r.encerrada).then(|| r.quando.next_after(now as i64 / 1000, &system_zone)).flatten();
                v["proxima"] = next.filter(|_| !r.pausada).map(|s| s * 1000).into();
                v["nome"] = match (&r.agente, &r.equipe) {
                    (Some(a), _) => agents.iter().find(|x| &x.id == a).map(|x| x.name.clone()),
                    (_, Some(e)) => teams.iter().find(|x| &x.id == e).map(|x| x.name.clone()),
                    _ => None,
                }
                .into();
                let mut vezes = Vec::new();
                if let (Some(de), Some(ate), false) = (de, ate, r.encerrada) {
                    let mut t = (de.max(now) / 1000) as i64 - 1;
                    while let Some(s) = r.quando.next_after(t, &system_zone) {
                        if s as u64 * 1000 >= ate || vezes.len() >= 62 {
                            break;
                        }
                        vezes.push(s * 1000);
                        t = s;
                    }
                }
                v["vezes"] = vezes.into();
                v
            })
            .collect();
        let mut projetos: Vec<serde_json::Value> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let used = self.usage.lock().unwrap().local.projects.clone();
        let base = |p: &str| p.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or(p).to_string();
        for caminho in used.iter().map(|p| p.path.clone()).chain(agents.iter().filter_map(|a| a.project.clone())) {
            if !caminho.is_empty() && seen.insert(caminho.clone()) {
                projetos.push(serde_json::json!({ "nome": base(&caminho), "caminho": caminho }));
            }
        }
        serde_json::json!({ "rotinas": list, "projetos": projetos })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: i64 = 3600;

    fn utc(y: i64, m: u32, d: u32, h: i64, min: i64) -> i64 {
        days_from_civil(y, m, d) * DAY + h * H + min * 60
    }

    /// São Paulo hoje: -3 h, sem horário de verão.
    fn sp(_: i64) -> i64 {
        -3 * H
    }

    fn tokyo(_: i64) -> i64 {
        9 * H
    }

    /// Nova York em 2026: verão de 8/3 às 2h (7h UTC) a 1/11 às 2h (6h UTC).
    fn ny(t: i64) -> i64 {
        if t >= utc(2026, 3, 8, 7, 0) && t < utc(2026, 11, 1, 6, 0) { -4 * H } else { -5 * H }
    }

    fn when(tipo: Kind, hora: u32, minuto: u32) -> When {
        When { tipo, hora, minuto, dias: vec![], data: None }
    }

    #[test]
    fn datas_de_ida_e_volta() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(civil_from_days(days_from_civil(2028, 2, 29)), (2028, 2, 29));
        assert_eq!(weekday(days_from_civil(2026, 12, 18)), 5, "18/12/2026 é sexta");
        assert_eq!(parse_date("2026-02-31"), None);
        assert_eq!(parse_date("2026-12-25"), Some(days_from_civil(2026, 12, 25)));
    }

    #[test]
    fn dias_uteis_pulam_o_fim_de_semana() {
        let w = when(Kind::Uteis, 9, 0);
        // Sexta, 18/12/2026, 10h em São Paulo: a próxima é segunda, 21/12, 9h (12h UTC).
        let friday = utc(2026, 12, 18, 13, 0);
        assert_eq!(w.next_after(friday, &sp), Some(utc(2026, 12, 21, 12, 0)));
        // Sexta às 8h ainda pega a sexta.
        assert_eq!(w.next_after(utc(2026, 12, 18, 11, 0), &sp), Some(utc(2026, 12, 18, 12, 0)));
    }

    #[test]
    fn semanal_e_virada_de_mes_e_ano() {
        let daily = when(Kind::Diaria, 9, 0);
        assert_eq!(daily.next_after(utc(2027, 1, 31, 13, 0), &sp), Some(utc(2027, 2, 1, 12, 0)));
        assert_eq!(daily.next_after(utc(2026, 12, 31, 13, 0), &sp), Some(utc(2027, 1, 1, 12, 0)));
        // Ano bissexto: 28/2 → 29/2 → 1/3.
        assert_eq!(daily.next_after(utc(2028, 2, 28, 13, 0), &sp), Some(utc(2028, 2, 29, 12, 0)));
        let mut mondays = when(Kind::Semanal, 18, 30);
        mondays.dias = vec![1];
        // Quinta, 28/1/2027 → segunda, 1/2/2027, 18h30 em São Paulo.
        assert_eq!(mondays.next_after(utc(2027, 1, 28, 12, 0), &sp), Some(utc(2027, 2, 1, 21, 30)));
        let mut once = when(Kind::UmaVez, 7, 15);
        once.data = Some("2027-03-01".into());
        assert_eq!(once.next_after(utc(2027, 2, 27, 0, 0), &sp), Some(utc(2027, 3, 1, 10, 15)));
        assert_eq!(once.next_after(utc(2027, 3, 1, 10, 15), &sp), None, "uma vez só");
    }

    #[test]
    fn horario_de_verao_hora_que_nao_existe_e_que_repete() {
        // 8/3/2026: 2h30 não existe em Nova York (2h vira 3h). Vale 3h30 EDT = 7h30 UTC.
        let w = when(Kind::Diaria, 2, 30);
        let first = w.next_after(utc(2026, 3, 8, 0, 0), &ny).unwrap();
        assert_eq!(first, utc(2026, 3, 8, 7, 30));
        // No dia seguinte, 2h30 EDT = 6h30 UTC: 23 h depois, não 24.
        assert_eq!(w.next_after(first, &ny), Some(utc(2026, 3, 9, 6, 30)));
        // 1/11/2026: 1h30 acontece duas vezes. Roda só na primeira (EDT, 5h30 UTC).
        let w = when(Kind::Diaria, 1, 30);
        let first = w.next_after(utc(2026, 11, 1, 0, 0), &ny).unwrap();
        assert_eq!(first, utc(2026, 11, 1, 5, 30));
        assert_eq!(w.next_after(first, &ny), Some(utc(2026, 11, 2, 6, 30)), "não repete às 1h30 EST");
        // Fora das trocas, 9h segue a hora local nos dois lados.
        let nine = when(Kind::Diaria, 9, 0);
        assert_eq!(nine.next_after(utc(2026, 3, 7, 15, 0), &ny), Some(utc(2026, 3, 8, 13, 0)));
        assert_eq!(nine.next_after(utc(2026, 3, 6, 15, 0), &ny), Some(utc(2026, 3, 7, 14, 0)));
    }

    #[test]
    fn fuso_muda_a_hora_utc() {
        let w = when(Kind::Diaria, 9, 0);
        let t = utc(2026, 12, 18, 0, 0);
        assert_eq!(w.next_after(t, &sp), Some(utc(2026, 12, 18, 12, 0)));
        // Em Tóquio, 9h do dia 18 já passou à meia-noite UTC (9h locais): vai para o dia 19.
        assert_eq!(w.next_after(t, &tokyo), Some(utc(2026, 12, 19, 0, 0)));
    }

    #[test]
    fn disparo_perdido_roda_no_mesmo_dia_e_pula_depois() {
        let w = when(Kind::Diaria, 9, 0);
        let base = utc(2026, 12, 18, 11, 0); // 8h em São Paulo
        assert_eq!(due(&w, base, utc(2026, 12, 18, 11, 30), &sp), Due::Nothing);
        assert_eq!(due(&w, base, utc(2026, 12, 18, 12, 2), &sp), Due::Run(false), "na hora");
        assert_eq!(due(&w, base, utc(2026, 12, 18, 15, 0), &sp), Due::Run(true), "atrasada, mesmo dia");
        // Dormiu das 8h até as 8h do dia seguinte: o disparo de ontem passou do dia.
        assert_eq!(due(&w, base, utc(2026, 12, 19, 11, 0), &sp), Due::Skip);
        // Voltou depois das 9h do dia seguinte: roda uma vez só (a de hoje).
        assert_eq!(due(&w, base, utc(2026, 12, 19, 13, 0), &sp), Due::Run(true));
    }

    fn store(name: &str) -> Routines {
        let dir = std::env::temp_dir().join(format!("oficina-rotinas-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Routines::open(dir.join("rotinas.json"))
    }

    fn routine(id: &str, quando: When, base: i64) -> Routine {
        Routine {
            id: id.into(),
            agente: Some("a1".into()),
            equipe: None,
            instrucao: "revisar PRs".into(),
            projeto: None,
            quando,
            pode_alterar: false,
            pausada: false,
            motivo: None,
            encerrada: false,
            criada: base as u64,
            base,
            ultima: None,
            falhas_seguidas: 0,
        }
    }

    #[test]
    fn agendador_dorme_ate_o_proximo_e_pausa_nao_dispara() {
        let s = store("plano");
        let base = utc(2026, 12, 18, 11, 0);
        s.insert(routine("r1", when(Kind::Diaria, 9, 0), base)).unwrap();
        s.insert(routine("r2", when(Kind::Diaria, 10, 30), base)).unwrap();
        let p = s.plan(base, &sp);
        assert!(p.fire.is_empty());
        assert_eq!(p.next, Some(utc(2026, 12, 18, 12, 0)), "o mais cedo de todos");
        // Pausada: não dispara, e retomar depois não roda o que passou.
        s.update("r1", |r| r.pausada = true);
        let p = s.plan(utc(2026, 12, 18, 12, 1), &sp);
        assert!(p.fire.is_empty());
        assert_eq!(p.next, Some(utc(2026, 12, 18, 13, 30)), "só a r2 conta");
        s.update("r1", |r| r.pausada = false);
        let p = s.plan(utc(2026, 12, 18, 12, 5), &sp);
        assert!(p.fire.is_empty(), "a pausa não acumula disparos");
        // Na hora da r2, ela dispara; uma olhada logo depois não repete.
        let at = utc(2026, 12, 18, 13, 30);
        assert_eq!(s.plan(at, &sp).fire, vec![("r2".to_string(), false)]);
        assert!(s.plan(at + 5, &sp).fire.is_empty());
        // Guardou: abrir de novo lê o mesmo.
        assert_eq!(Routines::open(s.path.clone()).all(), s.all());
    }

    #[test]
    fn ligado_no_dia_seguinte_pula_e_anota() {
        let s = store("pulo");
        let base = utc(2026, 12, 18, 11, 0);
        s.insert(routine("r1", when(Kind::Diaria, 9, 0), base)).unwrap();
        let p = s.plan(utc(2026, 12, 19, 11, 0), &sp);
        assert_eq!(p.skipped, vec!["r1".to_string()]);
        assert!(p.fire.is_empty());
        assert_eq!(s.get("r1").unwrap().ultima.unwrap().resultado, "pulada");
    }

    #[test]
    fn uma_vez_encerra_depois_de_rodar() {
        let s = store("uma");
        let mut w = when(Kind::UmaVez, 9, 0);
        w.data = Some("2026-12-18".into());
        s.insert(routine("r1", w, utc(2026, 12, 18, 11, 0))).unwrap();
        let p = s.plan(utc(2026, 12, 18, 12, 0), &sp);
        assert_eq!(p.fire.len(), 1);
        assert!(s.get("r1").unwrap().encerrada);
        assert_eq!(p.next, None);
    }

    #[test]
    fn limites_de_rotinas_e_de_trabalhos() {
        let s = store("limite");
        for i in 0..MAX_ROUTINES {
            s.insert(routine(&format!("r{i}"), when(Kind::Diaria, 9, 0), 0)).unwrap();
        }
        let e = s.insert(routine("x", when(Kind::Diaria, 9, 0), 0)).unwrap_err();
        assert!(e.contains(&MAX_ROUTINES.to_string()), "{e}");
        assert!(room(MAX_MISSIONS - 2, 1).is_ok());
        let e = room(MAX_MISSIONS - 1, 1).unwrap_err();
        assert!(e.contains(&MAX_MISSIONS.to_string()), "{e}");
    }

    #[test]
    fn fadiga_pausa_depois_de_falhas_seguidas() {
        let mut r = routine("r1", when(Kind::Diaria, 9, 0), 0);
        r.ultima = Some(Run { resultado: "rodando".into(), ..Default::default() });
        for _ in 0..MAX_FAILS - 1 {
            assert!(!r.finished(Status::Failed, 1));
        }
        assert!(!r.finished(Status::Cancelled, 1), "cancelar não conta");
        assert!(r.finished(Status::Failed, 1));
        assert!(r.pausada && r.motivo.as_deref().unwrap().contains(&MAX_FAILS.to_string()));
        let mut r = routine("r2", when(Kind::Diaria, 9, 0), 0);
        r.finished(Status::Failed, 1);
        r.finished(Status::Done, 1);
        assert_eq!(r.falhas_seguidas, 0, "um sucesso zera");
    }

    #[test]
    fn horario_invalido_e_recusado() {
        assert!(when(Kind::Diaria, 24, 0).check().is_err());
        assert!(when(Kind::Semanal, 9, 0).check().is_err());
        assert!(when(Kind::UmaVez, 9, 0).check().is_err());
        let mut w = when(Kind::Semanal, 9, 0);
        w.dias = vec![1, 3];
        assert!(w.check().is_ok());
    }

    #[test]
    fn tarefa_da_rotina_leva_pasta_e_modo() {
        let s = store("modo");
        s.start_run("t1", Live { routine: "r1".into(), conversation: "c1".into(), dir: Some(PathBuf::from("/proj")), read_only: true });
        assert_eq!(s.run_mode("t1", None), (Some(PathBuf::from("/proj")), true));
        // Repasse numa equipe: outra tarefa, mesma conversa.
        assert!(s.owns("t2", Some("c1")));
        assert_eq!(s.run_mode("t3", Some("c9")), (None, false));
        assert_eq!(s.in_flight(), 1);
        s.end_run("t1");
        assert!(!s.owns("t1", Some("c1")));
    }

    #[test]
    fn relogio_que_pula_acorda_o_agendador() {
        let s = store("relogio");
        s.clock_check();
        // Finge que a última olhada foi há 10 min no relógio da parede, mas agora no monotônico.
        s.seen.lock().unwrap().as_mut().unwrap().wall -= 600;
        s.clock_check();
        let woke = s.wake.notified();
        tokio::pin!(woke);
        assert!(woke.as_mut().enable(), "o pulo deixou um aviso guardado");
    }
}
