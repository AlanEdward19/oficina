//! Aprovações por nome de ação (#17). Pagar, apagar, enviar, compartilhar,
//! publicar e push sempre perguntam, reconhecidos pelo NOME da ferramenta ou
//! do comando (`git push`, `rm`, `mcp__x__send_email`), nunca pelo conteúdo.
//!
//! Como chega aqui: o agente roda com `--permission-prompt-tool`, apontando
//! para um MCP servido pelo próprio núcleo (`POST /mcp/{senha}`). O Claude Code
//! só chama essa ferramenta quando a ação NÃO está liberada (lista do agente,
//! `acceptEdits`); as ferramentas normais nunca passam por aqui, então não há
//! I/O novo por ferramenta. Regras `ask` (`--settings`) fazem as ações sensíveis
//! perguntarem mesmo que alguma lista as libere. O que não é sensível e não está
//! liberado continua negado, como antes.
//!
//! Respostas: uma vez, nesta conversa, sempre (agente + ação + projeto exatos,
//! com prazo opcional) ou recusar. A consulta são dois `HashMap`/`HashSet`: O(1).
//! Limitações em `docs/APROVACOES.md`.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tokio::sync::oneshot;

/// As categorias e as palavras que as reconhecem no nome (inglês e português).
const VERBS: [(&str, &[&str]); 6] = [
    ("pagar", &["pay", "payment", "payments", "charge", "checkout", "purchase", "buy", "transfer", "refund", "pagar", "pagamento", "comprar", "transferir"]),
    ("apagar", &["delete", "remove", "rm", "rmdir", "del", "erase", "destroy", "drop", "purge", "trash", "wipe", "unlink", "shred", "clean", "apagar", "excluir", "remover"]),
    ("enviar", &["send", "sendmail", "reply", "forward", "upload", "scp", "sftp", "enviar", "responder", "encaminhar"]),
    ("compartilhar", &["share", "invite", "grant", "compartilhar", "convidar"]),
    ("publicar", &["publish", "post", "tweet", "deploy", "release", "comment", "publicar", "postar"]),
    ("push", &["push"]),
];

/// Comandos cujo nome sozinho não traz o verbo (`create` é comum demais).
const COMMANDS: [(&str, &str); 6] = [
    ("gh pr create", "publicar"),
    ("gh pr merge", "publicar"),
    ("gh issue create", "publicar"),
    ("gh repo create", "publicar"),
    ("gh gist create", "compartilhar"),
    ("gh workflow run", "publicar"),
];

/// Regras `ask` passadas ao Claude Code: perguntam mesmo que o usuário tenha
/// liberado o comando nos ajustes dele. Só cobrem os comandos desta lista.
const ASK_BASH: [&str; 23] = [
    "git push", "git rm", "git clean", "rm", "rmdir", "del", "shred", "unlink", "scp", "sftp",
    "gh pr create", "gh pr merge", "gh pr comment", "gh issue create", "gh issue comment", "gh issue delete",
    "gh release create", "gh release delete", "gh repo create", "gh repo delete", "gh gist create", "npm publish", "cargo publish",
];
const ASK_POWERSHELL: [&str; 5] = ["Remove-Item", "Send-MailMessage", "Publish-Module", "git push", "rm"];

/// Programas que repassam o comando para outro: o nome que vale é o seguinte.
const WRAPPERS: [&str; 9] = ["sudo", "env", "nohup", "time", "nice", "command", "exec", "xargs", "doas"];

/// Quantos subcomandos fazem parte do nome (`git push`, `gh pr create`).
/// O resto da linha (arquivos, mensagens, endereços) é conteúdo e fica de fora.
fn depth(program: &str, first: &str) -> usize {
    match program {
        "git" | "npm" | "pnpm" | "yarn" | "cargo" | "kubectl" | "twine" | "vercel" | "netlify" | "heroku" | "fly" | "flyctl" | "winget" | "choco" => 1,
        "gh" => 2,
        "aws" => 2,
        "docker" | "podman" if ["image", "container", "volume", "network", "system", "builder", "buildx", "compose", "context", "plugin", "secret", "config", "service", "stack", "manifest"].contains(&first) => 2,
        "docker" | "podman" => 1,
        _ => 0,
    }
}

pub const SCOPES: [&str; 3] = ["once", "conversation", "always"];
/// Quanto a pergunta espera por uma resposta antes de recusar sozinha.
pub const WAIT: std::time::Duration = std::time::Duration::from_secs(30 * 60);

/// Uma ação sensível reconhecida.
#[derive(Clone, Debug, PartialEq)]
pub struct Action {
    /// O nome que conta (`git push`, `rm`, `mcp__mail__send_email`).
    pub name: String,
    pub category: &'static str,
}

/// As palavras de um nome: separa `__`, `_`, `-`, `.`, espaços e camelCase.
fn words(name: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut prev_lower = false;
    for c in name.chars() {
        if !c.is_alphanumeric() {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            prev_lower = false;
            continue;
        }
        if c.is_uppercase() && prev_lower && !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
        prev_lower = c.is_lowercase() || c.is_ascii_digit();
        cur.extend(c.to_lowercase());
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// A categoria de um nome, se ele for sensível.
pub fn category(name: &str) -> Option<&'static str> {
    let lower = name.to_lowercase();
    if let Some((_, c)) = COMMANDS.iter().find(|(cmd, _)| lower == *cmd) {
        return Some(c);
    }
    let ws = words(name);
    VERBS.iter().find(|(_, vs)| ws.iter().any(|w| vs.contains(&w.as_str()))).map(|(c, _)| *c)
}

/// Divide uma linha de shell nos comandos dela (`&&`, `||`, `;`, `|`, `&`,
/// quebra de linha, `$( )`, crases e chaves), respeitando aspas. Devolve as
/// palavras de cada comando.
fn commands(line: &str) -> Vec<Vec<String>> {
    let mut out = Vec::new();
    let (mut seg, mut word) = (Vec::new(), String::new());
    let mut quote: Option<char> = None;
    let flush_word = |seg: &mut Vec<String>, word: &mut String| {
        if !word.is_empty() {
            seg.push(std::mem::take(word));
        }
    };
    for c in line.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => word.push(c),
            (None, '\'' | '"') => quote = Some(c),
            (None, ';' | '&' | '|' | '\n' | '(' | ')' | '`' | '{' | '}') => {
                flush_word(&mut seg, &mut word);
                if !seg.is_empty() {
                    out.push(std::mem::take(&mut seg));
                }
            }
            (None, c) if c.is_whitespace() => flush_word(&mut seg, &mut word),
            (None, c) => word.push(c),
        }
    }
    flush_word(&mut seg, &mut word);
    if !seg.is_empty() {
        out.push(seg);
    }
    out
}

/// O nome de um comando: o programa (sem pasta nem `.exe`) e os subcomandos
/// que fazem parte dele. Argumentos ficam de fora.
fn command_name(ws: &[String]) -> Option<String> {
    // `FOO=1 git push`, `sudo rm`, `xargs rm`: o nome é o do programa de verdade.
    let mut i = 0;
    while let Some(w) = ws.get(i) {
        if w.contains('=') || w.starts_with('-') || w == "$" || WRAPPERS.contains(&program(w).as_str()) {
            i += 1;
        } else {
            break;
        }
    }
    let prog = program(ws.get(i)?);
    if prog.is_empty() {
        return None;
    }
    let mut name = prog.clone();
    let mut j = i + 1;
    let mut want = None;
    let mut taken = 0;
    while let Some(w) = ws.get(j) {
        j += 1;
        if w.starts_with('-') {
            // `git -C pasta push`, `git -c chave=valor push`: a opção leva um valor.
            if prog == "git" && (w == "-C" || w == "-c") {
                j += 1;
            }
            continue;
        }
        let ok = !w.is_empty() && w.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') && w.chars().next().is_some_and(|c| c.is_ascii_alphabetic());
        if !ok {
            break;
        }
        let max = *want.get_or_insert_with(|| depth(&prog, w));
        if taken >= max {
            break;
        }
        name.push(' ');
        name.push_str(&w.to_lowercase());
        taken += 1;
    }
    Some(name)
}

fn program(w: &str) -> String {
    let base = w.rsplit(['/', '\\']).next().unwrap_or(w);
    let lower = base.to_lowercase();
    lower.strip_suffix(".exe").map(String::from).unwrap_or(lower)
}

/// As ações sensíveis de um pedido de ferramenta, na ordem em que aparecem.
/// `Bash` e `PowerShell`: o nome de cada comando da linha. Outras: o nome da
/// ferramenta. Nada do conteúdo entra no nome.
pub fn actions(tool: &str, input: &Value) -> Vec<Action> {
    let mut out: Vec<Action> = Vec::new();
    let mut add = |name: String| {
        if let Some(category) = category(&name) {
            if !out.iter().any(|a| a.name == name) {
                out.push(Action { name, category });
            }
        }
    };
    if tool == "Bash" || tool == "PowerShell" {
        let line = input["command"].as_str().unwrap_or("");
        for ws in commands(line) {
            if let Some(name) = command_name(&ws) {
                add(name);
            }
        }
    } else {
        add(tool.to_string());
    }
    out
}

/// Uma regra de permissão (`Read`, `Bash(git push *)`) libera algo sensível?
/// Essas saem da lista `--allowedTools`: a pessoa decide na hora.
pub fn rule_is_sensitive(rule: &str) -> bool {
    match rule.split_once('(') {
        Some((tool, rest)) => {
            let inner = rest.trim_end_matches(')').trim_end_matches(":*").trim_end_matches('*');
            !actions(tool, &serde_json::json!({ "command": inner })).is_empty()
        }
        None => category(rule).is_some(),
    }
}

/// O `--settings` com as regras `ask` das ações sensíveis conhecidas.
pub fn ask_settings() -> String {
    let mut ask: Vec<String> = ASK_BASH.iter().map(|c| format!("Bash({c} *)")).collect();
    ask.extend(ASK_BASH.iter().map(|c| format!("Bash({c})")));
    if cfg!(windows) {
        ask.extend(ASK_POWERSHELL.iter().map(|c| format!("PowerShell({c} *)")));
    }
    serde_json::json!({ "permissions": { "ask": ask } }).to_string()
}

/// O que a ilha mostra e responde: `approval: { id, action, agent, project, scopes }`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Request {
    pub id: String,
    /// Nome da ação (`git push`) ou da tarefa (`criar agente`).
    pub action: String,
    /// pagar, apagar, enviar, compartilhar, publicar, push ou tarefa.
    pub category: String,
    /// A ferramenta que pediu (`Bash`); vazio quando é a tarefa inteira.
    #[serde(default)]
    pub tool: String,
    /// Nome do agente (a Faísca quando não há agente).
    pub agent: String,
    pub agent_id: String,
    /// Nome da pasta do projeto.
    #[serde(default)]
    pub project: Option<String>,
    pub scopes: Vec<String>,
}

/// Aprovado para sempre: agente + ação + projeto exatos.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Grant {
    pub id: String,
    pub agent_id: String,
    pub agent: String,
    pub action: String,
    pub category: String,
    /// Caminho do projeto (a chave). `project_name` é só para mostrar.
    pub project: String,
    #[serde(default)]
    pub project_name: String,
    pub created_at: u64,
    /// Vale até (ms). Sem prazo, até alguém revogar.
    #[serde(default)]
    pub until: Option<u64>,
}

/// A resposta da pessoa.
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub allow: bool,
    pub scope: String,
    pub until: Option<u64>,
}

/// Quem pede, onde: o que define o escopo.
#[derive(Clone, Debug, PartialEq)]
pub struct Who {
    pub task: String,
    pub agent_id: String,
    pub agent: String,
    pub project: String,
    pub conversation: Option<String>,
}

struct Pending {
    request: Request,
    who: Who,
    category: &'static str,
    created: u64,
    tx: oneshot::Sender<Answer>,
}

pub struct Approvals {
    path: PathBuf,
    saved: Mutex<HashMap<String, Grant>>,
    conversation: Mutex<HashSet<String>>,
    pending: Mutex<HashMap<String, Pending>>,
    /// Senha de cada execução de agente → tarefa.
    runs: Mutex<HashMap<String, String>>,
}

fn key(agent: &str, action: &str, project: &str) -> String {
    format!("{agent}\u{1f}{action}\u{1f}{project}")
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

pub fn folder_name(path: &str) -> String {
    Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string())
}

impl Approvals {
    pub fn open(path: PathBuf) -> Self {
        let list: Vec<Grant> = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let now = now_ms();
        let saved = list.into_iter().filter(|g| g.until.is_none_or(|u| u > now)).map(|g| (key(&g.agent_id, &g.action, &g.project), g)).collect();
        Self { path, saved: Mutex::new(saved), conversation: Default::default(), pending: Default::default(), runs: Default::default() }
    }

    fn save(&self, saved: &HashMap<String, Grant>) {
        let mut list: Vec<&Grant> = saved.values().collect();
        list.sort_by_key(|g| g.created_at);
        if let Ok(bytes) = serde_json::to_vec_pretty(&list) {
            let _ = crate::platform::write_private(&self.path, &bytes);
        }
    }

    /// Já liberado? Devolve o escopo que aprovou ("always" ou "conversation").
    pub fn allowed(&self, who: &Who, action: &str, now: u64) -> Option<&'static str> {
        let k = key(&who.agent_id, action, &who.project);
        if self.saved.lock().unwrap().get(&k).is_some_and(|g| g.until.is_none_or(|u| u > now)) {
            return Some("always");
        }
        let conv = who.conversation.as_deref()?;
        self.conversation.lock().unwrap().contains(&format!("{conv}\u{1f}{k}")).then_some("conversation")
    }

    /// Guarda a resposta conforme o escopo. "Sempre" vale só para esta
    /// combinação exata de agente, ação e projeto.
    pub fn grant(&self, who: &Who, action: &str, category: &str, answer: &Answer, now: u64) {
        let k = key(&who.agent_id, action, &who.project);
        match answer.scope.as_str() {
            "conversation" => {
                if let Some(conv) = &who.conversation {
                    self.conversation.lock().unwrap().insert(format!("{conv}\u{1f}{k}"));
                }
            }
            "always" => {
                let mut saved = self.saved.lock().unwrap();
                let id = format!("g{now:x}{:x}", saved.len());
                saved.insert(k, Grant {
                    id,
                    agent_id: who.agent_id.clone(),
                    agent: who.agent.clone(),
                    action: action.into(),
                    category: category.into(),
                    project: who.project.clone(),
                    project_name: folder_name(&who.project),
                    created_at: now,
                    until: answer.until,
                });
                self.save(&saved);
            }
            _ => {}
        }
    }

    /// As aprovadas para sempre que ainda valem, mais nova primeiro.
    pub fn saved(&self, now: u64) -> Vec<Grant> {
        let mut saved = self.saved.lock().unwrap();
        let before = saved.len();
        saved.retain(|_, g| g.until.is_none_or(|u| u > now));
        if saved.len() != before {
            self.save(&saved);
        }
        let mut list: Vec<Grant> = saved.values().cloned().collect();
        list.sort_by_key(|g| std::cmp::Reverse(g.created_at));
        list
    }

    pub fn revoke(&self, id: &str) -> bool {
        let mut saved = self.saved.lock().unwrap();
        let before = saved.len();
        saved.retain(|_, g| g.id != id);
        let gone = saved.len() != before;
        if gone {
            self.save(&saved);
        }
        gone
    }

    pub fn register_run(&self, nonce: &str, task: &str) {
        self.runs.lock().unwrap().insert(nonce.into(), task.into());
    }

    pub fn run_task(&self, nonce: &str) -> Option<String> {
        self.runs.lock().unwrap().get(nonce).cloned()
    }

    pub fn end_run(&self, nonce: &str) {
        self.runs.lock().unwrap().remove(nonce);
    }

    /// Abre uma pergunta e devolve por onde a resposta chega.
    pub fn ask(&self, who: Who, action: &Action, tool: &str, now: u64) -> (Request, oneshot::Receiver<Answer>) {
        let (tx, rx) = oneshot::channel();
        let mut pending = self.pending.lock().unwrap();
        let id = format!("a{now:x}{:x}", pending.len());
        let mut scopes = vec!["once".to_string()];
        if who.conversation.is_some() {
            scopes.push("conversation".into());
        }
        scopes.push("always".into());
        let request = Request {
            id: id.clone(),
            action: action.name.clone(),
            category: action.category.into(),
            tool: tool.into(),
            agent: who.agent.clone(),
            agent_id: who.agent_id.clone(),
            project: Some(folder_name(&who.project)),
            scopes,
        };
        pending.insert(id, Pending { request: request.clone(), who, category: action.category, created: now, tx });
        (request, rx)
    }

    /// Responde uma pergunta aberta: guarda o escopo e acorda quem espera.
    /// Devolve quem pediu e a ação, para o registro.
    pub fn answer(&self, id: &str, answer: Answer, now: u64) -> Result<(Who, Request), &'static str> {
        let p = {
            let mut pending = self.pending.lock().unwrap();
            let p = pending.get(id).ok_or("not_found")?;
            if !p.request.scopes.contains(&answer.scope) {
                return Err("scope");
            }
            pending.remove(id).ok_or("not_found")?
        };
        if answer.allow {
            self.grant(&p.who, &p.request.action, p.category, &answer, now);
        }
        let out = (p.who.clone(), p.request.clone());
        let _ = p.tx.send(answer);
        Ok(out)
    }

    /// Tira a pergunta sem resposta (tempo esgotado ou execução acabou).
    pub fn forget(&self, id: &str) -> Option<(Who, Request)> {
        self.pending.lock().unwrap().remove(id).map(|p| (p.who, p.request))
    }

    pub fn is_pending(&self, id: &str) -> bool {
        self.pending.lock().unwrap().contains_key(id)
    }

    /// A pergunta mais antiga ainda aberta de uma tarefa.
    pub fn pending_for(&self, task: &str) -> Option<Request> {
        self.pending.lock().unwrap().values().filter(|p| p.who.task == task).min_by_key(|p| p.created).map(|p| p.request.clone())
    }

    pub fn pending_list(&self) -> Vec<Request> {
        let mut list: Vec<(u64, Request)> = self.pending.lock().unwrap().values().map(|p| (p.created, p.request.clone())).collect();
        list.sort_by_key(|(c, _)| *c);
        list.into_iter().map(|(_, r)| r).collect()
    }

    /// Ids das perguntas abertas de uma tarefa.
    pub fn pending_ids(&self, task: &str) -> Vec<String> {
        self.pending.lock().unwrap().values().filter(|p| p.who.task == task).map(|p| p.request.id.clone()).collect()
    }
}

/// A pergunta de uma tarefa inteira que espera aprovação (rodar no computador,
/// criar agente, abrir pedido de melhoria, executar o plano da missão): só "uma vez".
pub fn task_request(t: &crate::store::Task, agent_id: &str, agent: &str) -> Option<Request> {
    use crate::store::Target;
    let action = match t.target {
        Target::Machine => "executar no computador",
        Target::NewAgent => "criar agente",
        Target::Request => "abrir pedido de melhoria",
        Target::Agent => "executar o plano",
        _ => return None,
    };
    Some(Request {
        id: t.id.clone(),
        action: action.into(),
        category: "tarefa".into(),
        tool: String::new(),
        agent: agent.into(),
        agent_id: agent_id.into(),
        project: None,
        scopes: vec!["once".into()],
    })
}

// MARK: No núcleo

use crate::engine::Engine;
use crate::store::{Status, Task};
use std::sync::Arc;

/// Enquanto o agente roda: a senha do MCP vale. Ao sair (fim, erro ou
/// cancelamento), a senha some e as perguntas abertas da tarefa também.
pub(crate) struct RunGuard {
    engine: Arc<Engine>,
    nonce: String,
    task: String,
}

impl Drop for RunGuard {
    fn drop(&mut self) {
        let a = &self.engine.approvals;
        a.end_run(&self.nonce);
        for id in a.pending_ids(&self.task) {
            a.forget(&id);
        }
        self.engine.sync_approval(&self.task);
    }
}

impl Engine {
    /// Quem pede numa tarefa: o agente e a pasta onde ele roda (a mesma de
    /// `run_agent`), ou a Faísca no espaço de trabalho.
    pub(crate) fn approval_who(&self, t: &Task) -> Who {
        let workspace = self.paths.workspace();
        let (agent_id, agent, project) = match t.agent.as_deref().and_then(|a| self.factory.agent(a)) {
            Some(a) => {
                let dir = a.project.clone().map(PathBuf::from).filter(|p| p.is_dir()).unwrap_or(workspace);
                (a.id, a.name, dir)
            }
            None => (crate::crew::FAISCA.to_string(), self.factory.settings().name, workspace),
        };
        Who { task: t.id.clone(), agent_id, agent, project: project.to_string_lossy().into_owned(), conversation: t.conversation.clone() }
    }

    /// Liga a pergunta à execução: o MCP da Oficina como `--permission-prompt-tool`
    /// e as regras `ask`. Sem senha (sem números aleatórios), nada é ligado e
    /// o que não está liberado continua negado.
    pub(crate) fn approval_run(self: &Arc<Self>, task: &str, cmd: &mut tokio::process::Command) -> Option<RunGuard> {
        let nonce = crate::config::random_hex(16).ok()?;
        self.approvals.register_run(&nonce, task);
        let port = self.cfg.listen.rsplit(':').next().unwrap_or("7878");
        let mcp = serde_json::json!({ "mcpServers": { "oficina": { "type": "http", "url": format!("http://127.0.0.1:{port}/mcp/{nonce}") } } });
        cmd.args(["--mcp-config", &mcp.to_string(), "--permission-prompt-tool", "mcp__oficina__aprovar", "--settings", &ask_settings()]);
        // A pergunta espera a pessoa: sem o corte de 5 min de chamada MCP parada.
        cmd.env("CLAUDE_CODE_MCP_TOOL_IDLE_TIMEOUT", "0");
        Some(RunGuard { engine: self.clone(), nonce, task: task.into() })
    }

    /// A tarefa mostra a pergunta aberta mais antiga (e espera), ou volta a rodar.
    pub(crate) fn sync_approval(&self, task: &str) {
        let next = self.approvals.pending_for(task);
        let Some(t) = self.store.get(task) else { return };
        if t.approval == next {
            return;
        }
        self.store.update(task, |t| {
            match &next {
                Some(_) if t.status == Status::Running => t.status = Status::AwaitingApproval,
                None if t.status == Status::AwaitingApproval => t.status = Status::Running,
                _ => {}
            }
            t.approval = next;
        });
    }

    /// Uma linha na Atividade: aprovou ou recusou, com o escopo.
    fn record_approval(&self, task: &str, who: &Who, action: &str, resultado: &str, escopo: Option<&str>) {
        let quem = self.store.get(task).map_or("pessoa", |t| self.initiator(&t)).to_string();
        self.audit.record(&crate::audit::Entry {
            ts: now_ms(),
            tarefa: task.into(),
            agente: (who.agent_id != crate::crew::FAISCA).then(|| who.agent_id.clone()),
            ferramenta: action.into(),
            resultado: resultado.into(),
            quem,
            escopo: escopo.map(String::from),
        });
    }

    /// O pedido do `--permission-prompt-tool`. `None`: senha que não vale mais.
    /// O que não é sensível continua negado, como sem a Oficina; o sensível
    /// pergunta, a menos que já esteja liberado no escopo.
    pub async fn decide_tool(self: &Arc<Self>, nonce: &str, tool: &str, input: &Value) -> Option<Result<(), String>> {
        let task = self.approvals.run_task(nonce)?;
        let Some(t) = self.store.get(&task) else { return Some(Err("Tarefa encerrada.".into())) };
        let acts = actions(tool, input);
        if acts.is_empty() {
            return Some(Err(format!("{tool} não está entre as ferramentas liberadas para agentes nesta máquina.")));
        }
        let who = self.approval_who(&t);
        for a in acts {
            if let Some(scope) = self.approvals.allowed(&who, &a.name, now_ms()) {
                self.record_approval(&task, &who, &a.name, "aprovou", Some(scope));
                continue;
            }
            let (req, rx) = self.approvals.ask(who.clone(), &a, tool, now_ms());
            self.sync_approval(&task);
            let answer = tokio::time::timeout(WAIT, rx).await;
            if answer.is_err() && self.approvals.forget(&req.id).is_some() {
                self.record_approval(&task, &who, &a.name, "sem resposta", None);
            }
            self.sync_approval(&task);
            match answer {
                Ok(Ok(ans)) if ans.allow => {}
                Ok(Ok(_)) => return Some(Err(format!("A pessoa recusou: {}. Não tente de novo nem por outro caminho; siga sem essa ação.", a.name))),
                _ => return Some(Err(format!("Ninguém respondeu a tempo. {} não foi feito.", a.name))),
            }
        }
        Some(Ok(()))
    }

    /// `POST /v1/approvals/{id}`. `id` é uma pergunta de ação ou uma tarefa
    /// inteira à espera (essa só aceita "uma vez"). Erro: (status HTTP, motivo).
    pub fn answer_approval(self: &Arc<Self>, id: &str, allow: bool, scope: &str, until: Option<u64>) -> Result<(), (u16, &'static str)> {
        let now = now_ms();
        if !SCOPES.contains(&scope) {
            return Err((400, "escopo desconhecido"));
        }
        if until.is_some_and(|u| u <= now) {
            return Err((400, "prazo já passou"));
        }
        let answer = Answer { allow, scope: scope.into(), until: until.filter(|_| scope == "always") };
        if self.approvals.is_pending(id) {
            let (who, req) = self.approvals.answer(id, answer, now).map_err(|e| if e == "scope" { (400, "escopo não vale para esta pergunta") } else { (404, "pergunta não existe") })?;
            self.record_approval(&who.task, &who, &req.action, if allow { "aprovou" } else { "recusou" }, Some(scope));
            self.sync_approval(&who.task);
            return Ok(());
        }
        let t = self.store.get(id).ok_or((404, "pergunta não existe"))?;
        if t.status != Status::AwaitingApproval || t.approval.is_some() {
            return Err((409, "nada esperando aprovação"));
        }
        if scope != "once" {
            return Err((400, "escopo não vale para esta pergunta"));
        }
        let who = self.approval_who(&t);
        let action = task_request(&t, &who.agent_id, &who.agent).map_or_else(|| "tarefa".to_string(), |r| r.action);
        self.record_approval(id, &who, &action, if allow { "aprovou" } else { "recusou" }, Some(scope));
        if allow {
            self.approve(id).ok_or((409, "nada esperando aprovação"))?;
        } else {
            self.cancel(id);
        }
        Ok(())
    }

    /// Cancelar nega o que a tarefa ainda perguntava (e fica na Atividade).
    pub(crate) fn deny_pending(self: &Arc<Self>, task: &str) {
        for id in self.approvals.pending_ids(task) {
            let _ = self.answer_approval(&id, false, "once", None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn bash(cmd: &str) -> Vec<(String, &'static str)> {
        actions("Bash", &json!({ "command": cmd })).into_iter().map(|a| (a.name, a.category)).collect()
    }

    #[test]
    fn reconhece_pelo_nome_do_comando() {
        assert_eq!(bash("git push origin main"), vec![("git push".into(), "push")]);
        assert_eq!(bash("git -C ../outro push --force"), vec![("git push".into(), "push")]);
        assert_eq!(bash("/usr/bin/git.exe push"), vec![("git push".into(), "push")]);
        assert_eq!(bash("rm -rf build"), vec![("rm".into(), "apagar")]);
        assert_eq!(bash("sudo rm x"), vec![("rm".into(), "apagar")]);
        assert_eq!(bash("find . -name '*.o' | xargs rm"), vec![("rm".into(), "apagar")]);
        assert_eq!(bash("gh pr create --title 'x'"), vec![("gh pr create".into(), "publicar")]);
        assert_eq!(bash("npm publish"), vec![("npm publish".into(), "publicar")]);
        assert_eq!(bash("docker image rm abc"), vec![("docker image rm".into(), "apagar")]);
        assert_eq!(bash("scp a.txt host:/tmp"), vec![("scp".into(), "enviar")]);
        assert_eq!(actions("PowerShell", &json!({ "command": "Remove-Item C:\\x -Recurse" }))[0].category, "apagar");
    }

    #[test]
    fn nunca_pelo_conteudo() {
        // O verbo aparece só nos argumentos: não é a ação.
        assert!(bash("git commit -m 'push e rm depois'").is_empty());
        assert!(bash("echo delete send pay").is_empty());
        assert!(bash("ls push").is_empty());
        assert!(bash("cat rm.txt").is_empty());
        assert!(bash("git status").is_empty());
        assert!(actions("Read", &json!({ "file_path": "/delete/send.txt" })).is_empty());
        assert!(actions("WebFetch", &json!({ "url": "https://x/pay" })).is_empty());
        // O nome guardado não leva argumento nenhum.
        assert_eq!(bash("git push https://token@host/repo"), vec![("git push".into(), "push")]);
    }

    #[test]
    fn comandos_juntos_e_escondidos() {
        assert_eq!(bash("cd x && git push"), vec![("git push".into(), "push")]);
        assert_eq!(bash("git status; rm a"), vec![("rm".into(), "apagar")]);
        assert_eq!(bash("echo $(git push)"), vec![("git push".into(), "push")]);
        assert_eq!(bash("git add . && git push && rm -f x"), vec![("git push".into(), "push"), ("rm".into(), "apagar")]);
        // `|` dentro de aspas não divide.
        assert!(bash("git log --format='%h | rm'").is_empty());
    }

    #[test]
    fn ferramentas_pelo_nome() {
        let cat = |n: &str| category(n);
        assert_eq!(cat("mcp__gmail__send_email"), Some("enviar"));
        assert_eq!(cat("mcp__stripe__createPayment"), Some("pagar"));
        assert_eq!(cat("mcp__drive__share_file"), Some("compartilhar"));
        assert_eq!(cat("mcp__x__publishPost"), Some("publicar"));
        assert_eq!(cat("mcp__fs__delete_file"), Some("apagar"));
        assert_eq!(cat("mcp__github__push_files"), Some("push"));
        assert_eq!(cat("Read"), None);
        assert_eq!(cat("Edit"), None);
        assert_eq!(cat("mcp__gmail__list_messages"), None);
        assert_eq!(cat("mcp__docs__read_payload"), None, "palavra inteira, não pedaço");
    }

    #[test]
    fn regras_sensiveis_saem_da_lista() {
        assert!(rule_is_sensitive("Bash(git push *)"));
        assert!(rule_is_sensitive("Bash(rm:*)"));
        assert!(rule_is_sensitive("mcp__mail__send"));
        assert!(!rule_is_sensitive("Bash(git status *)"));
        assert!(!rule_is_sensitive("Read"));
        let s: Value = serde_json::from_str(&ask_settings()).unwrap();
        assert!(s["permissions"]["ask"].as_array().unwrap().iter().any(|r| r == "Bash(git push *)"));
    }

    fn store(name: &str) -> (Approvals, PathBuf) {
        let dir = std::env::temp_dir().join(format!("oficina-aprov-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("aprovacoes.json");
        (Approvals::open(path.clone()), dir)
    }

    fn who(agent: &str, project: &str, conv: Option<&str>) -> Who {
        Who { task: "t1".into(), agent_id: agent.into(), agent: agent.into(), project: project.into(), conversation: conv.map(String::from) }
    }

    fn allow(scope: &str) -> Answer {
        Answer { allow: true, scope: scope.into(), until: None }
    }

    #[test]
    fn sempre_vale_so_para_a_combinacao_exata() {
        let (a, dir) = store("sempre");
        let ana = who("ana", "/p/loja", Some("c1"));
        a.grant(&ana, "git push", "push", &allow("always"), 10);
        assert_eq!(a.allowed(&ana, "git push", 20), Some("always"));
        // Outra ferramenta ou ação: pergunta de novo.
        assert_eq!(a.allowed(&ana, "rm", 20), None);
        assert_eq!(a.allowed(&ana, "gh pr create", 20), None);
        // Outro projeto: pergunta de novo.
        assert_eq!(a.allowed(&who("ana", "/p/site", Some("c1")), "git push", 20), None);
        assert_eq!(a.allowed(&who("ana", "/p/loja/sub", Some("c1")), "git push", 20), None);
        // Outro agente: pergunta de novo.
        assert_eq!(a.allowed(&who("bia", "/p/loja", Some("c1")), "git push", 20), None);
        // Fica guardado no disco.
        let again = Approvals::open(dir.join("aprovacoes.json"));
        assert_eq!(again.allowed(&ana, "git push", 20), Some("always"));
        let id = again.saved(20)[0].id.clone();
        assert!(again.revoke(&id));
        assert_eq!(again.allowed(&ana, "git push", 20), None);
        assert!(Approvals::open(dir.join("aprovacoes.json")).saved(20).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn prazo_vence() {
        let (a, dir) = store("prazo");
        let ana = who("ana", "/p", None);
        a.grant(&ana, "rm", "apagar", &Answer { allow: true, scope: "always".into(), until: Some(100) }, 10);
        assert_eq!(a.allowed(&ana, "rm", 99), Some("always"));
        assert_eq!(a.allowed(&ana, "rm", 100), None);
        assert!(a.saved(100).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nesta_conversa_e_uma_vez() {
        let (a, dir) = store("conversa");
        let c1 = who("ana", "/p", Some("c1"));
        a.grant(&c1, "git push", "push", &allow("conversation"), 1);
        assert_eq!(a.allowed(&c1, "git push", 2), Some("conversation"));
        assert_eq!(a.allowed(&who("ana", "/p", Some("c2")), "git push", 2), None);
        assert_eq!(a.allowed(&who("ana", "/p", Some("c1")), "rm", 2), None);
        assert!(a.saved(2).is_empty(), "conversa não vai para o disco");
        a.grant(&c1, "rm", "apagar", &allow("once"), 3);
        assert_eq!(a.allowed(&c1, "rm", 4), None, "uma vez não fica guardado");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pergunta_e_resposta() {
        let (a, dir) = store("pergunta");
        let action = Action { name: "git push".into(), category: "push" };
        let (req, mut rx) = a.ask(who("ana", "/p/loja", None), &action, "Bash", 5);
        assert_eq!(req.scopes, vec!["once", "always"], "sem conversa, sem esse escopo");
        assert_eq!(req.project.as_deref(), Some("loja"));
        assert_eq!(a.pending_for("t1").map(|r| r.id), Some(req.id.clone()));
        assert_eq!(a.answer(&req.id, allow("conversation"), 6).unwrap_err(), "scope");
        let (w, r) = a.answer(&req.id, Answer { allow: false, scope: "once".into(), until: None }, 6).unwrap();
        assert_eq!((w.agent_id.as_str(), r.action.as_str()), ("ana", "git push"));
        assert!(!rx.try_recv().unwrap().allow);
        assert!(a.allowed(&who("ana", "/p/loja", None), "git push", 7).is_none(), "recusar não aprova nada");
        assert_eq!(a.answer(&req.id, allow("once"), 7).unwrap_err(), "not_found");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // MARK: Critérios de aceite da #17, no núcleo inteiro (Engine, tarefas, Atividade).

    struct Casa {
        engine: Arc<Engine>,
        dir: PathBuf,
    }

    impl Drop for Casa {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn casa(name: &str) -> Casa {
        let dir = std::env::temp_dir().join(format!("oficina-aprov-e-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let paths = crate::config::Paths { home: dir.clone() };
        let (cfg, _) = crate::config::load(&paths).unwrap();
        let store = crate::store::Store::open(paths.state(), dir.join("conversas"));
        Casa { engine: Engine::new(store, cfg, paths), dir }
    }

    /// Um agente com projeto e uma tarefa dele rodando, com a senha da execução.
    fn rodando(e: &Arc<Engine>, agent: &str, project: &Path) -> (String, String) {
        std::fs::create_dir_all(project).unwrap();
        let a = match e.factory.agent_by_name(agent) {
            Some(a) => a,
            None => e
                .create_agent(crate::factory::AgentSpec {
                    name: agent.into(),
                    role: "testa".into(),
                    model: "haiku".into(),
                    effort: "low".into(),
                    place: "mac".into(),
                    project: Some(project.to_string_lossy().into_owned()),
                    team: None,
                })
                .unwrap(),
        };
        let t = e.store.create("faz".into(), crate::store::Target::Agent, None, Some(a.conversation.clone()));
        e.store.update(&t.id, |t| {
            t.agent = Some(a.id.clone());
            t.status = Status::Running;
        });
        let nonce = format!("n{}", t.id);
        e.approvals.register_run(&nonce, &t.id);
        (t.id, nonce)
    }

    fn push() -> Value {
        json!({ "command": "git push origin main" })
    }

    async fn espera_pergunta(e: &Arc<Engine>, task: &str) -> Request {
        for _ in 0..200 {
            if let Some(r) = e.store.get(task).and_then(|t| t.approval) {
                return r;
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        panic!("a pergunta não apareceu");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn acao_sensivel_nunca_executa_sem_decisao() {
        let c = casa("decisao");
        let e = &c.engine;
        let (task, nonce) = rodando(e, "Ana", &c.dir.join("loja"));
        let me = e.clone();
        let (n, t) = (nonce.clone(), task.clone());
        let call = tokio::spawn(async move { me.decide_tool(&n, "Bash", &push()).await });
        let req = espera_pergunta(e, &task).await;
        // Enquanto ninguém responde, a ação espera, e a tarefa mostra a pergunta.
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        assert!(!call.is_finished(), "não pode seguir sem decisão");
        let tk = e.store.get(&t).unwrap();
        assert_eq!(tk.status, Status::AwaitingApproval);
        assert_eq!((req.action.as_str(), req.category.as_str(), req.agent.as_str()), ("git push", "push", "Ana"));
        assert_eq!(req.scopes, vec!["once", "conversation", "always"]);
        let presenca = e.crew().into_iter().find(|p| p.nome == "Ana").unwrap();
        assert_eq!(presenca.estado, "aguardando_aprovacao");
        assert_eq!(presenca.approval.as_ref().map(|a| a.id.as_str()), Some(req.id.as_str()));

        e.answer_approval(&req.id, true, "once", None).unwrap();
        assert_eq!(call.await.unwrap(), Some(Ok(())));
        let tk = e.store.get(&task).unwrap();
        assert_eq!((tk.status, tk.approval), (Status::Running, None));

        // "Uma vez" não fica: a próxima pergunta de novo.
        let me = e.clone();
        let call = tokio::spawn(async move { me.decide_tool(&nonce, "Bash", &push()).await });
        let req = espera_pergunta(e, &task).await;
        // O caminho antigo da ilha (Aprovar) libera a ação aberta, uma vez.
        assert!(e.approve(&task).is_some());
        assert_eq!(call.await.unwrap(), Some(Ok(())));
        assert!(!e.approvals.is_pending(&req.id));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn recusar_fica_na_atividade() {
        let c = casa("recusar");
        let e = &c.engine;
        let (task, nonce) = rodando(e, "Ana", &c.dir.join("loja"));
        let me = e.clone();
        let n = nonce.clone();
        let call = tokio::spawn(async move { me.decide_tool(&n, "Bash", &json!({ "command": "rm -rf build" })).await });
        let req = espera_pergunta(e, &task).await;
        e.answer_approval(&req.id, false, "once", None).unwrap();
        let verdict = call.await.unwrap().unwrap();
        assert!(verdict.unwrap_err().contains("recusou: rm"));
        let log = e.audit.recent(None, 10);
        assert_eq!((log[0].ferramenta.as_str(), log[0].resultado.as_str()), ("rm", "recusou"));
        assert_eq!(log[0].tarefa, task);
        assert!(log[0].agente.is_some());

        // Parar com a pergunta aberta (Recusar antigo ou Parar todos) também recusa e registra.
        let me = e.clone();
        let call = tokio::spawn(async move { me.decide_tool(&nonce, "Bash", &push()).await });
        espera_pergunta(e, &task).await;
        e.cancel(&task);
        assert!(call.await.unwrap().unwrap().is_err());
        let log = e.audit.recent(None, 10);
        assert_eq!((log[0].ferramenta.as_str(), log[0].resultado.as_str()), ("git push", "recusou"));
        let tk = e.store.get(&task).unwrap();
        assert_eq!((tk.status, tk.approval), (Status::Cancelled, None));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn sempre_nao_vale_para_outra_ferramenta_nem_outro_projeto() {
        let c = casa("sempre");
        let e = &c.engine;
        let (task, nonce) = rodando(e, "Ana", &c.dir.join("loja"));
        let me = e.clone();
        let n = nonce.clone();
        let call = tokio::spawn(async move { me.decide_tool(&n, "Bash", &push()).await });
        let req = espera_pergunta(e, &task).await;
        e.answer_approval(&req.id, true, "always", None).unwrap();
        assert_eq!(call.await.unwrap(), Some(Ok(())));

        // Mesma combinação: passa sem perguntar, e a Atividade diz por quê.
        assert_eq!(e.decide_tool(&nonce, "Bash", &json!({ "command": "git -C . push -f" })).await, Some(Ok(())));
        let log = e.audit.recent(None, 1);
        assert_eq!((log[0].resultado.as_str(), log[0].escopo.as_deref()), ("aprovou", Some("always")));

        let pergunta = |nonce: String, tool: &'static str, input: Value| {
            let me = e.clone();
            tokio::spawn(async move { me.decide_tool(&nonce, tool, &input).await })
        };
        // Outra ação na mesma ferramenta: pergunta.
        let call = pergunta(nonce.clone(), "Bash", json!({ "command": "git push && rm x" }));
        let r = espera_pergunta(e, &task).await;
        assert_eq!(r.action, "rm");
        e.answer_approval(&r.id, false, "once", None).unwrap();
        assert!(call.await.unwrap().unwrap().is_err());
        // Outra ferramenta com o mesmo verbo: pergunta.
        let call = pergunta(nonce.clone(), "mcp__github__push_files", json!({}));
        let r = espera_pergunta(e, &task).await;
        assert_eq!(r.action, "mcp__github__push_files");
        e.answer_approval(&r.id, false, "once", None).unwrap();
        assert!(call.await.unwrap().unwrap().is_err());
        // Mesmo agente em outro projeto: pergunta.
        e.factory.update(&e.factory.agent_by_name("Ana").unwrap().id, |a| a.project = Some(c.dir.join("site").to_string_lossy().into_owned()));
        std::fs::create_dir_all(c.dir.join("site")).unwrap();
        let call = pergunta(nonce.clone(), "Bash", push());
        let r = espera_pergunta(e, &task).await;
        assert_eq!((r.action.as_str(), r.project.as_deref()), ("git push", Some("site")));
        e.answer_approval(&r.id, false, "once", None).unwrap();
        assert!(call.await.unwrap().unwrap().is_err());
        // Outro agente no projeto aprovado: pergunta.
        let (task_b, nonce_b) = rodando(e, "Bia", &c.dir.join("loja"));
        let call = pergunta(nonce_b, "Bash", push());
        let r = espera_pergunta(e, &task_b).await;
        assert_eq!(r.agent, "Bia");
        e.answer_approval(&r.id, false, "once", None).unwrap();
        assert!(call.await.unwrap().unwrap().is_err());

        // Revogar: volta a perguntar.
        let saved = e.approvals.saved(now_ms());
        assert_eq!(saved.len(), 1);
        assert_eq!((saved[0].agent.as_str(), saved[0].action.as_str(), saved[0].project_name.as_str()), ("Ana", "git push", "loja"));
        assert!(e.approvals.revoke(&saved[0].id));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn o_que_nao_e_sensivel_continua_negado_sem_perguntar() {
        let c = casa("normal");
        let e = &c.engine;
        let (task, nonce) = rodando(e, "Ana", &c.dir.join("loja"));
        let v = e.decide_tool(&nonce, "Bash", &json!({ "command": "npm test" })).await.unwrap();
        assert!(v.unwrap_err().contains("não está entre as ferramentas liberadas"));
        assert!(e.store.get(&task).unwrap().approval.is_none());
        assert!(e.audit.recent(None, 5).is_empty(), "nada perguntado, nada registrado aqui");
        // Senha que não vale (execução acabou ou inventada): não responde nada.
        assert_eq!(e.decide_tool("inventada", "Bash", &push()).await, None);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn nesta_conversa_vale_so_na_conversa() {
        let c = casa("conversa");
        let e = &c.engine;
        let (task, nonce) = rodando(e, "Ana", &c.dir.join("loja"));
        let me = e.clone();
        let n = nonce.clone();
        let call = tokio::spawn(async move { me.decide_tool(&n, "Bash", &push()).await });
        let req = espera_pergunta(e, &task).await;
        e.answer_approval(&req.id, true, "conversation", None).unwrap();
        assert_eq!(call.await.unwrap(), Some(Ok(())));
        assert_eq!(e.decide_tool(&nonce, "Bash", &push()).await, Some(Ok(())));
        assert!(e.approvals.saved(now_ms()).is_empty());
        // Outra conversa do mesmo agente: pergunta.
        let other = e.convs.create(None, None).id;
        e.store.update(&task, |t| t.conversation = Some(other));
        let me = e.clone();
        let call = tokio::spawn(async move { me.decide_tool(&nonce, "Bash", &push()).await });
        let r = espera_pergunta(e, &task).await;
        e.answer_approval(&r.id, false, "once", None).unwrap();
        assert!(call.await.unwrap().unwrap().is_err());
    }

    #[test]
    fn pergunta_aberta_nao_sobrevive_ao_reinicio() {
        let dir = std::env::temp_dir().join(format!("oficina-aprov-reinicio-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let store = crate::store::Store::open(dir.join("state.json"), dir.join("conversas"));
        let t = store.create("faz".into(), crate::store::Target::Agent, None, None);
        let (req, _rx) = Approvals::open(dir.join("a.json")).ask(who("ana", "/p", None), &Action { name: "rm".into(), category: "apagar" }, "Bash", 1);
        store.update(&t.id, |t| {
            t.status = Status::AwaitingApproval;
            t.approval = Some(req);
        });
        store.flush().unwrap();
        let again = crate::store::Store::open(dir.join("state.json"), dir.join("conversas"));
        let t = again.get(&t.id).unwrap();
        assert_eq!((t.status, t.approval), (Status::Failed, None));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn tarefa_inteira_pelo_mesmo_caminho() {
        let c = casa("tarefa");
        let e = &c.engine;
        let t = e.store.create("faz no pc".into(), crate::store::Target::Machine, None, None);
        e.store.update(&t.id, |t| t.status = Status::AwaitingApproval);
        let p = e.crew().into_iter().find(|p| p.id == crate::crew::FAISCA).unwrap();
        let a = p.approval.unwrap();
        assert_eq!((a.id.as_str(), a.action.as_str(), a.scopes.clone()), (t.id.as_str(), "executar no computador", vec!["once".to_string()]));
        assert_eq!(e.answer_approval(&t.id, true, "always", None), Err((400, "escopo não vale para esta pergunta")));
        e.answer_approval(&t.id, false, "once", None).unwrap();
        assert_eq!(e.store.get(&t.id).unwrap().status, Status::Cancelled);
        assert_eq!(e.audit.recent(None, 1)[0].resultado, "recusou");
        assert_eq!(e.answer_approval(&t.id, true, "once", None), Err((409, "nada esperando aprovação")));
        assert_eq!(e.answer_approval("nao-existe", true, "once", None), Err((404, "pergunta não existe")));
        assert_eq!(e.answer_approval(&t.id, true, "para-sempre", None), Err((400, "escopo desconhecido")));
    }
}
