//! A Faísca fora do Mac mora na casinha da Dock, como no Mac: de vez em quando
//! sai, passeia pela barra (ou pelo chão da tela) e volta. Aqui fica só a
//! decisão e o movimento, em pixels físicos da tela; quem desenha os passos é a
//! página do pet, e a janela só anda enquanto ela anda.

use std::time::{Duration, Instant};

/// O chão onde ela pisa: em cima da barra da Dock (quando a barra está ali,
/// embaixo dela) ou na base do monitor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Floor {
    /// Barra da Dock à vista: (esquerda, direita, topo).
    pub bar: Option<(f64, f64, f64)>,
    /// Base da área do monitor.
    pub ground: f64,
    /// Limites do monitor, na horizontal.
    pub left: f64,
    pub right: f64,
}

impl Floor {
    /// A altura do pé num x: conta o corpo inteiro, não só o centro. Com
    /// qualquer parte dela sobre a barra, ela está em cima da barra.
    pub fn at(&self, x: f64, half: f64) -> f64 {
        match self.bar {
            Some((a, b, top)) if x + half > a && x - half < b => top,
            _ => self.ground,
        }
    }

    pub fn clamp(&self, x: f64, half: f64) -> f64 {
        x.clamp(self.left + half, (self.right - half).max(self.left + half))
    }
}

/// O que acontece quando ela chega aonde ia.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Then {
    Nothing,
    /// Chegou na porta: entra em casa.
    EnterHome,
    /// Entra em casa e vai direto para a caminha (a pessoa a trouxe de volta).
    GoToBed,
    /// Chegou no ícone que foi visitar: dá uma cutucada nele e volta.
    Nudge,
}

/// O que a janela e a página precisam fazer depois de um passo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    /// Aparece saindo da casinha (ou de baixo da borda).
    Rise,
    /// Começa a andar: duração, para a direita ou a esquerda, correndo.
    Walk { ms: u64, right: bool, fast: bool },
    /// Parou de andar.
    Stop,
    /// Mergulha na casinha; a janela some logo depois.
    Dive,
    /// Já está em casa: esconder a janela. Com `bed`, ela abre a caminha e dorme.
    Hidden { bed: bool },
    /// Cutuca o ícone da Dock que foi visitar.
    Nudge,
}

#[derive(Clone, Copy, Debug)]
struct Goal {
    x: f64,
    speed: f64,
    then: Then,
}

pub struct Walker {
    /// Em casa: a janela do pet fica escondida e a casinha da Dock mostra ela.
    pub home: bool,
    /// Centro do corpo (x) e pé (y).
    pub x: f64,
    pub y: f64,
    /// Meia largura do corpo, para saber se ela pisa na barra.
    pub half: f64,
    /// Escala do monitor (velocidades e distâncias são em pontos).
    pub scale: f64,
    goal: Option<Goal>,
    /// Esperando a animação de sair ou de entrar terminar.
    hold: Option<(Instant, Then)>,
    /// Arrastada pela pessoa: o laço confere quando o botão solta.
    pub dragging: bool,
    /// Saiu de casa para ir até este x.
    errand: Option<f64>,
    out_until: Instant,
    next: Instant,
    seed: u64,
}

/// Quanto tempo entre um passeio e outro (como no Mac: de 25 a 70 s).
const WANDER: (u64, u64) = (25, 70);

impl Walker {
    pub fn new(now: Instant, scale: f64, seed: u64) -> Self {
        let mut w = Walker { home: true, x: 0.0, y: 0.0, half: 22.0 * scale, scale, goal: None, hold: None, dragging: false, errand: None, out_until: now, next: now, seed: seed | 1 };
        w.next = now + w.secs(8, 20);
        w
    }

    fn rand(&mut self) -> f64 {
        // xorshift: basta para sortear passeios.
        let mut s = self.seed;
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        self.seed = s;
        (s >> 11) as f64 / (1u64 << 53) as f64
    }

    fn secs(&mut self, lo: u64, hi: u64) -> Duration {
        Duration::from_millis(((lo as f64 + self.rand() * (hi - lo) as f64) * 1000.0) as u64)
    }

    /// Andando, saindo ou entrando: o laço precisa de quadros.
    pub fn busy(&self) -> bool {
        self.goal.is_some() || self.hold.is_some() || self.dragging
    }

    /// Quando o laço precisa acordar por causa dela.
    pub fn wake_at(&self, now: Instant) -> Instant {
        if self.goal.is_some() || self.dragging {
            now + Duration::from_millis(30)
        } else if let Some((t, _)) = self.hold {
            t
        } else {
            self.next
        }
    }

    /// Começa a andar até um x. Devolve o passo para a página.
    fn go(&mut self, x: f64, speed: f64, then: Then, floor: &Floor, now: Instant) -> Option<Act> {
        let x = floor.clamp(x, self.half);
        let d = x - self.x;
        if d.abs() < 2.0 {
            self.x = x;
            return self.arrive(then, now);
        }
        self.goal = Some(Goal { x, speed: speed * self.scale, then });
        Some(Act::Walk { ms: (d.abs() / (speed * self.scale) * 1000.0) as u64, right: d > 0.0, fast: speed > 150.0 })
    }

    fn arrive(&mut self, then: Then, now: Instant) -> Option<Act> {
        match then {
            Then::Nothing => Some(Act::Stop),
            Then::Nudge => {
                // Um instante ali e volta para o passeio (ou para casa, se a hora chegou).
                self.next = now + Duration::from_millis(1600);
                Some(Act::Nudge)
            }
            Then::EnterHome | Then::GoToBed => {
                self.hold = Some((now + Duration::from_millis(320), then));
                Some(Act::Dive)
            }
        }
    }

    /// Sai de casa: aparece em cima da casinha e, depois do pulo, passeia.
    pub fn come_out(&mut self, door: f64, floor: &Floor, now: Instant) -> Option<Act> {
        if !self.home {
            return None;
        }
        self.home = false;
        self.x = floor.clamp(door, self.half);
        self.y = floor.at(self.x, self.half);
        self.out_until = now + self.secs(90, 240);
        self.hold = Some((now + Duration::from_millis(380), Then::Nothing));
        Some(Act::Rise)
    }

    /// Volta para a casinha andando.
    pub fn go_home(&mut self, door: f64, floor: &Floor, now: Instant) -> Option<Act> {
        if self.home {
            return None;
        }
        self.hold = None;
        self.errand = None;
        self.go(door, 110.0, Then::EnterHome, floor, now)
    }

    /// Fica fora, sem casa (Dock desligada ou de lado): parada no canto, no chão.
    pub fn stay_out(&mut self, x: f64, floor: &Floor) {
        self.home = false;
        self.goal = None;
        self.hold = None;
        self.x = floor.clamp(x, self.half);
        self.y = floor.at(self.x, self.half);
    }

    /// Puxada para fora da casinha pela pessoa: segue o mouse até soltar.
    pub fn pull(&mut self, x: f64, y: f64) {
        self.home = false;
        self.dragging = true;
        self.goal = None;
        self.hold = None;
        self.x = x;
        self.y = y;
    }

    /// Este ponto da tela cai em cima dela?
    pub fn covers(&self, x: f64, y: f64) -> bool {
        (x - self.x).abs() < 46.0 * self.scale && y > self.y - 112.0 * self.scale && y <= self.y
    }

    /// O corpo dela está dentro da Dock? Qualquer ponto da barra serve, desde
    /// que ela entre um pouco nela; perto da casinha, basta encostar.
    pub fn over_dock(&self, x: f64, y: f64, door: Option<f64>, floor: &Floor) -> bool {
        let (Some(d), Some((a, b, top))) = (door, floor.bar) else { return false };
        let inside = x > a && x < b && y > top + 12.0 * self.scale;
        let at_door = (x - d).abs() < 70.0 * self.scale && (y - top).abs() < 60.0 * self.scale;
        inside || at_door
    }

    /// Solta depois de arrastada: onde caiu. Dentro da Dock ela corre para a
    /// casinha e vai descansar; fora, fica por ali mais um tempo. Com `stay`
    /// falso (presa na Dock), volta para casa de onde estiver.
    pub fn dropped(&mut self, x: f64, y: f64, door: Option<f64>, floor: &Floor, stay: bool, now: Instant) -> Option<Act> {
        self.dragging = false;
        self.x = x;
        self.y = y;
        let bed = self.over_dock(x, y, door, floor);
        if let Some(d) = door.filter(|_| bed || !stay) {
            // Da ponta de uma barra larga até a porta, menos de um segundo.
            let speed = (320.0f64).max((x - d).abs() / self.scale / 0.8);
            return self.go(d, speed, if bed { Then::GoToBed } else { Then::EnterHome }, floor, now);
        }
        self.out_until = now + Duration::from_secs(300);
        self.next = now + self.secs(WANDER.0, WANDER.1);
        None
    }

    /// Foi para a caminha: nada de passeio pelos próximos 10 minutos.
    pub fn nap(&mut self, now: Instant) {
        self.next = now + Duration::from_secs(600);
    }

    /// Acordou antes: volta ao ritmo de sempre.
    pub fn woke(&mut self, now: Instant) {
        self.next = now + self.secs(WANDER.0, WANDER.1);
    }

    /// "Colocar para dormir", com ela fora: volta e abre a caminha.
    pub fn put_to_bed(&mut self, door: f64, floor: &Floor, now: Instant) -> Option<Act> {
        if self.home || self.dragging {
            return None;
        }
        self.hold = None;
        self.errand = None;
        self.go(door, 160.0, Then::GoToBed, floor, now)
    }

    /// Vai correndo até um ícone da Dock (o app que acabaram de abrir, ou um
    /// que ela quis ver), cutuca e volta.
    pub fn visit(&mut self, x: f64, door: Option<f64>, floor: &Floor, now: Instant) -> Option<Act> {
        // Um passeio sem destino pode mudar de rumo; indo para casa, não.
        let going = self.goal.is_some_and(|g| g.then != Then::Nothing);
        if self.dragging || going || self.hold.is_some() || floor.bar.is_none() {
            return None;
        }
        if self.home {
            let act = self.come_out(door?, floor, now);
            // Saiu só para isso: depois da visita, casa.
            self.out_until = now + Duration::from_secs(4);
            self.errand = Some(x);
            return act;
        }
        self.go(x, 320.0, Then::Nudge, floor, now)
    }

    /// Um quadro: anda e cai até o chão. Devolve o que mudou de fase.
    pub fn step(&mut self, dt: f64, floor: &Floor, now: Instant) -> Option<Act> {
        if self.dragging || self.home {
            return None;
        }
        if let Some((t, then)) = self.hold {
            if now < t {
                return None;
            }
            self.hold = None;
            if matches!(then, Then::EnterHome | Then::GoToBed) {
                self.home = true;
                if then == Then::GoToBed {
                    self.nap(now);
                }
                return Some(Act::Hidden { bed: then == Then::GoToBed });
            }
            if let Some(x) = self.errand.take() {
                return self.go(x, 320.0, Then::Nudge, floor, now);
            }
            // Acabou de sair: um passeio já.
            return self.stroll(floor, now);
        }
        let mut act = None;
        if let Some(g) = self.goal {
            let left = g.x - self.x;
            let move_by = g.speed * dt;
            if left.abs() <= move_by {
                self.x = g.x;
                self.goal = None;
                act = self.arrive(g.then, now);
            } else {
                self.x += move_by * left.signum();
            }
        }
        // Cai devagar até o chão; para subir na barra, um pulinho.
        let ground = floor.at(self.x, self.half);
        if self.y < ground {
            self.y = (self.y + 1200.0 * self.scale * dt).min(ground);
        } else {
            self.y = ground;
        }
        act
    }

    /// Um passeio em cada três vai até um ícone da Dock.
    pub fn curious(&mut self) -> bool {
        self.rand() < 0.33
    }

    /// Um passeio curto para um lado.
    fn stroll(&mut self, floor: &Floor, now: Instant) -> Option<Act> {
        let dx = (80.0 + self.rand() * 180.0) * self.scale * if self.rand() < 0.5 { -1.0 } else { 1.0 };
        self.go(self.x + dx, 90.0, Then::Nothing, floor, now)
    }

    /// Hora de decidir: sair de casa, passear ou voltar. `door` é o x da
    /// casinha (sem ela, nada de casa); `restless` é o humor que pede passeio.
    pub fn wander(&mut self, now: Instant, door: Option<f64>, floor: &Floor, restless: bool, sleeping: bool, quiet: bool) -> Option<Act> {
        if now < self.next || self.busy() {
            return None;
        }
        self.next = now + self.secs(WANDER.0, WANDER.1);
        if quiet {
            return None;
        }
        match (self.home, door) {
            (true, Some(d)) if !sleeping && (restless || self.rand() < 0.35) => self.come_out(d, floor, now),
            (true, _) => None,
            (false, Some(d)) if sleeping || now > self.out_until => self.go_home(d, floor, now),
            (false, _) if sleeping => None,
            (false, _) => self.stroll(floor, now),
        }
    }

    /// Algo para dizer com botões (iniciativa, build nova): sai de casa e
    /// fica até a pessoa responder.
    pub fn call_out(&mut self, door: Option<f64>, floor: &Floor, now: Instant) -> Option<Act> {
        let act = match door {
            Some(d) if self.home => self.come_out(d, floor, now),
            _ => None,
        };
        // Sem pressa de voltar: o balão fica até a resposta.
        self.out_until = now + Duration::from_secs(300);
        // Sem passeio logo depois de sair: ela fica ali, falando.
        self.hold = self.hold.map(|(t, _)| (t, Then::Nothing));
        self.next = now + Duration::from_secs(60);
        act
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn floor() -> Floor {
        Floor { bar: Some((1000.0, 2000.0, 1380.0)), ground: 1440.0, left: 0.0, right: 5120.0 }
    }

    #[test]
    fn pisa_na_barra_so_em_cima_dela() {
        let f = floor();
        assert_eq!(f.at(1500.0, 22.0), 1380.0);
        assert_eq!(f.at(990.0, 22.0), 1380.0, "metade do corpo na barra ainda é barra");
        assert_eq!(f.at(900.0, 22.0), 1440.0);
        assert_eq!(Floor { bar: None, ..f }.at(1500.0, 22.0), 1440.0);
    }

    #[test]
    fn sai_passeia_e_volta_para_casa() {
        let f = floor();
        let t0 = Instant::now();
        let mut w = Walker::new(t0, 1.0, 42);
        assert!(w.home);
        assert_eq!(w.come_out(1900.0, &f, t0), Some(Act::Rise));
        assert!(!w.home);
        assert_eq!((w.x, w.y), (1900.0, 1380.0));
        // Depois do pulo, começa a andar.
        let act = w.step(0.033, &f, t0 + Duration::from_millis(400));
        assert!(matches!(act, Some(Act::Walk { .. })), "{act:?}");
        let mut t = t0 + Duration::from_millis(400);
        let mut stopped = false;
        for _ in 0..400 {
            t += Duration::from_millis(33);
            if w.step(0.033, &f, t) == Some(Act::Stop) {
                stopped = true;
                break;
            }
        }
        assert!(stopped);
        assert!((w.x - 1900.0).abs() >= 79.0);
        // Volta, mergulha e some.
        assert!(matches!(w.go_home(1900.0, &f, t), Some(Act::Walk { .. })));
        let mut dived = false;
        for _ in 0..400 {
            t += Duration::from_millis(33);
            match w.step(0.033, &f, t) {
                Some(Act::Dive) => dived = true,
                Some(Act::Hidden { bed }) => {
                    assert!(!bed);
                    break;
                }
                _ => {}
            }
        }
        assert!(dived);
        assert!(w.home);
        assert!(!w.busy());
    }

    #[test]
    fn cai_da_barra_quando_sai_dela() {
        let f = floor();
        let t0 = Instant::now();
        let mut w = Walker::new(t0, 1.0, 7);
        w.stay_out(1010.0, &f);
        assert_eq!(w.y, 1380.0);
        w.go(700.0, 90.0, Then::Nothing, &f, t0);
        let mut t = t0;
        for _ in 0..200 {
            t += Duration::from_millis(33);
            w.step(0.033, &f, t);
        }
        assert_eq!(w.y, 1440.0);
        assert_eq!(w.x, 700.0);
    }

    #[test]
    fn dormindo_nao_sai_e_quem_esta_fora_volta() {
        let f = floor();
        let t0 = Instant::now();
        let mut w = Walker::new(t0, 1.0, 3);
        let later = t0 + Duration::from_secs(30);
        assert_eq!(w.wander(later, Some(1900.0), &f, true, true, false), None);
        assert!(w.home);
        w.stay_out(1500.0, &f);
        let much_later = later + Duration::from_secs(100);
        assert!(matches!(w.wander(much_later, Some(1900.0), &f, false, true, false), Some(Act::Walk { .. })));
    }

    #[test]
    fn inquieta_sai_de_casa_e_nao_passa_do_monitor() {
        let f = Floor { bar: None, ground: 1440.0, left: 0.0, right: 300.0 };
        let t0 = Instant::now();
        let mut w = Walker::new(t0, 1.0, 9);
        assert_eq!(w.wander(t0 + Duration::from_secs(30), Some(5000.0), &f, true, false, false), Some(Act::Rise));
        assert!(w.x <= 300.0 - w.half);
    }

    /// Deixa o tempo correr até ela parar; diz o que aconteceu no caminho.
    fn run(w: &mut Walker, f: &Floor, mut t: Instant) -> Vec<Act> {
        let mut acts = Vec::new();
        for _ in 0..400 {
            t += Duration::from_millis(33);
            acts.extend(w.step(0.033, f, t));
        }
        acts
    }

    #[test]
    fn solta_em_qualquer_ponto_da_dock_vai_para_a_caminha() {
        let f = floor();
        let t0 = Instant::now();
        for x in [1010.0, 1500.0, 1900.0] {
            let mut w = Walker::new(t0, 1.0, 5);
            w.pull(x, 1425.0);
            assert!(w.over_dock(x, 1425.0, Some(1900.0), &f));
            let first = w.dropped(x, 1425.0, Some(1900.0), &f, true, t0);
            assert!(matches!(first, Some(Act::Walk { .. } | Act::Dive)), "{first:?}");
            assert!(run(&mut w, &f, t0).contains(&Act::Hidden { bed: true }), "x = {x}");
            assert!(w.home && !w.busy());
        }
    }

    #[test]
    fn solta_fora_da_dock_fica_ali_e_presa_na_dock_volta() {
        let f = floor();
        let t0 = Instant::now();
        let mut w = Walker::new(t0, 1.0, 5);
        w.pull(400.0, 900.0);
        assert!(!w.over_dock(400.0, 900.0, Some(1900.0), &f));
        assert_eq!(w.dropped(400.0, 900.0, Some(1900.0), &f, true, t0), None);
        assert!(!w.home);
        run(&mut w, &f, t0);
        assert_eq!((w.x, w.y), (400.0, 1440.0), "cai até o chão");
        assert!(w.covers(420.0, 1400.0) && !w.covers(480.0, 1400.0) && !w.covers(400.0, 1300.0));
        // Com os pés só encostados na barra, longe da porta, ela fica de pé ali.
        w.pull(1300.0, 1381.0);
        assert_eq!(w.dropped(1300.0, 1381.0, Some(1900.0), &f, true, t0), None);
        // Presa na Dock: solta longe, volta para casa sem ir dormir.
        w.pull(400.0, 900.0);
        assert!(matches!(w.dropped(400.0, 900.0, Some(1900.0), &f, false, t0), Some(Act::Walk { .. })));
        assert!(run(&mut w, &f, t0).contains(&Act::Hidden { bed: false }));
    }

    #[test]
    fn visita_o_icone_cutuca_e_volta() {
        let f = floor();
        let t0 = Instant::now();
        let mut w = Walker::new(t0, 1.0, 11);
        assert_eq!(w.visit(1200.0, Some(1900.0), &f, t0), Some(Act::Rise));
        let acts = run(&mut w, &f, t0);
        assert!(acts.contains(&Act::Nudge), "{acts:?}");
        assert_eq!(w.x, 1200.0);
        let later = t0 + Duration::from_secs(20);
        assert!(matches!(w.wander(later, Some(1900.0), &f, false, false, false), Some(Act::Walk { .. })));
        assert!(run(&mut w, &f, later).contains(&Act::Hidden { bed: false }));
        // Sem a barra à vista não há ícone para visitar.
        assert_eq!(w.visit(1200.0, Some(1900.0), &Floor { bar: None, ..f }, later), None);
    }
}
