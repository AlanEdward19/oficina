//! Presença dos agentes: quem está trabalhando, esperando sua aprovação, acabou
//! ou falhou agora. É o que a ilha (no topo da tela) e a Dock mostram.
//!
//! O estado sai das tarefas: nada novo é gravado. Cada agente da fábrica é um,
//! e a própria Faísca (`faisca`) é a dona das conversas sem agente. `GET
//! /v1/agents` dá a foto inteira; o evento `agent` no `/v1/events` só avisa
//! que um deles mudou, para quem quer reagir na hora.

use crate::factory::{Agent, Mission};
use crate::store::{Status, Task};
use serde::Serialize;

/// O id da Faísca na lista.
pub const FAISCA: &str = "faisca";
/// Por quanto tempo "concluído" e "falhou" ficam à vista antes de voltar a ocioso.
pub const RECENT_MS: u64 = 10 * 60 * 1000;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AgentPresence {
    pub id: String,
    pub nome: String,
    pub papel: String,
    /// ocioso, trabalhando, aguardando_aprovacao, concluido ou falhou.
    pub estado: &'static str,
    /// A tarefa que define o estado (a que espera aprovação, a que roda, a última).
    pub tarefa_id: Option<String>,
    /// O começo do pedido, para a ilha dizer no que ele está.
    pub tarefa: Option<String>,
    /// Etapa da missão (Investigar, Propor, Executar, Verificar).
    pub etapa: Option<String>,
    /// De 0 a 1, pelas etapas da missão.
    pub progresso: Option<f32>,
    pub conversa: Option<String>,
    /// Identidade visual: a cor (hex) e o monograma (a inicial do nome), os
    /// mesmos do Mac (`AgentAvatar` em `Theme.swift`). Sem emoji.
    pub cor: String,
    pub monograma: String,
    /// Quando o estado mudou (ms).
    pub ts: u64,
    /// Quantas tarefas seguidas falharam (um sucesso zera; cancelar não conta).
    pub falhas_seguidas: u32,
    /// Regra de fadiga: só a primeira falha depois de um sucesso pede atenção.
    /// As seguintes ficam no contador, sem aviso novo.
    pub avisar: bool,
    /// Tokens que as tarefas dele gastaram na janela da sessão (5 h).
    pub tokens: u64,
    /// Quanto do limite da sessão ele gastou (%), se o limite já foi lido.
    pub uso: Option<f32>,
    /// O que espera a pessoa: `{ id, action, agent, project, scopes }`.
    /// Responda com `POST /v1/approvals/{id}`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approval: Option<crate::approvals::Request>,
}

/// Falhas seguidas, da mais nova para trás, até o último sucesso.
pub fn fail_streak(tasks: &[&Task]) -> u32 {
    let mut done: Vec<&Task> = tasks.iter().copied().filter(|t| matches!(t.status, Status::Done | Status::Failed)).collect();
    done.sort_by_key(|t| std::cmp::Reverse(t.updated_at));
    done.iter().take_while(|t| t.status == Status::Failed).count() as u32
}

/// As cores dos agentes, as mesmas do Mac (`agentHues` em `Theme.swift`).
const COLORS: [&str; 8] = ["#ff7a59", "#ff5c8a", "#b56cff", "#5b8cff", "#22b8cf", "#20c997", "#94d82d", "#fcc419"];
/// A cor da Faísca (o corpo dela, como no pet).
pub const FAISCA_COLOR: &str = "#ff9e29";

/// A cor de um agente pelo nome: sempre a mesma, aqui e no Mac.
pub fn color(name: &str) -> &'static str {
    let h = name.to_lowercase().bytes().fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619));
    COLORS[(h >> 3) as usize % COLORS.len()]
}

/// O monograma: a inicial do nome, em maiúscula.
pub fn monogram(name: &str) -> String {
    name.trim().chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().collect()).unwrap_or_else(|| "?".into())
}

fn short(text: &str) -> String {
    let line = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
    let mut s: String = line.chars().take(80).collect();
    if line.chars().count() > 80 {
        s.push('…');
    }
    s
}

/// O estado de um agente pelas tarefas dele (`tasks`, em qualquer ordem).
pub fn derive(id: &str, nome: &str, papel: &str, mission: Option<&Mission>, tasks: &[&Task], now: u64) -> AgentPresence {
    let latest = |pick: &dyn Fn(&Task) -> bool| tasks.iter().copied().filter(|t| pick(t)).max_by_key(|t| t.updated_at);
    let (estado, task) = if let Some(t) = latest(&|t| t.status == Status::AwaitingApproval) {
        ("aguardando_aprovacao", Some(t))
    } else if let Some(t) = latest(&|t| matches!(t.status, Status::Running | Status::Queued)) {
        ("trabalhando", Some(t))
    } else {
        match latest(&|_| true) {
            Some(t) if now.saturating_sub(t.updated_at) <= RECENT_MS && t.status == Status::Done => ("concluido", Some(t)),
            Some(t) if now.saturating_sub(t.updated_at) <= RECENT_MS && t.status == Status::Failed => ("falhou", Some(t)),
            last => ("ocioso", last),
        }
    };
    let live = mission.filter(|m| m.status == "rodando" || m.status == "aguardando");
    let falhas_seguidas = fail_streak(tasks);
    AgentPresence {
        id: id.into(),
        nome: nome.into(),
        papel: papel.into(),
        estado,
        tarefa_id: task.filter(|_| estado != "ocioso").map(|t| t.id.clone()),
        tarefa: task.filter(|_| estado != "ocioso").map(|t| short(&t.text)),
        etapa: live.and_then(|m| crate::factory::stage_name(m.stage)).map(String::from),
        progresso: live.map(|m| m.stage as f32 / crate::factory::STAGE_COUNT as f32),
        conversa: task.and_then(|t| t.conversation.clone()),
        cor: if id == FAISCA { FAISCA_COLOR.into() } else { color(nome).into() },
        monograma: monogram(nome),
        ts: task.map(|t| t.updated_at).unwrap_or(0),
        falhas_seguidas,
        avisar: estado == "aguardando_aprovacao" || (estado == "falhou" && falhas_seguidas == 1),
        tokens: 0,
        uso: None,
        approval: task.filter(|_| estado == "aguardando_aprovacao").and_then(|t| t.approval.clone().or_else(|| crate::approvals::task_request(t, id, nome))),
    }
}

/// Todos: a Faísca primeiro, depois os agentes da fábrica.
pub fn all(agents: &[Agent], tasks: &[Task], now: u64) -> Vec<AgentPresence> {
    let own: Vec<&Task> = tasks.iter().filter(|t| t.agent.is_none()).collect();
    let mut out = vec![derive(FAISCA, "Faísca", "assistente", None, &own, now)];
    for a in agents {
        let mine: Vec<&Task> = tasks.iter().filter(|t| t.agent.as_deref() == Some(a.id.as_str())).collect();
        out.push(derive(&a.id, &a.name, &a.role, a.mission.as_ref(), &mine, now));
    }
    out
}

/// A presença de um só (o dono da tarefa que mudou).
pub fn one(id: &str, agents: &[Agent], tasks: &[Task], now: u64) -> Option<AgentPresence> {
    if id == FAISCA {
        let own: Vec<&Task> = tasks.iter().filter(|t| t.agent.is_none()).collect();
        return Some(derive(FAISCA, "Faísca", "assistente", None, &own, now));
    }
    let a = agents.iter().find(|a| a.id == id)?;
    let mine: Vec<&Task> = tasks.iter().filter(|t| t.agent.as_deref() == Some(id)).collect();
    Some(derive(&a.id, &a.name, &a.role, a.mission.as_ref(), &mine, now))
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

impl crate::engine::Engine {
    /// A foto de todos agora.
    pub fn crew(&self) -> Vec<AgentPresence> {
        let (tasks, now) = (self.store.list(), now_ms());
        let mut out = all(&self.factory.agents(), &tasks, now);
        // O custo de cada um: os tokens das tarefas dele na janela da sessão.
        let (percent, window) = self.session_use();
        let from = now.saturating_sub(crate::custo::SESSION_MS);
        for p in &mut out {
            let mine = tasks.iter().filter(|t| t.agent.as_deref().unwrap_or(FAISCA) == p.id).map(|t| t.id.as_str());
            p.tokens = self.costs.since(mine, from);
            p.uso = crate::custo::share(p.tokens, window, percent);
        }
        out
    }

    /// Escuta as tarefas e avisa (`agent`) quando o estado de alguém muda.
    pub async fn crew_loop(self: std::sync::Arc<Self>) {
        use tokio::sync::broadcast::error::RecvError;
        let mut rx = self.store.tx.subscribe();
        let mut last: std::collections::HashMap<String, (String, Option<String>, Option<String>, Option<String>)> = Default::default();
        loop {
            match rx.recv().await {
                Ok(crate::store::Event::Task { task }) => {
                    let id = task.agent.clone().unwrap_or_else(|| FAISCA.into());
                    let Some(p) = one(&id, &self.factory.agents(), &self.store.list(), now_ms()) else { continue };
                    let key = (p.estado.to_string(), p.tarefa_id.clone(), p.etapa.clone(), p.approval.as_ref().map(|a| a.id.clone()));
                    if last.get(&id) != Some(&key) {
                        last.insert(id, key);
                        let _ = self.store.tx.send(crate::store::Event::Agent { agent: p });
                    }
                }
                Ok(_) | Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => break,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Target;

    fn task(id: &str, status: Status, at: u64) -> Task {
        Task {
            id: id.into(),
            text: format!("pedido {id}\nmais texto"),
            target: Target::Chat,
            machine: None,
            agent: None,
            model: None,
            conversation: Some("c1".into()),
            kind: None,
            prompt: None,
            window: None,
            status,
            output: String::new(),
            url: None,
            error: None,
            approval: None,
            created_at: at,
            updated_at: at,
        }
    }

    #[test]
    fn estado_vem_das_tarefas() {
        let now = 1_000_000;
        let done = task("t1", Status::Done, now - 1000);
        let run = task("t2", Status::Running, now - 500);
        let wait = task("t3", Status::AwaitingApproval, now - 2000);
        let p = derive("a1", "Ana", "Testes", None, &[&done, &run, &wait], now);
        assert_eq!((p.estado, p.tarefa_id.as_deref()), ("aguardando_aprovacao", Some("t3")));
        assert_eq!(p.tarefa.as_deref(), Some("pedido t3"));
        assert_eq!((p.monograma.as_str(), p.uso), ("A", None));
        let p = derive("a1", "Ana", "", None, &[&done, &run], now);
        assert_eq!(p.estado, "trabalhando");
        let p = derive("a1", "Ana", "", None, &[&done], now);
        assert_eq!(p.estado, "concluido");
        let p = derive("a1", "Ana", "", None, &[&done], now + RECENT_MS + 1001);
        assert_eq!((p.estado, p.tarefa_id), ("ocioso", None));
        let failed = task("t4", Status::Failed, now);
        assert_eq!(derive("a1", "Ana", "", None, &[&done, &failed], now).estado, "falhou");
        assert_eq!(derive("a1", "Ana", "", None, &[], now).estado, "ocioso");
    }

    #[test]
    fn falha_repetida_avisa_uma_vez() {
        let now = 1_000_000;
        let ok = task("t0", Status::Done, now - 10_000);
        let fails: Vec<Task> = (1..=5).map(|i| task(&format!("f{i}"), Status::Failed, now - 10_000 + i * 1000)).collect();
        let mut all: Vec<&Task> = vec![&ok];
        let mut avisos = 0;
        for f in &fails {
            all.push(f);
            let p = derive("a1", "Ana", "", None, &all, now);
            assert_eq!(p.estado, "falhou");
            avisos += p.avisar as u32;
        }
        // 5 falhas seguidas: 1 aviso só, e o contador mostra as 5.
        assert_eq!(avisos, 1);
        assert_eq!(derive("a1", "Ana", "", None, &all, now).falhas_seguidas, 5);
        // Cancelar não conta como sucesso nem como falha.
        let cancel = task("c1", Status::Cancelled, now - 1);
        all.push(&cancel);
        assert_eq!(fail_streak(&all), 5);
        // Um sucesso zera; a próxima falha avisa de novo.
        let ok2 = task("t9", Status::Done, now);
        let f6 = task("f6", Status::Failed, now + 1);
        all.push(&ok2);
        assert_eq!(fail_streak(&all), 0);
        all.push(&f6);
        let p = derive("a1", "Ana", "", None, &all, now + 1);
        assert!(p.avisar);
        assert_eq!(p.falhas_seguidas, 1);
    }

    #[test]
    fn missao_diz_a_etapa() {
        let m = Mission { goal: "g".into(), stage: 2, status: "aguardando".into(), ..Default::default() };
        let wait = task("t1", Status::AwaitingApproval, 10);
        let p = derive("a1", "Ana", "", Some(&m), &[&wait], 10);
        assert_eq!(p.etapa.as_deref(), Some("Executar"));
        assert_eq!(p.progresso, Some(0.5));
        let m = Mission { status: "concluida".into(), ..m };
        assert_eq!(derive("a1", "Ana", "", Some(&m), &[&wait], 10).etapa, None);
    }

    #[test]
    fn cor_e_a_mesma_para_o_mesmo_agente() {
        assert_eq!(color("a12"), color("a12"));
        assert!(COLORS.contains(&color("qualquer")));
        // Pelo nome, sem diferença de maiúsculas, como no Mac.
        assert_eq!(color("Bia"), color("bia"));
        assert_eq!(monogram(" bia"), "B");
        assert_eq!(monogram("élcio"), "É");
        assert_eq!(monogram("@@"), "?");
    }
}
