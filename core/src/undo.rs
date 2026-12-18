//! Desfazer o que o agente fez: um ponto de restauração por tarefa.
//!
//! Quando uma tarefa que pode escrever começa num projeto com git, a pasta
//! inteira (o que já está em commit, o que ainda não está e os arquivos novos
//! que o `.gitignore` não esconde) vira um commit solto, guardado na ref oculta
//! `refs/oficina/antes/<tarefa>`. Quando a tarefa acaba, outro vai para
//! `refs/oficina/depois/<tarefa>`. A foto sai de uma cópia do índice
//! (`GIT_INDEX_FILE`): o índice, a branch e o stash da pessoa ficam como estão.
//! Só os arquivos que mudaram desde o último `git add` são lidos, então custa
//! milissegundos, e nada roda em segundo plano.
//!
//! Desfazer compara as três fotos (antes, depois e agora). Arquivo que a tarefa
//! mudou e ninguém mexeu depois volta ao que era. Arquivo que a pessoa mexeu
//! depois é conflito: fica como está, a não ser que ela escolha voltar. Commits
//! que o agente fez são revertidos com `git revert` (commits novos; o histórico
//! fica); o que já foi enviado com push continua no servidor.
//!
//! Pasta sem git não ganha ponto: não há cópia de pasta inteira.
//! Ficam os 20 pontos mais novos, de até 7 dias; os outros saem na hora em que
//! um ponto novo é criado.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

/// Quantos pontos ficam guardados, no máximo.
pub const KEEP: usize = 20;
/// Idade máxima de um ponto.
pub const MAX_AGE_MS: u64 = 7 * 24 * 3600 * 1000;
const REF_BEFORE: &str = "refs/oficina/antes/";
const REF_AFTER: &str = "refs/oficina/depois/";
/// Commits do agente que a prévia lista (o resto só conta).
const MAX_COMMITS: usize = 50;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub tarefa: String,
    /// A raiz do repositório (ou a pasta, se não for git).
    pub pasta: String,
    pub ts: u64,
    pub git: bool,
    /// Foto da pasta quando a tarefa começou (commit solto).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub antes: Option<String>,
    /// O HEAD quando a tarefa começou (sem commits ainda: nada).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    /// Foto da pasta quando a tarefa acabou.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depois: Option<String>,
    /// O HEAD quando a tarefa acabou.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub topo: Option<String>,
    /// Quando foi desfeita.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub desfeito: Option<u64>,
}

/// Um arquivo que a tarefa mudou e o que desfazer faz com ele.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FileChange {
    pub caminho: String,
    /// volta (conteúdo antigo), apaga (a tarefa criou) ou recria (a tarefa apagou).
    pub acao: &'static str,
    /// A pessoa mexeu depois da tarefa: só volta se ela escolher.
    pub conflito: bool,
    #[serde(skip)]
    target: Option<Blob>,
    #[serde(skip)]
    now: Option<Blob>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CommitInfo {
    pub sha: String,
    pub assunto: String,
    /// Já está num ramo remoto (push): o revert não tira de lá.
    pub enviado: bool,
}

/// O que desfazer vai fazer (a prévia). `motivo` diz por que não dá.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Plan {
    pub tarefa: String,
    pub pasta: String,
    /// O nome da pasta, para a frase "Volta 3 arquivos em oficina".
    pub projeto: String,
    pub pode: bool,
    /// sem_ponto, sem_git, desfeita, sem_fim, apagado ou sem_mudancas.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub motivo: Option<&'static str>,
    pub arquivos: Vec<FileChange>,
    pub commits: Vec<CommitInfo>,
    /// Commits além dos listados.
    pub mais_commits: usize,
    /// Os commits do agente não estão mais no ramo atual: não são revertidos.
    pub commits_fora: bool,
    #[serde(skip)]
    commit_paths: HashSet<String>,
    #[serde(skip)]
    top: PathBuf,
}

/// O resultado de desfazer.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Done {
    pub voltaram: usize,
    /// Arquivos em conflito que ficaram como a pessoa deixou.
    pub mantidos: Vec<String>,
    pub revertidos: usize,
    pub enviados: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Blob {
    mode: String,
    sha: String,
}

/// O resumo de um ponto para a lista na Atividade.
#[derive(Clone, Debug, Serialize)]
pub struct Summary {
    pub tarefa: String,
    pub projeto: String,
    pub ts: u64,
    /// pode, rodando, desfeita ou sem_git.
    pub estado: &'static str,
}

pub struct Points {
    path: PathBuf,
    /// Onde ficam as cópias do índice enquanto a foto é tirada.
    scratch: PathBuf,
    list: Mutex<Vec<Point>>,
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

// MARK: git

fn git_cmd(dir: &Path) -> Command {
    let mut c = Command::new("git");
    c.arg("-C").arg(dir);
    // Variáveis de outro git (um hook, um terminal) não podem apontar para outro repositório.
    for k in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_OBJECT_DIRECTORY", "GIT_COMMON_DIR"] {
        c.env_remove(k);
    }
    c.env("GIT_TERMINAL_PROMPT", "0").stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    c
}

#[cfg(test)]
thread_local! {
    /// Quantos `git` esta thread abriu (o teste de custo conta).
    static SPAWNS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn run(mut c: Command) -> Result<Vec<u8>, String> {
    #[cfg(test)]
    SPAWNS.with(|n| n.set(n.get() + 1));
    let out = c.stdout(Stdio::piped()).stderr(Stdio::piped()).output().map_err(|e| format!("git: {e}"))?;
    if out.status.success() {
        Ok(out.stdout)
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().chars().take(400).collect())
    }
}

fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let mut c = git_cmd(dir);
    c.args(args);
    run(c).map(|b| String::from_utf8_lossy(&b).trim().to_string())
}

fn git_with_index(dir: &Path, index: &Path, args: &[&str]) -> Result<String, String> {
    let mut c = git_cmd(dir);
    c.env("GIT_INDEX_FILE", index).args(args);
    run(c).map(|b| String::from_utf8_lossy(&b).trim().to_string())
}

/// Raiz do repositório, arquivo de índice e HEAD (nada, se ainda não há commit).
fn repo_of(dir: &Path) -> Option<(PathBuf, PathBuf, Option<String>)> {
    let (out, head) = match git(dir, &["rev-parse", "--show-toplevel", "--git-path", "index", "HEAD"]) {
        Ok(o) => (o, true),
        Err(_) => (git(dir, &["rev-parse", "--show-toplevel", "--git-path", "index"]).ok()?, false),
    };
    let mut lines = out.lines();
    let top = PathBuf::from(lines.next()?.trim());
    let index = PathBuf::from(lines.next()?.trim());
    let index = if index.is_absolute() { index } else { dir.join(index) };
    let head = if head { lines.next().map(|h| h.trim().to_string()) } else { None };
    Some((top, index, head))
}

/// A árvore da pasta agora, sem tocar no índice da pessoa: uma cópia dele
/// recebe `git add -A` (só relê o que mudou) e vira árvore.
fn tree_now(top: &Path, index: &Path, scratch: &Path, tag: &str) -> Result<String, String> {
    fs::create_dir_all(scratch).map_err(|e| e.to_string())?;
    let tmp = scratch.join(format!("{tag}-{}.index", std::process::id()));
    let _ = fs::remove_file(&tmp);
    if index.exists() {
        fs::copy(index, &tmp).map_err(|e| e.to_string())?;
    }
    let tree = git_with_index(top, &tmp, &["add", "-A", "--ignore-errors", "."]).and_then(|_| git_with_index(top, &tmp, &["write-tree"]));
    let _ = fs::remove_file(&tmp);
    tree
}

/// Um commit solto com a árvore de agora (pai: o HEAD, se houver).
fn snapshot(top: &Path, index: &Path, head: Option<&str>, scratch: &Path, tag: &str, msg: &str) -> Result<String, String> {
    let tree = tree_now(top, index, scratch, tag)?;
    let mut c = git_cmd(top);
    c.env("GIT_AUTHOR_NAME", "Oficina")
        .env("GIT_AUTHOR_EMAIL", "oficina@localhost")
        .env("GIT_COMMITTER_NAME", "Oficina")
        .env("GIT_COMMITTER_EMAIL", "oficina@localhost")
        .args(["commit-tree", "--no-gpg-sign", &tree, "-m", msg]);
    if let Some(h) = head {
        c.args(["-p", h]);
    }
    run(c).map(|b| String::from_utf8_lossy(&b).trim().to_string())
}

/// `git diff-tree -r -z` entre duas árvores: caminho → (antes, depois).
fn diff(top: &Path, a: &str, b: &str) -> Result<HashMap<String, (Option<Blob>, Option<Blob>)>, String> {
    let mut c = git_cmd(top);
    c.args(["diff-tree", "-r", "-z", "--no-renames", "--no-commit-id", a, b]);
    let out = run(c)?;
    let mut map = HashMap::new();
    let mut parts = out.split(|b| *b == 0);
    while let (Some(meta), Some(path)) = (parts.next(), parts.next()) {
        let meta = String::from_utf8_lossy(meta);
        let f: Vec<&str> = meta.trim_start_matches(':').split(' ').collect();
        if f.len() < 5 {
            continue;
        }
        let blob = |mode: &str, sha: &str| (!sha.chars().all(|c| c == '0')).then(|| Blob { mode: mode.into(), sha: sha.into() });
        map.insert(String::from_utf8_lossy(path).into_owned(), (blob(f[0], f[2]), blob(f[1], f[3])));
    }
    Ok(map)
}

fn is_gitlink(b: &Option<Blob>) -> bool {
    b.as_ref().is_some_and(|b| b.mode == "160000")
}

/// Caminho que o git deu, sem nada que saia da pasta.
fn safe(top: &Path, rel: &str) -> Option<PathBuf> {
    let p = Path::new(rel);
    let ok = p.components().all(|c| matches!(c, std::path::Component::Normal(n) if n != OsStr::new(".git")));
    ok.then(|| top.join(p))
}

/// Põe o arquivo como no blob (ou apaga, sem blob). Respeita fim de linha e filtros.
fn write_blob(top: &Path, rel: &str, blob: Option<&Blob>) -> Result<(), String> {
    let path = safe(top, rel).ok_or_else(|| format!("caminho estranho: {rel}"))?;
    let Some(b) = blob else {
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("{rel}: {e}")),
        }
        // Pastas que ficaram vazias saem também (o git não guarda pasta).
        let mut dir = path.parent();
        while let Some(d) = dir.filter(|d| d.starts_with(top) && *d != top) {
            if fs::remove_dir(d).is_err() {
                break;
            }
            dir = d.parent();
        }
        return Ok(());
    };
    let mut c = git_cmd(top);
    c.args(["cat-file", "--filters", &format!("--path={rel}"), &b.sha]);
    let mut bytes = run(c)?;
    // Com `core.autocrlf`, o git devolve CRLF; se o arquivo de agora usa LF, a
    // pessoa (e o agente) escreviam LF: volta em LF, senão o `git status` acusa.
    if bytes.windows(2).any(|w| w == b"\r\n") && fs::read(&path).is_ok_and(|cur| !cur.is_empty() && !cur.contains(&b'\r')) {
        bytes = strip_cr(&bytes);
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("{rel}: {e}"))?;
    }
    #[cfg(unix)]
    if b.mode == "120000" {
        let _ = fs::remove_file(&path);
        let target = String::from_utf8_lossy(&bytes).into_owned();
        return std::os::unix::fs::symlink(target, &path).map_err(|e| format!("{rel}: {e}"));
    }
    if fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink()) {
        let _ = fs::remove_file(&path);
    }
    fs::write(&path, bytes).map_err(|e| format!("{rel}: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(m) = fs::metadata(&path) {
            let mut p = m.permissions();
            let mode = if b.mode == "100755" { p.mode() | 0o111 } else { p.mode() & !0o111 };
            p.set_mode(mode);
            let _ = fs::set_permissions(&path, p);
        }
    }
    Ok(())
}

fn strip_cr(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    for (i, b) in bytes.iter().enumerate() {
        if !(*b == b'\r' && bytes.get(i + 1) == Some(&b'\n')) {
            out.push(*b);
        }
    }
    out
}

// MARK: Pontos

impl Points {
    pub fn open(home: &Path) -> Self {
        let path = home.join("pontos.json");
        let list = fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Self { path, scratch: home.join("pontos"), list: Mutex::new(list) }
    }

    fn save(&self, list: &[Point]) {
        let Ok(bytes) = serde_json::to_vec(list) else { return };
        let tmp = self.path.with_extension("tmp");
        if fs::write(&tmp, bytes).is_ok() {
            let _ = fs::rename(tmp, &self.path);
        }
    }

    pub fn get(&self, tarefa: &str) -> Option<Point> {
        self.list.lock().unwrap().iter().find(|p| p.tarefa == tarefa).cloned()
    }

    /// Os pontos, mais novo primeiro.
    pub fn summaries(&self) -> Vec<Summary> {
        let list = self.list.lock().unwrap();
        list.iter()
            .rev()
            .map(|p| Summary {
                tarefa: p.tarefa.clone(),
                projeto: folder_name(&p.pasta),
                ts: p.ts,
                estado: if !p.git {
                    "sem_git"
                } else if p.desfeito.is_some() {
                    "desfeita"
                } else if p.depois.is_none() {
                    "rodando"
                } else {
                    "pode"
                },
            })
            .collect()
    }

    /// A tarefa vai começar em `dir`: tira a foto de antes. Bloqueia (git);
    /// chame fora do runtime. Devolve o ponto (sem git: `git: false`).
    pub fn begin(&self, tarefa: &str, dir: &Path) -> Result<Point, String> {
        let now = now_ms();
        let point = match repo_of(dir) {
            None => Point { tarefa: tarefa.into(), pasta: dir.to_string_lossy().into_owned(), ts: now, git: false, antes: None, base: None, depois: None, topo: None, desfeito: None },
            Some((top, index, head)) => {
                let snap = snapshot(&top, &index, head.as_deref(), &self.scratch, tarefa, &format!("oficina: antes da tarefa {tarefa}"))?;
                Point { tarefa: tarefa.into(), pasta: top.to_string_lossy().into_owned(), ts: now, git: true, antes: Some(snap), base: head, depois: None, topo: None, desfeito: None }
            }
        };
        let dropped = {
            let mut list = self.list.lock().unwrap();
            list.retain(|p| p.tarefa != tarefa);
            list.push(point.clone());
            prune(&mut list, now)
        };
        if let Some(snap) = &point.antes {
            // A ref nova e as velhas do mesmo repositório saem num processo só.
            let (same, other): (Vec<Point>, Vec<Point>) = dropped.into_iter().partition(|p| p.pasta == point.pasta);
            let mut script = format!("update {REF_BEFORE}{tarefa} {snap}\n");
            script.extend(same.iter().filter(|p| p.git).map(|p| format!("delete {REF_BEFORE}{0}\ndelete {REF_AFTER}{0}\n", p.tarefa)));
            drop_refs(&other);
            if let Err(e) = update_refs(Path::new(&point.pasta), &script) {
                // Sem a ref, o ponto não vale; os velhos saem assim mesmo.
                drop_refs(&same);
                let mut list = self.list.lock().unwrap();
                list.retain(|p| p.tarefa != tarefa);
                self.save(&list);
                return Err(e);
            }
        } else {
            drop_refs(&dropped);
        }
        self.save(&self.list.lock().unwrap());
        Ok(point)
    }

    /// A tarefa acabou (bem, mal ou cancelada): a foto de depois.
    pub fn end(&self, tarefa: &str) -> Result<(), String> {
        let Some(p) = self.get(tarefa).filter(|p| p.git) else { return Ok(()) };
        let top = PathBuf::from(&p.pasta);
        let (top, index, head) = repo_of(&top).ok_or("a pasta deixou de ser um repositório git")?;
        let snap = snapshot(&top, &index, head.as_deref(), &self.scratch, tarefa, &format!("oficina: depois da tarefa {tarefa}"))?;
        git(&top, &["update-ref", &format!("{REF_AFTER}{tarefa}"), &snap])?;
        let mut list = self.list.lock().unwrap();
        if let Some(x) = list.iter_mut().find(|x| x.tarefa == tarefa) {
            x.depois = Some(snap);
            x.topo = head;
        }
        self.save(&list);
        Ok(())
    }

    /// A prévia: o que volta, o que é conflito e os commits que serão revertidos.
    pub fn preview(&self, tarefa: &str) -> Plan {
        let Some(p) = self.get(tarefa) else {
            return Plan { tarefa: tarefa.into(), motivo: Some("sem_ponto"), ..Default::default() };
        };
        let mut plan = Plan { tarefa: tarefa.into(), pasta: p.pasta.clone(), projeto: folder_name(&p.pasta), ..Default::default() };
        let stop = |mut plan: Plan, m: &'static str| {
            plan.motivo = Some(m);
            plan
        };
        if !p.git {
            return stop(plan, "sem_git");
        }
        if p.desfeito.is_some() {
            return stop(plan, "desfeita");
        }
        let (Some(antes), Some(depois)) = (p.antes.clone(), p.depois.clone()) else {
            return stop(plan, "sem_fim");
        };
        let Some((top, index, head)) = repo_of(Path::new(&p.pasta)) else {
            return stop(plan, "apagado");
        };
        plan.top = top.clone();
        let Ok(now) = tree_now(&top, &index, &self.scratch, &format!("{tarefa}-agora")) else {
            return stop(plan, "apagado");
        };
        let (Ok(changed), Ok(since)) = (diff(&top, &antes, &depois), diff(&top, &depois, &now)) else {
            return stop(plan, "apagado");
        };
        let mut files: Vec<FileChange> = changed
            .into_iter()
            .filter(|(_, (a, b))| !is_gitlink(a) && !is_gitlink(b))
            .filter_map(|(path, (before, after))| {
                let now_blob = match since.get(&path) {
                    Some((_, n)) => n.clone(),
                    None => after.clone(),
                };
                // Já está como antes (a pessoa desfez à mão): nada a fazer.
                if now_blob == before {
                    return None;
                }
                let acao = match (&before, &now_blob) {
                    (None, _) => "apaga",
                    (Some(_), None) => "recria",
                    _ => "volta",
                };
                Some(FileChange { caminho: path, acao, conflito: now_blob != after, target: before, now: now_blob })
            })
            .collect();
        files.sort_by(|a, b| (b.conflito, &a.caminho).cmp(&(a.conflito, &b.caminho)));
        plan.arquivos = files;

        // Commits que o agente fez: de `base` até `topo`, se ainda estão no ramo.
        if let Some(topo) = p.topo.as_deref().filter(|t| Some(*t) != p.base.as_deref()) {
            let range = match p.base.as_deref() {
                Some(b) => format!("{b}..{topo}"),
                None => topo.to_string(),
            };
            let linear = p.base.as_deref().is_none_or(|b| git(&top, &["merge-base", "--is-ancestor", b, topo]).is_ok());
            let on_branch = head.as_deref().is_some_and(|h| git(&top, &["merge-base", "--is-ancestor", topo, h]).is_ok());
            if !linear || !on_branch {
                plan.commits_fora = true;
            } else if let Ok(log) = git(&top, &["log", "--format=%H%x1f%P%x1f%s", &range]) {
                let all: Vec<&str> = log.lines().filter(|l| !l.is_empty()).collect();
                plan.mais_commits = all.len().saturating_sub(MAX_COMMITS);
                for l in all.iter().take(MAX_COMMITS) {
                    let f: Vec<&str> = l.splitn(3, '\x1f').collect();
                    let (sha, parents, subject) = (f[0], f.get(1).copied().unwrap_or(""), f.get(2).copied().unwrap_or(""));
                    if parents.split(' ').count() > 1 {
                        // Merge no meio: revert pede escolher um lado. Fica para a pessoa.
                        plan.commits_fora = true;
                    }
                    let enviado = git(&top, &["for-each-ref", "--contains", sha, "--count=1", "--format=%(refname)", "refs/remotes"]).is_ok_and(|o| !o.is_empty());
                    plan.commits.push(CommitInfo { sha: sha.into(), assunto: subject.into(), enviado });
                }
                if plan.commits_fora {
                    plan.commits.clear();
                    plan.mais_commits = 0;
                } else if let Some(b) = p.base.as_deref() {
                    if let Ok(paths) = diff(&top, b, topo) {
                        plan.commit_paths = paths.into_keys().collect();
                    }
                }
            }
        }
        if plan.arquivos.is_empty() && plan.commits.is_empty() {
            return stop(plan, "sem_mudancas");
        }
        plan.pode = true;
        plan
    }

    /// Desfaz a tarefa. Conflitos só voltam se estiverem em `sobrescrever`.
    pub fn apply(&self, tarefa: &str, sobrescrever: &[String]) -> Result<(Plan, Done), String> {
        let plan = self.preview(tarefa);
        if !plan.pode {
            return Err(plan.motivo.unwrap_or("sem_ponto").into());
        }
        let top = plan.top.clone();
        let chosen = |f: &FileChange| !f.conflito || sobrescrever.iter().any(|s| *s == f.caminho);
        let mut done = Done::default();

        // 1. Commits: `git revert`, nunca reset. Os arquivos deles precisam estar
        //    como o commit deixou; o que o agente deixou por cima sai antes.
        if !plan.commits.is_empty() {
            let blocked: Vec<&FileChange> = plan.arquivos.iter().filter(|f| plan.commit_paths.contains(&f.caminho) && !chosen(f)).collect();
            if let Some(f) = blocked.first() {
                return Err(format!("conflito_commit:{}", f.caminho));
            }
            if git(&top, &["diff", "--cached", "--quiet"]).is_err() {
                return Err("indice".into());
            }
            let topo = self.get(tarefa).and_then(|p| p.topo).unwrap_or_default();
            let (_, index, _) = repo_of(&top).ok_or("apagado")?;
            let now = tree_now(&top, &index, &self.scratch, &format!("{tarefa}-rev"))?;
            let at_commit = diff(&top, &topo, &now)?;
            let mut put_back = Vec::new();
            for path in plan.commit_paths.iter().filter(|p| at_commit.contains_key(*p)) {
                let (commit_blob, now_blob) = at_commit[path].clone();
                write_blob(&top, path, commit_blob.as_ref())?;
                put_back.push((path.clone(), now_blob));
            }
            let mut args = vec!["revert", "--no-edit"];
            args.extend(plan.commits.iter().map(|c| c.sha.as_str()));
            if let Err(e) = git(&top, &args) {
                let _ = git(&top, &["revert", "--abort"]);
                for (path, blob) in &put_back {
                    let _ = write_blob(&top, path, blob.as_ref());
                }
                return Err(format!("revert:{e}"));
            }
            done.revertidos = plan.commits.len();
            done.enviados = plan.commits.iter().filter(|c| c.enviado).count();
        }

        // 2. Arquivos: cada um volta ao que era antes da tarefa (os dos commits
        //    também, se a pessoa tinha mudanças sem commit neles antes).
        let mut errors = Vec::new();
        for f in &plan.arquivos {
            if !chosen(f) {
                done.mantidos.push(f.caminho.clone());
                continue;
            }
            match write_blob(&top, &f.caminho, f.target.as_ref()) {
                Ok(()) => done.voltaram += 1,
                Err(e) => errors.push(e),
            }
        }
        {
            let mut list = self.list.lock().unwrap();
            if let Some(x) = list.iter_mut().find(|x| x.tarefa == tarefa) {
                x.desfeito = Some(now_ms());
            }
            self.save(&list);
        }
        if !errors.is_empty() {
            return Err(format!("arquivos:{}", errors.join("; ")));
        }
        Ok((plan, done))
    }
}

fn folder_name(p: &str) -> String {
    Path::new(p).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.to_string())
}

/// Tira da lista os pontos velhos (mais de 7 dias) e os além dos 20 mais novos.
/// As marcas de pasta sem git contam à parte: não empurram pontos de verdade.
fn prune(list: &mut Vec<Point>, now: u64) -> Vec<Point> {
    let (mut keep, mut dropped) = (Vec::new(), Vec::new());
    let mut kept = [0usize; 2];
    for p in std::mem::take(list).into_iter().rev() {
        let n = &mut kept[p.git as usize];
        if *n < KEEP && now.saturating_sub(p.ts) <= MAX_AGE_MS {
            *n += 1;
            keep.push(p);
        } else {
            dropped.push(p);
        }
    }
    keep.reverse();
    *list = keep;
    dropped
}

/// Apaga as refs dos pontos que saíram, um `update-ref --stdin` por repositório.
fn drop_refs(dropped: &[Point]) {
    let mut by_repo: HashMap<&str, Vec<&str>> = HashMap::new();
    for p in dropped.iter().filter(|p| p.git) {
        by_repo.entry(p.pasta.as_str()).or_default().push(p.tarefa.as_str());
    }
    for (repo, tasks) in by_repo {
        let dir = Path::new(repo);
        if dir.is_dir() {
            let script: String = tasks.iter().map(|t| format!("delete {REF_BEFORE}{t}\ndelete {REF_AFTER}{t}\n")).collect();
            let _ = update_refs(dir, &script);
        }
    }
}

/// `git update-ref --stdin`: várias refs num processo, tudo ou nada.
fn update_refs(dir: &Path, script: &str) -> Result<(), String> {
    #[cfg(test)]
    SPAWNS.with(|n| n.set(n.get() + 1));
    let mut c = git_cmd(dir);
    c.args(["update-ref", "--stdin"]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped());
    let mut child = c.spawn().map_err(|e| format!("git: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        use std::io::Write;
        let _ = stdin.write_all(script.as_bytes());
    }
    let out = child.wait_with_output().map_err(|e| format!("git: {e}"))?;
    if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().chars().take(400).collect()) }
}

// MARK: No motor

impl crate::engine::Engine {
    /// A tarefa vai escrever em `dir`: tira a foto de antes (fora do runtime).
    /// Devolve falso se a tarefa foi cancelada enquanto isso: aí ela não começa.
    pub(crate) async fn checkpoint(&self, task: &str, dir: &Path) -> bool {
        let (points, id, dir) = (self.points.clone(), task.to_string(), dir.to_path_buf());
        let r = tokio::task::spawn_blocking(move || points.begin(&id, &dir)).await;
        // Pasta sem git não ganha ponto; a lista do Desfazer já diz isso.
        match r {
            Ok(Ok(p)) if !p.git => {}
            Ok(Ok(_)) => self.audit_undo(task, "Ponto de restauração", "criou", None),
            _ => self.audit_undo(task, "Ponto de restauração", "falhou", None),
        }
        if self.store.get(task).is_some_and(|t| t.status == crate::store::Status::Cancelled) {
            self.checkpoint_end(task).await;
            return false;
        }
        true
    }

    /// A tarefa acabou: a foto de depois.
    pub(crate) async fn checkpoint_end(&self, task: &str) {
        let (points, id) = (self.points.clone(), task.to_string());
        if let Ok(Err(e)) = tokio::task::spawn_blocking(move || points.end(&id)).await {
            eprintln!("oficinad: ponto de restauração de {task}: {e}");
        }
    }

    fn audit_undo(&self, task: &str, ferramenta: &str, resultado: &str, quem: Option<&str>) {
        let t = self.store.get(task);
        self.audit.record(&crate::audit::Entry {
            ts: now_ms(),
            tarefa: task.to_string(),
            agente: t.as_ref().and_then(|t| t.agent.clone()),
            ferramenta: ferramenta.into(),
            resultado: resultado.into(),
            quem: quem.map(String::from).unwrap_or_else(|| t.as_ref().map(|t| self.initiator(t)).unwrap_or("pessoa").into()),
            escopo: None,
        });
    }

    /// Desfaz a tarefa a pedido da pessoa e anota na Atividade.
    pub async fn undo(&self, task: &str, sobrescrever: Vec<String>) -> Result<Done, String> {
        let (points, id) = (self.points.clone(), task.to_string());
        let r = tokio::task::spawn_blocking(move || points.apply(&id, &sobrescrever)).await.map_err(|e| e.to_string())?;
        self.audit_undo(task, "Desfazer", if r.is_ok() { "desfez" } else { "falhou" }, Some("pessoa"));
        r.map(|(_, d)| d)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Repo {
        dir: PathBuf,
        home: PathBuf,
    }

    impl Repo {
        fn new(name: &str) -> Option<Self> {
            let base = std::env::temp_dir().join(format!("oficina-undo-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&base);
            let (dir, home) = (base.join("projeto"), base.join("home"));
            fs::create_dir_all(&dir).unwrap();
            fs::create_dir_all(&home).unwrap();
            let r = Self { dir, home };
            if r.git(&["init", "-q", "-b", "main"]).is_err() {
                return None; // sem git na máquina de teste
            }
            r.git(&["config", "user.name", "Pessoa"]).unwrap();
            r.git(&["config", "user.email", "pessoa@exemplo"]).unwrap();
            r.git(&["config", "core.autocrlf", "false"]).unwrap();
            r.git(&["config", "commit.gpgsign", "false"]).unwrap();
            r.write("a.txt", "a1\n");
            r.write("b.txt", "b1\n");
            r.git(&["add", "."]).unwrap();
            r.git(&["commit", "-qm", "começo"]).unwrap();
            Some(r)
        }
        fn git(&self, args: &[&str]) -> Result<String, String> {
            git(&self.dir, args)
        }
        fn write(&self, rel: &str, text: &str) {
            let p = self.dir.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, text).unwrap();
        }
        fn read(&self, rel: &str) -> Option<String> {
            fs::read_to_string(self.dir.join(rel)).ok()
        }
    }

    impl Drop for Repo {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(self.dir.parent().unwrap());
        }
    }

    #[test]
    fn desfazer_simples_volta_os_arquivos_e_nao_toca_no_indice() {
        let Some(r) = Repo::new("simples") else { return };
        // A pessoa já tinha mudanças: uma sem commit, uma preparada e um arquivo novo.
        r.write("a.txt", "a2 da pessoa\n");
        r.write("b.txt", "b preparado\n");
        r.git(&["add", "b.txt"]).unwrap();
        r.write("rascunho.txt", "meu rascunho\n");
        let index_before = r.git(&["diff", "--cached", "--name-only"]).unwrap();
        let stash_before = r.git(&["stash", "list"]).unwrap();
        let head_before = r.git(&["rev-parse", "HEAD"]).unwrap();

        let pts = Points::open(&r.home);
        let p = pts.begin("t1", &r.dir).unwrap();
        assert!(p.git && p.antes.is_some());
        // O ponto não mexe no índice, na branch nem no stash.
        assert_eq!(r.git(&["diff", "--cached", "--name-only"]).unwrap(), index_before);
        assert_eq!(r.git(&["stash", "list"]).unwrap(), stash_before);
        assert_eq!(r.git(&["rev-parse", "HEAD"]).unwrap(), head_before);
        assert!(r.git(&["rev-parse", "refs/oficina/antes/t1"]).is_ok());

        // O agente edita, cria e apaga.
        r.write("a.txt", "a do agente\n");
        r.write("novo/gerado.txt", "do agente\n");
        fs::remove_file(r.dir.join("rascunho.txt")).unwrap();
        pts.end("t1").unwrap();

        let plan = pts.preview("t1");
        assert!(plan.pode, "{:?}", plan.motivo);
        assert_eq!(plan.projeto, "projeto");
        let acts: Vec<(&str, &str, bool)> = plan.arquivos.iter().map(|f| (f.caminho.as_str(), f.acao, f.conflito)).collect();
        assert_eq!(acts, vec![("a.txt", "volta", false), ("novo/gerado.txt", "apaga", false), ("rascunho.txt", "recria", false)]);

        let (_, done) = pts.apply("t1", &[]).unwrap();
        assert_eq!(done.voltaram, 3);
        assert_eq!(r.read("a.txt").as_deref(), Some("a2 da pessoa\n"));
        assert_eq!(r.read("rascunho.txt").as_deref(), Some("meu rascunho\n"));
        assert!(!r.dir.join("novo").exists(), "pasta vazia que a tarefa criou sai");
        assert_eq!(r.git(&["diff", "--cached", "--name-only"]).unwrap(), index_before);
        assert_eq!(r.read("b.txt").as_deref(), Some("b preparado\n"));
        // Não desfaz duas vezes.
        assert_eq!(pts.preview("t1").motivo, Some("desfeita"));
    }

    #[test]
    fn fim_de_linha_fica_como_estava() {
        let Some(r) = Repo::new("eol") else { return };
        r.git(&["config", "core.autocrlf", "true"]).unwrap();
        // A pessoa salva em LF (comum no Windows também); o índice guarda o tamanho em LF.
        r.write("a.txt", "a1\nlinha 2\n");
        r.git(&["add", "a.txt"]).unwrap();
        r.git(&["commit", "-qm", "lf"]).unwrap();
        let pts = Points::open(&r.home);
        pts.begin("t9", &r.dir).unwrap();
        r.write("a.txt", "a do agente\n");
        pts.end("t9").unwrap();
        pts.apply("t9", &[]).unwrap();
        assert_eq!(r.read("a.txt").as_deref(), Some("a1\nlinha 2\n"));
        assert_eq!(r.git(&["status", "--porcelain"]).unwrap(), "");
        assert_eq!(strip_cr(b"a\r\nb\rc\r\n"), b"a\nb\rc\n");
    }

    #[test]
    fn arquivo_mexido_depois_pela_pessoa_e_conflito() {
        let Some(r) = Repo::new("conflito") else { return };
        let pts = Points::open(&r.home);
        pts.begin("t2", &r.dir).unwrap();
        r.write("a.txt", "a do agente\n");
        r.write("b.txt", "b do agente\n");
        pts.end("t2").unwrap();
        // Depois da tarefa, a pessoa mexe no a.txt.
        r.write("a.txt", "a do agente + ajuste meu\n");

        let plan = pts.preview("t2");
        let a = plan.arquivos.iter().find(|f| f.caminho == "a.txt").unwrap();
        assert!(a.conflito);
        assert!(!plan.arquivos.iter().find(|f| f.caminho == "b.txt").unwrap().conflito);
        assert_eq!(plan.arquivos[0].caminho, "a.txt", "conflitos primeiro");

        // Sem escolher, o arquivo dela fica.
        let (_, done) = pts.apply("t2", &[]).unwrap();
        assert_eq!(done.voltaram, 1);
        assert_eq!(done.mantidos, vec!["a.txt".to_string()]);
        assert_eq!(r.read("a.txt").as_deref(), Some("a do agente + ajuste meu\n"));
        assert_eq!(r.read("b.txt").as_deref(), Some("b1\n"));
    }

    #[test]
    fn conflito_escolhido_volta() {
        let Some(r) = Repo::new("escolha") else { return };
        let pts = Points::open(&r.home);
        pts.begin("t3", &r.dir).unwrap();
        r.write("a.txt", "a do agente\n");
        pts.end("t3").unwrap();
        r.write("a.txt", "mexi depois\n");
        let (_, done) = pts.apply("t3", &["a.txt".to_string()]).unwrap();
        assert_eq!((done.voltaram, done.mantidos.len()), (1, 0));
        assert_eq!(r.read("a.txt").as_deref(), Some("a1\n"));
    }

    #[test]
    fn commit_do_agente_e_revertido_sem_reescrever_o_historico() {
        let Some(r) = Repo::new("commit") else { return };
        // Um "servidor" para ver o aviso de push.
        let remote = r.dir.parent().unwrap().join("remoto.git");
        git(r.dir.parent().unwrap(), &["init", "-q", "--bare", remote.to_str().unwrap()]).unwrap();
        r.git(&["remote", "add", "origin", remote.to_str().unwrap()]).unwrap();
        let pts = Points::open(&r.home);
        pts.begin("t4", &r.dir).unwrap();
        r.write("a.txt", "a do agente\n");
        r.git(&["commit", "-qam", "agente: muda a"]).unwrap();
        r.git(&["push", "-q", "origin", "main"]).unwrap();
        r.write("c.txt", "c do agente\n");
        r.git(&["add", "c.txt"]).unwrap();
        r.git(&["commit", "-qm", "agente: cria c"]).unwrap();
        r.write("b.txt", "b sem commit do agente\n");
        pts.end("t4").unwrap();
        let antes = r.git(&["rev-list", "--count", "HEAD"]).unwrap();

        let plan = pts.preview("t4");
        assert!(plan.pode);
        let subjects: Vec<(&str, bool)> = plan.commits.iter().map(|c| (c.assunto.as_str(), c.enviado)).collect();
        assert_eq!(subjects, vec![("agente: cria c", false), ("agente: muda a", true)]);

        let (_, done) = pts.apply("t4", &[]).unwrap();
        assert_eq!((done.revertidos, done.enviados), (2, 1));
        // Revert: dois commits novos, nada sai do histórico.
        let depois: u32 = r.git(&["rev-list", "--count", "HEAD"]).unwrap().parse().unwrap();
        assert_eq!(depois, antes.parse::<u32>().unwrap() + 2);
        assert!(r.git(&["log", "-1", "--format=%s"]).unwrap().starts_with("Revert"));
        assert_eq!(r.read("a.txt").as_deref(), Some("a1\n"));
        assert_eq!(r.read("b.txt").as_deref(), Some("b1\n"));
        assert!(r.read("c.txt").is_none());
        assert_eq!(r.git(&["status", "--porcelain"]).unwrap(), "", "fica limpo como estava");
    }

    #[test]
    fn indice_preparado_barra_o_revert_sem_mexer_em_nada() {
        let Some(r) = Repo::new("indice") else { return };
        let pts = Points::open(&r.home);
        pts.begin("t5", &r.dir).unwrap();
        r.write("a.txt", "a do agente\n");
        r.git(&["commit", "-qam", "agente"]).unwrap();
        pts.end("t5").unwrap();
        r.write("b.txt", "preparado depois\n");
        r.git(&["add", "b.txt"]).unwrap();
        assert_eq!(pts.apply("t5", &[]).unwrap_err(), "indice");
        assert_eq!(r.read("a.txt").as_deref(), Some("a do agente\n"));
        assert_eq!(pts.preview("t5").motivo, None, "dá para tentar de novo");
    }

    #[test]
    fn pasta_sem_git_nao_tem_como_desfazer() {
        let base = std::env::temp_dir().join(format!("oficina-undo-semgit-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let (dir, home) = (base.join("solta"), base.join("home"));
        fs::create_dir_all(&dir).unwrap();
        fs::create_dir_all(&home).unwrap();
        // Uma pasta solta dentro do temp pode estar dentro de um repositório: o
        // teste só vale fora de um.
        if repo_of(&dir).is_some() {
            let _ = fs::remove_dir_all(&base);
            return;
        }
        let pts = Points::open(&home);
        let p = pts.begin("t6", &dir).unwrap();
        assert!(!p.git);
        assert_eq!(pts.preview("t6").motivo, Some("sem_git"));
        assert_eq!(pts.summaries()[0].estado, "sem_git");
        assert!(!home.join("pontos").exists() || fs::read_dir(home.join("pontos")).unwrap().next().is_none(), "nenhuma cópia de pasta");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn tarefa_sem_fim_nao_desfaz() {
        let Some(r) = Repo::new("semfim") else { return };
        let pts = Points::open(&r.home);
        pts.begin("t7", &r.dir).unwrap();
        r.write("a.txt", "x\n");
        assert_eq!(pts.preview("t7").motivo, Some("sem_fim"));
        assert_eq!(pts.summaries()[0].estado, "rodando");
        assert_eq!(pts.preview("nada").motivo, Some("sem_ponto"));
    }

    #[test]
    fn pontos_antigos_saem_com_as_refs() {
        let Some(r) = Repo::new("limpeza") else { return };
        let pts = Points::open(&r.home);
        for i in 0..KEEP + 2 {
            pts.begin(&format!("p{i}"), &r.dir).unwrap();
            if i < 2 {
                pts.end(&format!("p{i}")).unwrap();
            }
        }
        let refs = r.git(&["for-each-ref", "--format=%(refname)", "refs/oficina/antes"]).unwrap();
        assert_eq!(refs.lines().count(), KEEP);
        assert!(r.git(&["rev-parse", "-q", "--verify", "refs/oficina/antes/p0"]).is_err());
        assert!(r.git(&["rev-parse", "-q", "--verify", "refs/oficina/depois/p1"]).is_err());
        assert!(r.git(&["rev-parse", "-q", "--verify", "refs/oficina/antes/p2"]).is_ok());
        assert_eq!(pts.summaries().len(), KEEP);
        assert_eq!(pts.preview("p0").motivo, Some("sem_ponto"));

        // Velhos (mais de 7 dias) também saem, mesmo com menos de 20.
        let mut list = vec![Point { ts: 1, ..pts.get("p5").unwrap() }, pts.get("p6").unwrap()];
        let dropped = prune(&mut list, now_ms());
        assert_eq!((list.len(), dropped.len()), (1, 1));
        assert_eq!(dropped[0].tarefa, "p5");

        // Marcas de pasta sem git não empurram os pontos de verdade.
        let mut list: Vec<Point> = (0..KEEP).map(|i| Point { tarefa: format!("g{i}"), ts: now_ms(), ..pts.get("p5").unwrap() }).collect();
        list.extend((0..5).map(|i| Point { tarefa: format!("s{i}"), git: false, ts: now_ms(), ..pts.get("p5").unwrap() }));
        assert!(prune(&mut list, now_ms()).is_empty());

        // A lista sobrevive a reabrir.
        assert_eq!(Points::open(&r.home).summaries().len(), KEEP);
    }

    #[test]
    fn ponto_custa_poucos_processos() {
        let Some(r) = Repo::new("custo") else { return };
        for i in 0..200 {
            r.write(&format!("src/f{i}.txt"), &"linha\n".repeat(50));
        }
        r.git(&["add", "."]).unwrap();
        r.git(&["commit", "-qm", "muitos"]).unwrap();
        r.write("src/f3.txt", "mudou\n");
        let pts = Points::open(&r.home);
        let before = SPAWNS.with(|n| n.get());
        let t = std::time::Instant::now();
        pts.begin("t8", &r.dir).unwrap();
        eprintln!("ponto de restauração: {} ms", t.elapsed().as_millis());
        // rev-parse, add (na cópia do índice), write-tree, commit-tree e update-ref.
        assert_eq!(SPAWNS.with(|n| n.get()) - before, 5);
        // A cópia do índice não fica para trás.
        assert_eq!(fs::read_dir(r.home.join("pontos")).unwrap().count(), 0);
    }

}
