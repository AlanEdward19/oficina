import AppKit
import IOKit
import SwiftUI
import UniformTypeIdentifiers

// Enfeites dos temas e os widgets mais novos da Dock do Mac: temporizador,
// contagem regressiva, rede, captura de tela, favoritos, coleção de apps,
// AirDrop, prateleira de arquivos, teclado travado para limpar e ventoinhas.

// MARK: Enfeites dos temas

/// Desenho fixo por cima do fundo: listras da Bengala doce e estrelas da Meia-noite.
struct DockThemeArt: View {
    let theme: DockTheme
    let vertical: Bool

    var body: some View {
        switch theme {
        case .bengala:
            Canvas { ctx, size in
                let pink = Color(red: 1, green: 0.8, blue: 0.82)
                var x: CGFloat = -size.height
                while x < size.width + size.height {
                    var p = Path()
                    p.move(to: CGPoint(x: x, y: size.height))
                    p.addLine(to: CGPoint(x: x + size.height, y: 0))
                    p.addLine(to: CGPoint(x: x + size.height + 12, y: 0))
                    p.addLine(to: CGPoint(x: x + 12, y: size.height))
                    ctx.fill(p, with: .color(pink))
                    x += 24
                }
            }
        case .meiaNoite:
            Canvas { ctx, size in
                for i in 0..<Int(max(size.width, size.height) / 22) {
                    let x = DockSnow.noise(i, 1) * size.width, y = DockSnow.noise(i, 2) * size.height
                    let r = 0.5 + DockSnow.noise(i, 3) * 0.8
                    ctx.fill(Path(ellipseIn: CGRect(x: x, y: y, width: r * 2, height: r * 2)), with: .color(.white.opacity(0.35 + DockSnow.noise(i, 4) * 0.5)))
                }
            }
        case .prateleira:
            // A prateleira de vidro: um trapézio que afunila para o fundo, com a beirada da frente acesa.
            Canvas { ctx, size in
                guard !vertical else { return }
                let h = size.height * 0.5, top = size.height - h, inset = size.width * 0.06
                var shelf = Path()
                shelf.move(to: CGPoint(x: inset, y: top))
                shelf.addLine(to: CGPoint(x: size.width - inset, y: top))
                shelf.addLine(to: CGPoint(x: size.width, y: size.height - 7))
                shelf.addLine(to: CGPoint(x: 0, y: size.height - 7))
                shelf.closeSubpath()
                ctx.fill(shelf, with: .linearGradient(Gradient(colors: [Color(red: 0.93, green: 0.95, blue: 0.99).opacity(0.62), Color(red: 0.69, green: 0.77, blue: 0.88).opacity(0.55)]),
                                                      startPoint: CGPoint(x: 0, y: top), endPoint: CGPoint(x: 0, y: size.height - 7)))
                ctx.fill(Path(CGRect(x: inset, y: top, width: size.width - inset * 2, height: 1.5)), with: .color(.white.opacity(0.8)))
                ctx.fill(Path(CGRect(x: 0, y: size.height - 7, width: size.width, height: 7)),
                         with: .linearGradient(Gradient(colors: [.white, Color(red: 0.88, green: 0.92, blue: 0.97), Color(red: 0.51, green: 0.6, blue: 0.73)]),
                                               startPoint: CGPoint(x: 0, y: size.height - 7), endPoint: CGPoint(x: 0, y: size.height)))
            }
        case .vidroLiquido:
            // O vidro líquido: quase sem cor, com a luz batendo no canto de cima e um brilho fraco embaixo.
            Canvas { ctx, size in
                ctx.fill(Path(CGRect(origin: .zero, size: size)), with: .radialGradient(Gradient(colors: [.white.opacity(0.38), .clear]),
                                                                                         center: CGPoint(x: size.width * 0.12, y: -size.height * 0.3), startRadius: 0, endRadius: size.width * 0.3))
                ctx.fill(Path(CGRect(origin: .zero, size: size)), with: .radialGradient(Gradient(colors: [.white.opacity(0.16), .clear]),
                                                                                         center: CGPoint(x: size.width * 0.92, y: size.height * 1.3), startRadius: 0, endRadius: size.width * 0.25))
                ctx.fill(Path(CGRect(x: 0, y: 0, width: size.width, height: 1.5)), with: .color(.white.opacity(0.75)))
                ctx.fill(Path(CGRect(x: 0, y: size.height - 1, width: size.width, height: 1)), with: .color(.white.opacity(0.3)))
            }
        case .galaxia, .ladoSombrio:
            // Estrelas e uma lâmina de luz na beirada de cima.
            Canvas { ctx, size in
                for i in 0..<Int(max(size.width, size.height) / 30) {
                    let x = DockSnow.noise(i, 11) * size.width, y = DockSnow.noise(i, 12) * size.height
                    let r = 0.5 + DockSnow.noise(i, 13) * 0.7
                    ctx.fill(Path(ellipseIn: CGRect(x: x, y: y, width: r * 2, height: r * 2)), with: .color(.white.opacity(0.3 + DockSnow.noise(i, 14) * 0.6)))
                }
                let c = theme.stroke
                if vertical {
                    var glow = ctx
                    glow.addFilter(.blur(radius: 3))
                    glow.fill(Path(CGRect(x: 0, y: 0, width: 5, height: size.height)), with: .color(c.opacity(0.9)))
                    ctx.fill(Path(CGRect(x: 0, y: 0, width: 1.5, height: size.height)), with: .color(.white))
                } else {
                    var glow = ctx
                    glow.addFilter(.blur(radius: 3))
                    glow.fill(Path(CGRect(x: 0, y: 0, width: size.width, height: 5)), with: .color(c.opacity(0.9)))
                    ctx.fill(Path(CGRect(x: 0, y: 0, width: size.width, height: 1.5)), with: .color(.white))
                }
            }
        case .mutante:
            // Painéis amarelos nas pontas e um cinto embaixo.
            Canvas { ctx, size in
                let y = Color(red: 1, green: 0.8, blue: 0), k = Color(red: 0.06, green: 0.08, blue: 0.11)
                let len = vertical ? size.height : size.width, cross = vertical ? size.width : size.height
                let rect = { (a: CGFloat, b: CGFloat, c: CGFloat, d: CGFloat) in vertical ? CGRect(x: c, y: a, width: d, height: b) : CGRect(x: a, y: c, width: b, height: d) }
                ctx.fill(Path(rect(0, 12, 0, cross)), with: .color(y))
                ctx.fill(Path(rect(12, 2, 0, cross)), with: .color(k))
                ctx.fill(Path(rect(len - 14, 2, 0, cross)), with: .color(k))
                ctx.fill(Path(rect(len - 12, 12, 0, cross)), with: .color(y))
                ctx.fill(Path(rect(14, len - 28, cross - 9, 1)), with: .color(k.opacity(0.9)))
                ctx.fill(Path(rect(14, len - 28, cross - 8, 3)), with: .color(y.opacity(0.9)))
            }
        case .armadura:
            // Faixas douradas em cima e embaixo, e o brilho do metal.
            Canvas { ctx, size in
                let gold = theme.stroke
                ctx.fill(Path(CGRect(x: 0, y: 0, width: size.width, height: size.height * 0.4)),
                         with: .linearGradient(Gradient(colors: [.white.opacity(0.28), .clear]), startPoint: .zero, endPoint: CGPoint(x: 0, y: size.height * 0.4)))
                if vertical {
                    ctx.fill(Path(CGRect(x: 0, y: 0, width: 2, height: size.height)), with: .color(gold))
                    ctx.fill(Path(CGRect(x: size.width - 2, y: 0, width: 2, height: size.height)), with: .color(gold))
                } else {
                    ctx.fill(Path(CGRect(x: 0, y: 0, width: size.width, height: 2)), with: .color(gold))
                    ctx.fill(Path(CGRect(x: 0, y: size.height - 2, width: size.width, height: 2)), with: .color(gold))
                }
            }
        case .juizoFinal:
            // Placas de ferro com rebites e um brilho verde por baixo.
            Canvas { ctx, size in
                let len = vertical ? size.height : size.width, cross = vertical ? size.width : size.height
                let at = { (a: CGFloat, c: CGFloat) in vertical ? CGPoint(x: c, y: a) : CGPoint(x: a, y: c) }
                var a: CGFloat = 103
                while a < len {
                    let p = at(a, 0)
                    ctx.fill(Path(CGRect(x: p.x, y: p.y, width: vertical ? cross : 1, height: vertical ? 1 : cross)), with: .color(.black.opacity(0.6)))
                    a += 104
                }
                a = 7
                while a < len {
                    for c in [6, cross - 6] {
                        let p = at(a, c)
                        ctx.fill(Path(ellipseIn: CGRect(x: p.x - 1.7, y: p.y - 1.7, width: 3.4, height: 3.4)), with: .color(Color(red: 0.16, green: 0.18, blue: 0.19)))
                        ctx.fill(Path(ellipseIn: CGRect(x: p.x - 1.3, y: p.y - 1.3, width: 2.6, height: 2.6)), with: .color(Color(red: 0.6, green: 0.64, blue: 0.66)))
                    }
                    a += 52
                }
                let green = Color(red: 0.18, green: 0.82, blue: 0.42)
                let band = vertical ? CGRect(x: 0, y: 0, width: 8, height: size.height) : CGRect(x: 0, y: size.height - 8, width: size.width, height: 8)
                ctx.fill(Path(band), with: .linearGradient(Gradient(colors: [.clear, green.opacity(0.8)]),
                                                           startPoint: vertical ? CGPoint(x: 8, y: 0) : CGPoint(x: 0, y: band.minY),
                                                           endPoint: vertical ? .zero : CGPoint(x: 0, y: band.maxY)))
            }
        default:
            EmptyView()
        }
    }
}

/// Velas (Magia), o núcleo brilhante (Armadura) e as faíscas verdes (Juízo
/// Final) em cima da barra. As chamas tremulam e as faíscas sobem só uns
/// segundos, de tempos em tempos, a 24 quadros por segundo; no resto do
/// tempo (e com "Reduzir movimento") nada é redesenhado.
struct DockThemeFx: View {
    let theme: DockTheme
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @ObservedObject private var power = DockPower.shared
    /// "Reduzir movimento" ou a economia de bateria.
    private var reduce: Bool { reduceMotion || power.saving }
    @State private var live = false
    @State private var start = Date()
    /// Para os prints de teste: o desenho parado neste segundo da animação.
    private let still = ProcessInfo.processInfo.environment["OFICINA_ENFEITE"].flatMap(Double.init)

    static let height: CGFloat = 60

    var body: some View {
        if theme == .armadura {
            Circle()
                .fill(RadialGradient(colors: [.white, Color(red: 0.72, green: 0.96, blue: 1), Color(red: 0.16, green: 0.82, blue: 1), Color(red: 0.04, green: 0.35, blue: 0.48)],
                                     center: .center, startRadius: 0, endRadius: 8))
                .overlay(Circle().strokeBorder(theme.stroke, lineWidth: 2))
                .frame(width: 18, height: 18)
                .shadow(color: Color(red: 0.35, green: 0.86, blue: 1).opacity(0.7), radius: 6)
                .offset(y: -9)
                .allowsHitTesting(false)
        } else if theme.magic || theme == .juizoFinal {
            TimelineView(.animation(minimumInterval: 1.0 / 24, paused: !live || reduce || still != nil)) { ctx in
                Canvas { g, size in
                    let t: Double? = still ?? (live && !reduce ? ctx.date.timeIntervalSince(start) : nil)
                    if theme.magic { candles(&g, size, t: t) } else if let t { embers(&g, size, t: t) }
                }
            }
            .frame(height: Self.height)
            .offset(y: -Self.height)
            .allowsHitTesting(false)
            .task(id: theme) { await loop() }
        }
    }

    private func loop() async {
        guard still == nil else { return }
        let (rest, run) = theme.magic ? (60.0, 4.0) : (90.0, 4.6)
        while !Task.isCancelled {
            start = Date()
            live = true
            try? await Task.sleep(for: .seconds(run))
            live = false
            try? await Task.sleep(for: .seconds(rest))
        }
    }

    private func candles(_ g: inout GraphicsContext, _ size: CGSize, t: Double?) {
        let n = max(5, Int(size.width / 64))
        let wax = Gradient(colors: [Color(red: 0.9, green: 0.86, blue: 0.78), Color(red: 1, green: 0.98, blue: 0.94), Color(red: 0.82, green: 0.78, blue: 0.67)])
        let fire = Gradient(colors: [Color(red: 1, green: 0.98, blue: 0.88), Color(red: 1, green: 0.79, blue: 0.29), Color(red: 1, green: 0.54, blue: 0.12), .clear])
        for i in 0..<n {
            let x = (CGFloat(i) + 0.5) / CGFloat(n) * size.width
            let top = size.height - 26 - CGFloat((i * 7) % 13)
            let body = CGRect(x: x - 2.5, y: top, width: 5, height: 13)
            g.fill(Path(roundedRect: body, cornerRadius: 1), with: .linearGradient(wax, startPoint: CGPoint(x: body.minX, y: 0), endPoint: CGPoint(x: body.maxX, y: 0)))
            let k = t.map { 0.86 + 0.14 * CGFloat(sin($0 * 22 + Double(i) * 1.7)) } ?? 1
            let fh = 8 * k, fw = 6 * (0.88 + 0.12 * k)
            let flame = CGRect(x: x - fw / 2, y: top - fh - 1, width: fw, height: fh)
            var glow = g
            glow.addFilter(.blur(radius: 4))
            glow.fill(Path(ellipseIn: flame.insetBy(dx: -3, dy: -3)), with: .color(Color(red: 1, green: 0.75, blue: 0.31).opacity(0.55)))
            g.fill(Path(ellipseIn: flame), with: .radialGradient(fire, center: CGPoint(x: flame.midX, y: flame.maxY - fh * 0.3), startRadius: 0, endRadius: fh * 0.75))
        }
    }

    private func embers(_ g: inout GraphicsContext, _ size: CGSize, t: Double) {
        let green = Color(red: 0.18, green: 0.82, blue: 0.42), core = Color(red: 0.62, green: 1, blue: 0.75)
        for i in 0..<8 {
            let d = ((Double(i) * 0.53).truncatingRemainder(dividingBy: 2.4) / 0.4).rounded() * 0.4
            guard t >= d, t < d + 2.4 else { continue }
            let p = CGFloat((t - d) / 2.4)
            let rise = 1 - (1 - p) * (1 - p)
            let a = p < 0.15 ? p / 0.15 : 1 - (p - 0.15) / 0.85
            let dx = CGFloat(i % 2 == 1 ? 1 : -1) * CGFloat(4 + (i * 5) % 12)
            let x = CGFloat(6 + (i * 37) % 88) / 100 * size.width + dx * rise
            let y = size.height - 2 - 46 * rise
            var glow = g
            glow.addFilter(.blur(radius: 3))
            glow.fill(Path(ellipseIn: CGRect(x: x - 4, y: y - 4, width: 8, height: 8)), with: .color(green.opacity(0.85 * a)))
            g.fill(Path(ellipseIn: CGRect(x: x - 1.5, y: y - 1.5, width: 3, height: 3)), with: .color(core.opacity(a)))
        }
    }
}

/// Pisca-pisca (Natal) ou abóboras (Halloween) na beirada de cima da barra. Fixos: sem animação.
struct DockGarland: View {
    let theme: DockTheme
    let vertical: Bool

    private var colors: [Color] {
        switch theme {
        case .noiteDeNeve: return [.white, Color(red: 0.62, green: 0.83, blue: 1)]
        case .bengala: return [Color(red: 1, green: 0.23, blue: 0.19), .white, Color(red: 0.19, green: 0.82, blue: 0.35), .white]
        case .natal: return [Color(red: 1, green: 0.23, blue: 0.19), Color(red: 1, green: 0.84, blue: 0.04), Color(red: 0.19, green: 0.82, blue: 0.35), Color(red: 0.04, green: 0.52, blue: 1)]
        default: return [Color(red: 1, green: 0.54, blue: 0.12)]
        }
    }

    var body: some View {
        if let family = theme.family {
            GeometryReader { g in
                let length = vertical ? g.size.height : g.size.width
                let n = max(5, Int(length / (family == .natal ? 26 : 44)))
                let layout = vertical ? AnyLayout(VStackLayout(spacing: 0)) : AnyLayout(HStackLayout(spacing: 0))
                layout {
                    ForEach(0..<n, id: \.self) { i in
                        let c = colors[i % colors.count]
                        Group {
                            if family == .natal {
                                Capsule().fill(c).frame(width: 5, height: 7).shadow(color: c, radius: 3)
                            } else {
                                Ellipse().fill(RadialGradient(colors: [Color(red: 1, green: 0.7, blue: 0.36), Color(red: 1, green: 0.48, blue: 0), Color(red: 0.76, green: 0.3, blue: 0)], center: .init(x: 0.35, y: 0.35), startRadius: 0, endRadius: 6))
                                    .frame(width: 9, height: 8).shadow(color: c.opacity(0.8), radius: 3)
                            }
                        }
                        .frame(maxWidth: vertical ? nil : .infinity, maxHeight: vertical ? .infinity : nil)
                    }
                }
                .frame(width: vertical ? 8 : g.size.width, height: vertical ? g.size.height : 8)
            }
            .frame(width: vertical ? 8 : nil, height: vertical ? nil : 8)
            .offset(x: 0, y: vertical ? 0 : -3)
            .allowsHitTesting(false)
        }
    }
}

/// Neve em nevadas: cai uns 20 s e para 60 s, a 24 quadros por segundo. Fora
/// da nevada (e com "Reduzir movimento" ligado) nada é redesenhado.
struct DockSnow: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @ObservedObject private var power = DockPower.shared
    /// "Reduzir movimento" ou a economia de bateria.
    private var reduce: Bool { reduceMotion || power.saving }
    @State private var snowing = true
    @State private var start = Date()

    /// Um número entre 0 e 1 que só depende de (i, k): flocos e estrelas sempre no mesmo lugar.
    static func noise(_ i: Int, _ k: Int) -> CGFloat {
        let v = sin(Double(i) * 12.9898 + Double(k) * 78.233) * 43758.5453
        return CGFloat(v - v.rounded(.down))
    }

    var body: some View {
        TimelineView(.animation(minimumInterval: 1.0 / 24, paused: !snowing || reduce)) { ctx in
            Canvas { g, size in
                guard snowing, !reduce else { return }
                let t = ctx.date.timeIntervalSince(start)
                for i in 0..<DockSnowPile.shared.flakes {
                    let speed = 14 + Self.noise(i, 5) * 22
                    let y = (Self.noise(i, 6) * size.height + CGFloat(t) * speed).truncatingRemainder(dividingBy: size.height)
                    let x = Self.noise(i, 7) * size.width + CGFloat(sin(t * 0.9 + Double(i))) * 6
                    let r = 1 + Self.noise(i, 8) * 1.6
                    g.fill(Path(ellipseIn: CGRect(x: x, y: y, width: r * 2, height: r * 2)), with: .color(.white.opacity(0.85 * (1 - y / size.height * 0.5))))
                }
            }
        }
        .allowsHitTesting(false)
        .task {
            while !Task.isCancelled {
                start = Date()
                snowing = true
                try? await Task.sleep(nanoseconds: 20_000_000_000)
                if !reduce { await MainActor.run { DockSnowPile.shared.snowfall() } }
                snowing = false
                try? await Task.sleep(nanoseconds: 60_000_000_000)
            }
        }
    }
}

/// A neve que fica em cima da barra (tema de Natal): 48 montinhos guardados entre
/// aberturas. Cada nevada soma um pouco; funda, aparecem bonecos de neve e, cheia,
/// o limpa-neve passa uma vez. Entre nevadas nada é redesenhado.
@MainActor final class DockSnowPile: ObservableObject {
    static let shared = DockSnowPile()
    static let count = 48
    static let maxHeight: CGFloat = 13
    @Published private(set) var heights: [CGFloat]
    /// De 0 a 1 enquanto o limpa-neve atravessa a barra.
    @Published private(set) var plowAt: CGFloat?
    /// Bonecos de neve: nascem com a pilha funda e ficam até alguém desmanchar.
    @Published private(set) var men: [DockSnowman]
    private var lastFall = Date.distantPast
    static let menAt: [(x: CGFloat, need: CGFloat)] = [(0.2, 5), (0.8, 9)]

    /// Leve, normal ou nevasca (0, 1, 2).
    var intensity: Int { UserDefaults.standard.object(forKey: "dockSnowIntensity") as? Int ?? 1 }
    var flakes: Int { [18, 40, 90][min(max(intensity, 0), 2)] }

    init() {
        let saved = (UserDefaults.standard.array(forKey: "dockSnowPile") ?? []).compactMap { ($0 as? NSNumber)?.doubleValue ?? Double($0 as? String ?? "") }
        heights = saved.count == Self.count ? saved.map { min(max(CGFloat($0), 0), Self.maxHeight) } : Array(repeating: 0, count: Self.count)
        men = (UserDefaults.standard.data(forKey: "dockSnowmen")).flatMap { try? JSONDecoder().decode([DockSnowman].self, from: $0) } ?? []
    }

    private func saveMen() { UserDefaults.standard.set(try? JSONEncoder().encode(men), forKey: "dockSnowmen") }

    /// A pilha chegou na altura: nasce o boneco daquele lugar, com roupa sorteada.
    private func buildMen() {
        var made = false
        for spot in Self.menAt where average >= spot.need && !men.contains(where: { ($0.slot ?? $0.x) == spot.x }) {
            men.append(DockSnowman(x: spot.x, hat: Int.random(in: 0..<3), scarf: Int.random(in: 0..<4), slot: spot.x))
            made = true
        }
        if made { saveMen() }
    }

    func dressMen() {
        for i in men.indices { dress(i, save: false) }
        saveMen()
    }

    /// Dois cliques num boneco: chapéu e cachecol seguintes.
    func dress(_ i: Int, save: Bool = true) {
        guard men.indices.contains(i) else { return }
        men[i].hat = (men[i].hat + 1) % 3
        men[i].scarf = (men[i].scarf + 1) % 4
        if save { saveMen() }
    }

    /// Arrastando um boneco pela barra; solto, fica guardado onde parou.
    func move(_ i: Int, to x: CGFloat, done: Bool) {
        guard men.indices.contains(i) else { return }
        men[i].x = min(max(x, 0.04), 0.96)
        if done { saveMen() }
    }

    func meltMen() {
        men = []
        saveMen()
    }

    /// O montinho embaixo de um boneco fica: o limpa-neve passa por trás.
    private func underMan(_ i: Int) -> Bool {
        let f = (CGFloat(i) + 0.5) / CGFloat(Self.count)
        return men.contains { abs($0.x - f) < 0.025 }
    }

    var average: CGFloat { heights.reduce(0, +) / CGFloat(Self.count) }

    private func save() {
        UserDefaults.standard.set(heights.map { (Double($0) * 10).rounded() / 10 }, forKey: "dockSnowPile")
    }

    /// Uma nevada a mais: cada montinho ganha um pouco, uns mais que outros.
    /// Com várias telas, cada Dock neva junto: conta uma vez só.
    func snowfall() {
        guard Date().timeIntervalSince(lastFall) > 30 else { return }
        lastFall = Date()
        let seed = Int(Date().timeIntervalSince1970 / 60) % 89 + 11
        let k: CGFloat = [0.5, 1, 1.6][min(max(intensity, 0), 2)]
        heights = heights.indices.map { min(Self.maxHeight, heights[$0] + (0.5 + DockSnow.noise($0, seed) * 0.9) * k) }
        save()
        buildMen()
        if average >= Self.maxHeight * 0.92 { plow() }
    }

    /// O limpa-neve: atravessa a barra em 5 s e deixa só um fiapo de neve.
    func plow() {
        guard plowAt == nil, average > 0.3 else { return }
        if DockPower.calm {
            heights = heights.indices.map { underMan($0) ? heights[$0] : 0 }
            save()
            return
        }
        plowAt = 0
        Task { @MainActor in
            let start = Date()
            while true {
                let k = min(1, CGFloat(Date().timeIntervalSince(start) / 5))
                plowAt = k
                let x = -0.05 + 1.1 * k
                heights = heights.indices.map { (CGFloat($0) + 0.5) / CGFloat(Self.count) < x - 0.01 && !underMan($0) ? min(heights[$0], 0.4) : heights[$0] }
                if k >= 1 { break }
                try? await Task.sleep(nanoseconds: 41_000_000)
            }
            plowAt = nil
            save()
        }
    }
}

struct DockSnowman: Codable, Equatable {
    var x: CGFloat
    var hat: Int
    var scarf: Int
    /// Onde nasceu (o lugar dele na lista), mesmo depois de arrastado.
    var slot: CGFloat? = nil
}

/// Desenha a pilha, os bonecos de neve e o limpa-neve logo acima da barra.
struct DockSnowCap: View {
    @ObservedObject var pile = DockSnowPile.shared

    var body: some View {
        Canvas { g, size in
            let n = DockSnowPile.count, hs = pile.heights
            guard pile.average > 0.05 || pile.plowAt != nil || !pile.men.isEmpty else { return }
            let base = size.height - 2, left: CGFloat = 8, w = size.width - 16
            func x(_ i: Int) -> CGFloat { left + (CGFloat(i) + 0.5) / CGFloat(n) * w }
            var path = Path()
            path.move(to: CGPoint(x: left, y: base))
            path.addLine(to: CGPoint(x: x(0), y: base - hs[0]))
            for i in 1..<n {
                let p0 = CGPoint(x: x(i - 1), y: base - hs[i - 1]), p1 = CGPoint(x: x(i), y: base - hs[i])
                path.addQuadCurve(to: CGPoint(x: (p0.x + p1.x) / 2, y: (p0.y + p1.y) / 2), control: p0)
            }
            path.addLine(to: CGPoint(x: x(n - 1), y: base - hs[n - 1]))
            path.addLine(to: CGPoint(x: left + w, y: base))
            path.closeSubpath()
            g.drawLayer { l in
                l.addFilter(.shadow(color: Color(red: 0.35, green: 0.55, blue: 0.8).opacity(0.35), radius: 1.5, y: 1))
                l.fill(path, with: .color(.white))
            }
            let plowX = pile.plowAt.map { left + (-0.05 + 1.1 * $0) * w }
            if let p = plowX { truck(g, at: CGPoint(x: p, y: base + 1)) }
            for man in pile.men {
                let sx = left + man.x * w
                let i = min(n - 1, max(0, Int(man.x * CGFloat(n))))
                snowman(g, at: CGPoint(x: sx, y: base - hs[i] + 2), scale: 0.9, man: man)
            }
        }
        .allowsHitTesting(false)
        .overlay {
            // Os bonecos são de mexer: arraste pela barra, dois cliques trocam a roupa.
            GeometryReader { geo in
                let w = geo.size.width - 16, n = DockSnowPile.count
                ForEach(Array(pile.men.enumerated()), id: \.offset) { i, man in
                    let h = pile.heights[min(n - 1, max(0, Int(man.x * CGFloat(n))))]
                    Color.white.opacity(0.001)
                        .frame(width: 22, height: 34)
                        .position(x: 8 + man.x * w, y: geo.size.height - h - 15)
                        .gesture(DragGesture(minimumDistance: 3, coordinateSpace: .named("neve"))
                            .onChanged { pile.move(i, to: ($0.location.x - 8) / w, done: false) }
                            .onEnded { pile.move(i, to: ($0.location.x - 8) / w, done: true) })
                        .simultaneousGesture(TapGesture(count: 2).onEnded { pile.dress(i) })
                        .help(tr("Arraste para levar; dois cliques trocam a roupa"))
                }
            }
            .coordinateSpace(name: "neve")
        }
    }

    private func snowman(_ g: GraphicsContext, at p: CGPoint, scale s: CGFloat, man: DockSnowman) {
        var c = g
        c.translateBy(x: p.x, y: p.y)
        c.scaleBy(x: s, y: s)
        let edge = Color(red: 0.47, green: 0.59, blue: 0.75).opacity(0.55)
        let red = Color(red: 0.9, green: 0.28, blue: 0.3), ink = Color(red: 0.11, green: 0.11, blue: 0.12)
        let balls: [(CGFloat, CGFloat)] = [(-6, 6.5), (-16, 5), (-24.5, 4)]
        for (cy, r) in balls {
            let e = Path(ellipseIn: CGRect(x: -r, y: cy - r, width: r * 2, height: r * 2))
            c.fill(e, with: .color(.white))
            c.stroke(e, with: .color(edge), lineWidth: 0.8)
        }
        let scarves = [red, Color(red: 0.19, green: 0.64, blue: 0.42), Color(red: 0.24, green: 0.39, blue: 0.87), Color(red: 1, green: 0.8, blue: 0)]
        let scarf = scarves[man.scarf % scarves.count]
        c.fill(Path(CGRect(x: -4.6, y: -21, width: 9.2, height: 2.2)), with: .color(scarf))
        c.fill(Path(CGRect(x: 1.6, y: -21, width: 2.2, height: 5)), with: .color(scarf))
        var arms = Path()
        arms.move(to: CGPoint(x: -4.5, y: -17)); arms.addLine(to: CGPoint(x: -10, y: -21))
        arms.move(to: CGPoint(x: 4.5, y: -17)); arms.addLine(to: CGPoint(x: 10, y: -20.5))
        c.stroke(arms, with: .color(Color(red: 0.48, green: 0.29, blue: 0.13)), lineWidth: 0.9)
        if man.hat % 3 == 0 {
            c.fill(Path(CGRect(x: -4.5, y: -29.2, width: 9, height: 1.4)), with: .color(ink))
            c.fill(Path(CGRect(x: -3, y: -35, width: 6, height: 6)), with: .color(ink))
            c.fill(Path(CGRect(x: -3, y: -30.6, width: 6, height: 1.1)), with: .color(red))
        } else {
            var cap = Path()
            cap.move(to: CGPoint(x: -4.2, y: -27.6))
            cap.addQuadCurve(to: CGPoint(x: 4.2, y: -27.6), control: CGPoint(x: 0, y: -36))
            cap.closeSubpath()
            c.fill(cap, with: .color(man.hat % 3 == 1 ? red : Color(red: 0.24, green: 0.39, blue: 0.87)))
            c.fill(Path(CGRect(x: -4.4, y: -28.6, width: 8.8, height: 1.8)), with: .color(.white))
            c.fill(Path(ellipseIn: CGRect(x: -1.6, y: -35, width: 3.2, height: 3.2)), with: .color(.white))
        }
        let dots: [(CGFloat, CGFloat)] = [(-1.5, -25.6), (1.5, -25.6), (0, -16.5), (0, -13.5), (0, -10.5)]
        for (ex, ey) in dots {
            c.fill(Path(ellipseIn: CGRect(x: ex - 0.7, y: ey - 0.7, width: 1.4, height: 1.4)), with: .color(ink))
        }
        var nose = Path()
        nose.move(to: CGPoint(x: 0, y: -24.6))
        nose.addLine(to: CGPoint(x: 5, y: -23.8))
        nose.addLine(to: CGPoint(x: 0, y: -23))
        nose.closeSubpath()
        c.fill(nose, with: .color(.orange))
    }

    private func truck(_ g: GraphicsContext, at p: CGPoint) {
        var c = g
        c.translateBy(x: p.x, y: p.y)
        c.scaleBy(x: 1.55, y: 1.55)
        let yellow = Color(red: 1, green: 0.8, blue: 0), ink = Color(red: 0.11, green: 0.11, blue: 0.12)
        c.fill(Path(CGRect(x: -22, y: -12, width: 16, height: 9)), with: .color(yellow))
        c.fill(Path(CGRect(x: -14, y: -18, width: 8, height: 7)), with: .color(yellow))
        c.fill(Path(CGRect(x: -12.5, y: -16.5, width: 5, height: 4)), with: .color(Color(red: 0.62, green: 0.83, blue: 1)))
        var blade = Path()
        blade.move(to: CGPoint(x: -5, y: -14))
        blade.addLine(to: CGPoint(x: 1, y: -14))
        blade.addLine(to: CGPoint(x: 3, y: -1))
        blade.addLine(to: CGPoint(x: -5, y: -1))
        blade.closeSubpath()
        c.fill(blade, with: .color(Color(red: 0.56, green: 0.56, blue: 0.58)))
        for wx in [CGFloat(-19), -10] {
            c.fill(Path(ellipseIn: CGRect(x: wx - 3, y: -5.5, width: 6, height: 6)), with: .color(ink))
        }
        c.fill(Path(CGRect(x: -12, y: -20, width: 3, height: 2)), with: .color(.orange))
    }
}

// MARK: Dados dos widgets novos

struct DockCountdown: Codable, Equatable {
    var title: String
    var date: Date
}

struct DockBookmark: Codable, Equatable, Identifiable {
    var id = UUID().uuidString
    var title: String
    var url: String
}

struct DockNet: Equatable {
    var down: Double
    var up: Double
}

/// Bytes por segundo em texto curto: 820 B, 12k, 3,4M.
func dockRate(_ b: Double) -> String {
    if b >= 1e6 { return String(format: b >= 1e7 ? "%.0fM" : "%.1fM", b / 1e6).replacingOccurrences(of: ".", with: ",") }
    if b >= 1e3 { return "\(Int((b / 1e3).rounded()))k" }
    return "\(Int(b.rounded())) B"
}

/// Dias de hoje até a data; negativo se já passou.
func dockDaysTo(_ date: Date, from now: Date = Date()) -> Int {
    let cal = Calendar.current
    return cal.dateComponents([.day], from: cal.startOfDay(for: now), to: cal.startOfDay(for: date)).day ?? 0
}

extension DockFeeds {
    /// Totais das placas ligadas (sem a de loopback), pelo próprio kernel.
    func measureNet() {
        var list: UnsafeMutablePointer<ifaddrs>?
        guard getifaddrs(&list) == 0, let first = list else { return }
        defer { freeifaddrs(list) }
        var rx: UInt64 = 0, tx: UInt64 = 0
        var p: UnsafeMutablePointer<ifaddrs>? = first
        while let a = p {
            let flags = Int32(a.pointee.ifa_flags)
            if let addr = a.pointee.ifa_addr, addr.pointee.sa_family == UInt8(AF_LINK), flags & IFF_UP != 0, flags & IFF_LOOPBACK == 0,
               let data = a.pointee.ifa_data?.assumingMemoryBound(to: if_data.self) {
                rx += UInt64(data.pointee.ifi_ibytes)
                tx += UInt64(data.pointee.ifi_obytes)
            }
            p = a.pointee.ifa_next
        }
        let now = Date()
        if let last = lastNet {
            let dt = now.timeIntervalSince(last.at)
            // Os contadores são de 32 bits: quando dão a volta, a medida é descartada.
            if dt > 0.2, rx >= last.rx, tx >= last.tx { setNet(DockNet(down: Double(rx - last.rx) / dt, up: Double(tx - last.tx) / dt)) }
        }
        lastNet = (rx, tx, now)
    }

    func measureFans() {
        setFans(DockSMC.fanSpeeds())
    }
}

// MARK: Ventoinhas (só leitura, pelo SMC)

enum DockSMC {
    private typealias Bytes = (UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8,
                               UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8, UInt8)

    /// O mesmo formato da estrutura do SMC (80 bytes).
    private struct KeyData {
        struct Vers { var major: UInt8 = 0, minor: UInt8 = 0, build: UInt8 = 0, reserved: UInt8 = 0, release: UInt16 = 0 }
        struct Limit { var version: UInt16 = 0, length: UInt16 = 0, cpu: UInt32 = 0, gpu: UInt32 = 0, mem: UInt32 = 0 }
        struct Info { var size: UInt32 = 0, type: UInt32 = 0, attributes: UInt8 = 0 }
        var key: UInt32 = 0
        var vers = Vers()
        var limit = Limit()
        var info = Info()
        var padding: UInt16 = 0
        var result: UInt8 = 0
        var status: UInt8 = 0
        var data8: UInt8 = 0
        var data32: UInt32 = 0
        var bytes: Bytes = (0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0)
    }

    private static func code(_ s: String) -> UInt32 { s.utf8.reduce(0) { $0 << 8 | UInt32($1) } }

    private static func call(_ conn: io_connect_t, _ input: inout KeyData) -> KeyData? {
        var output = KeyData()
        var size = MemoryLayout<KeyData>.stride
        let r = IOConnectCallStructMethod(conn, 2, &input, MemoryLayout<KeyData>.stride, &output, &size)
        return r == kIOReturnSuccess && output.result == 0 ? output : nil
    }

    private static func read(_ conn: io_connect_t, _ key: String) -> (type: UInt32, bytes: [UInt8])? {
        var input = KeyData()
        input.key = code(key)
        input.data8 = 9
        guard let info = call(conn, &input)?.info, info.size > 0 else { return nil }
        input.info.size = info.size
        input.data8 = 5
        guard let out = call(conn, &input) else { return nil }
        let all = withUnsafeBytes(of: out.bytes) { Array($0) }
        return (info.type, Array(all.prefix(Int(min(info.size, 32)))))
    }

    /// Rotações de cada ventoinha. Vazio num Mac sem ventoinha (ou numa máquina virtual).
    static func fanSpeeds() -> [Int] {
        let service = IOServiceGetMatchingService(kIOMainPortDefault, IOServiceMatching("AppleSMC"))
        guard service != 0 else { return [] }
        defer { IOObjectRelease(service) }
        var conn: io_connect_t = 0
        guard IOServiceOpen(service, mach_task_self_, 0, &conn) == kIOReturnSuccess else { return [] }
        defer { IOServiceClose(conn) }
        guard let n = read(conn, "FNum")?.bytes.first, n > 0 else { return [] }
        return (0..<min(Int(n), 4)).compactMap { i in
            guard let v = read(conn, "F\(i)Ac") else { return nil }
            if v.type == code("flt "), v.bytes.count >= 4 {
                let f = v.bytes.withUnsafeBytes { $0.loadUnaligned(as: Float32.self) }
                return Int(f.rounded())
            }
            if v.type == code("fpe2"), v.bytes.count >= 2 { return (Int(v.bytes[0]) << 6) + (Int(v.bytes[1]) >> 2) }
            return nil
        }
    }
}

// MARK: Teclado travado (para limpar)

/// Engole as teclas por 30 s, ou até clicar de novo no widget. O mouse continua
/// funcionando. Pede a permissão de Acessibilidade na primeira vez.
@MainActor
final class DockKeyLock: ObservableObject {
    static let shared = DockKeyLock()
    @Published private(set) var until: Date?
    private var tap: CFMachPort?
    private var source: CFRunLoopSource?
    private var timer: Timer?

    func toggle(seconds: TimeInterval = 30) {
        if until != nil { stop(); return }
        let prompt = [kAXTrustedCheckOptionPrompt.takeUnretainedValue() as String: true] as CFDictionary
        guard AXIsProcessTrustedWithOptions(prompt) else { return }
        let types: [CGEventType] = [.keyDown, .keyUp, .flagsChanged]
        let mask = types.reduce(CGEventMask(0)) { $0 | (1 << CGEventMask($1.rawValue)) }
        guard let tap = CGEvent.tapCreate(tap: .cgSessionEventTap, place: .headInsertEventTap, options: .defaultTap, eventsOfInterest: mask, callback: { _, type, event, _ in
            type == .tapDisabledByTimeout || type == .tapDisabledByUserInput ? Unmanaged.passUnretained(event) : nil
        }, userInfo: nil) else { return }
        let source = CFMachPortCreateRunLoopSource(nil, tap, 0)
        CFRunLoopAddSource(CFRunLoopGetMain(), source, .commonModes)
        CGEvent.tapEnable(tap: tap, enable: true)
        self.tap = tap
        self.source = source
        until = Date().addingTimeInterval(seconds)
        let t = Timer(timeInterval: seconds, repeats: false) { [weak self] _ in MainActor.assumeIsolated { self?.stop() } }
        RunLoop.main.add(t, forMode: .common)
        timer = t
    }

    func stop() {
        timer?.invalidate()
        timer = nil
        if let tap { CGEvent.tapEnable(tap: tap, enable: false) }
        if let source { CFRunLoopRemoveSource(CFRunLoopGetMain(), source, .commonModes) }
        tap = nil
        source = nil
        until = nil
    }
}

// MARK: Os widgets na fileira

extension DockWidgetsRow {
    var timerTile: some View {
        button(timerMenu) {
            WidgetTile(theme: theme, size: size) {
                TimelineView(.periodic(from: .now, by: prefs.timerEnd == nil ? 3600 : 1)) { ctx in
                    if let end = prefs.timerEnd, end > ctx.date {
                        let left = end.timeIntervalSince(ctx.date)
                        DockRing(value: left / Double(max(1, prefs.timerMinutes) * 60), color: .orange, track: track,
                                 label: left >= 60 ? "\(Int((left / 60).rounded(.up)))" : "\(Int(left.rounded(.up)))", caption: left >= 60 ? "MIN" : "SEG")
                    } else {
                        Image(systemName: "stopwatch").font(.system(size: size * 0.42, weight: .medium))
                    }
                }
            }
        }
    }

    func timerMenu() {
        var items: [NSMenuItem] = []
        if let end = prefs.timerEnd, end > Date() {
            items.append(BlockMenuItem(tr("Mais 1 minuto"), symbol: "plus") {
                prefs.timerMinutes += 1
                prefs.timerEnd = end.addingTimeInterval(60)
            })
            items.append(BlockMenuItem(tr("Parar"), symbol: "stop.fill") { prefs.timerEnd = nil })
            items.append(.separator())
        }
        for m in [1, 3, 5, 10, 15, 30] {
            items.append(BlockMenuItem(tr("%@ min", "\(m)"), symbol: "stopwatch") { startTimer(m) })
        }
        items.append(BlockMenuItem(tr("Outro tempo…"), symbol: "keyboard") {
            if let text = promptText(tr("Quantos minutos?"), ""), let m = Int(text), (1...720).contains(m) { startTimer(m) }
        })
        popMenu(items)
    }

    private func startTimer(_ minutes: Int) {
        prefs.timerMinutes = minutes
        prefs.timerEnd = Date().addingTimeInterval(TimeInterval(minutes * 60))
    }

    var countdownTile: some View {
        button(countdownMenu) {
            WidgetTile(theme: theme, size: size) {
                TimelineView(.everyMinute) { ctx in
                    VStack(spacing: 0) {
                        Text(prefs.countdown?.title ?? tr("Contagem"))
                            .font(.system(size: max(7, size * 0.15), weight: .bold))
                            .textCase(.uppercase)
                            .lineLimit(1)
                            .foregroundStyle(theme.accent)
                        if let c = prefs.countdown {
                            let n = dockDaysTo(c.date, from: ctx.date)
                            Text(n == 0 ? tr("hoje") : "\(abs(n))")
                                .font(.system(size: size * (n == 0 ? 0.26 : 0.38), weight: .semibold))
                                .monospacedDigit()
                        } else {
                            Image(systemName: "calendar.badge.clock").font(.system(size: size * 0.34))
                        }
                    }
                    .padding(.horizontal, 3)
                }
            }
        }
    }

    func countdownMenu() {
        var items: [NSMenuItem] = [BlockMenuItem(prefs.countdown == nil ? tr("Escolher a data…") : tr("Trocar…"), symbol: "calendar") { chooseCountdown() }]
        if prefs.countdown != nil { items.append(BlockMenuItem(tr("Apagar"), symbol: "trash") { prefs.countdown = nil }) }
        popMenu(items)
    }

    private func chooseCountdown() {
        guard let title = promptText(tr("Contar os dias para quê?"), prefs.countdown?.title ?? "") else { return }
        let f = DateFormatter()
        f.dateFormat = "dd/MM/yyyy"
        let initial = prefs.countdown.map { f.string(from: $0.date) } ?? ""
        guard let text = promptText(tr("Que dia? (ex.: 25/12/2027)"), initial), let date = f.date(from: text) else { return }
        prefs.countdown = DockCountdown(title: String(title.prefix(40)), date: date)
    }

    var netTile: some View {
        let chart = prefs.style(.rede, vertical: vertical) == "grafico"
        return button({ openSettings("x-apple.systempreferences:com.apple.Network-Settings.extension") }) {
            WidgetTile(theme: theme, size: size, wide: chart) {
                HStack(spacing: size * 0.08) {
                VStack(alignment: .leading, spacing: 2) {
                    HStack(spacing: 2) {
                        Image(systemName: "arrow.down").foregroundStyle(.green)
                        Text(feeds.net.map { dockRate($0.down) } ?? "–")
                    }
                    HStack(spacing: 2) {
                        Image(systemName: "arrow.up").foregroundStyle(.blue)
                        Text(feeds.net.map { dockRate($0.up) } ?? "–")
                    }
                }
                .font(.system(size: max(7, size * 0.17), weight: .semibold))
                .monospacedDigit()
                .lineLimit(1)
                .minimumScaleFactor(0.7)
                if chart { DockNetChart(history: feeds.netHistory).frame(height: size * 0.6) }
                }
                .padding(.horizontal, chart ? size * 0.12 : 0)
            }
        }
    }

    /// O widget Captura: as últimas capturas para arrastar, e o botão de tirar outra.
    func openScreenshot() {
        DockShotsPanel.shared.show()
    }

    func bookmarksMenu() {
        var items: [NSMenuItem] = prefs.bookmarks.map { b in
            BlockMenuItem(b.title, symbol: "globe") { if let u = URL(string: b.url) { NSWorkspace.shared.open(u) } }
        }
        if !items.isEmpty { items.append(.separator()) }
        items.append(BlockMenuItem(tr("Adicionar site…"), symbol: "plus") { addBookmark() })
        if !prefs.bookmarks.isEmpty {
            let remove = NSMenuItem(title: tr("Apagar"), action: nil, keyEquivalent: "")
            let sub = NSMenu()
            for b in prefs.bookmarks { sub.addItem(BlockMenuItem(b.title) { prefs.bookmarks.removeAll { $0.id == b.id } }) }
            remove.submenu = sub
            items.append(remove)
        }
        popMenu(items)
    }

    private func addBookmark() {
        guard var text = promptText(tr("Endereço do site (ex.: github.com)"), "") else { return }
        if !text.lowercased().hasPrefix("http://"), !text.lowercased().hasPrefix("https://") { text = "https://" + text }
        guard let url = URL(string: text), let host = url.host, ["http", "https"].contains(url.scheme?.lowercased() ?? "") else {
            store.say(tr("Esse endereço não parece um site."))
            return
        }
        let name = promptText(tr("Nome (opcional)"), host.replacingOccurrences(of: "www.", with: "")) ?? host
        prefs.bookmarks = Array((prefs.bookmarks + [DockBookmark(title: String(name.prefix(40)), url: String(text.prefix(500)))]).prefix(24))
    }

    var collectionTile: some View {
        let apps = prefs.collection.prefix(4)
        return button(collectionMenu) {
            WidgetTile(theme: theme, size: size) {
                if apps.isEmpty {
                    Image(systemName: "square.grid.2x2").font(.system(size: size * 0.4, weight: .medium))
                } else {
                    LazyVGrid(columns: [GridItem(.flexible(), spacing: 2), GridItem(.flexible(), spacing: 2)], spacing: 2) {
                        ForEach(Array(apps), id: \.self) { path in
                            Image(nsImage: NSWorkspace.shared.icon(forFile: path)).resizable().frame(width: size * 0.32, height: size * 0.32)
                        }
                    }
                    .padding(size * 0.12)
                }
            }
        }
    }

    func collectionMenu() {
        var items: [NSMenuItem] = prefs.collection.map { path in
            let icon = NSWorkspace.shared.icon(forFile: path)
            icon.size = NSSize(width: 18, height: 18)
            let name = FileManager.default.displayName(atPath: path).replacingOccurrences(of: ".app", with: "")
            return BlockMenuItem(name, image: icon) {
                NSWorkspace.shared.openApplication(at: URL(fileURLWithPath: path), configuration: NSWorkspace.OpenConfiguration())
            }
        }
        if !items.isEmpty { items.append(.separator()) }
        items.append(BlockMenuItem(tr("Escolher apps…"), symbol: "plus") { chooseCollection() })
        if !prefs.collection.isEmpty { items.append(BlockMenuItem(tr("Esvaziar a coleção"), symbol: "trash") { prefs.collection = [] }) }
        popMenu(items)
    }

    private func chooseCollection() {
        NSApp.activate(ignoringOtherApps: true)
        let panel = NSOpenPanel()
        panel.title = tr("Apps da coleção")
        panel.allowsMultipleSelection = true
        panel.canChooseDirectories = false
        panel.allowedContentTypes = [.application]
        panel.directoryURL = URL(fileURLWithPath: "/Applications")
        guard panel.runModal() == .OK else { return }
        let paths = panel.urls.map(\.path)
        prefs.collection = Array((prefs.collection + paths.filter { !prefs.collection.contains($0) }).prefix(12))
    }

    /// Solte arquivos aqui para mandar por AirDrop; o clique abre a janela do AirDrop.
    var airdropTile: some View {
        symbolTile("dot.radiowaves.left.and.right", color: Color(red: 0.2, green: 0.55, blue: 1)) {
            NSWorkspace.shared.open(URL(fileURLWithPath: "/System/Library/CoreServices/Finder.app/Contents/Applications/AirDrop.app"))
        }
        .onDrop(of: [.fileURL], isTargeted: nil) { providers in
            loadURLs(providers) { urls in NSSharingService(named: .sendViaAirDrop)?.perform(withItems: urls) }
            return true
        }
    }

    /// Prateleira: solte arquivos para guardar à mão; arraste o ícone para levar o mais novo.
    var shelfTile: some View {
        let first = prefs.shelf.last.map { URL(fileURLWithPath: $0) }
        return symbolTile("tray.full", badge: prefs.shelf.count) { shelfMenu() }
            .onDrop(of: [.fileURL], isTargeted: nil) { providers in
                loadURLs(providers) { urls in
                    let paths = urls.map(\.path).filter { !prefs.shelf.contains($0) }
                    prefs.shelf = Array((prefs.shelf + paths).suffix(30))
                }
                return true
            }
            .onDrag { first.flatMap { NSItemProvider(contentsOf: $0) } ?? NSItemProvider() }
    }

    func shelfMenu() {
        var items: [NSMenuItem] = prefs.shelf.reversed().map { path in
            let icon = NSWorkspace.shared.icon(forFile: path)
            icon.size = NSSize(width: 18, height: 18)
            return BlockMenuItem((path as NSString).lastPathComponent, image: icon) { NSWorkspace.shared.open(URL(fileURLWithPath: path)) }
        }
        if items.isEmpty { items.append(BlockMenuItem(tr("Solte arquivos aqui para guardar"), enabled: false) {}) }
        if !prefs.shelf.isEmpty {
            items.append(.separator())
            items.append(BlockMenuItem(tr("Mostrar no Finder"), symbol: "folder") { NSWorkspace.shared.activateFileViewerSelecting(prefs.shelf.map { URL(fileURLWithPath: $0) }) })
            items.append(BlockMenuItem(tr("Esvaziar a prateleira"), symbol: "trash") { prefs.shelf = [] })
        }
        popMenu(items)
    }

    private func loadURLs(_ providers: [NSItemProvider], _ done: @escaping @MainActor ([URL]) -> Void) {
        let group = DispatchGroup()
        let box = URLBox()
        for p in providers {
            group.enter()
            _ = p.loadObject(ofClass: URL.self) { url, _ in
                if let url, url.isFileURL { box.add(url) }
                group.leave()
            }
        }
        group.notify(queue: .main) { MainActor.assumeIsolated { done(box.urls) } }
    }

    var keyLockTile: some View {
        KeyLockTile(theme: theme, size: size, track: track, lock: DockKeyLock.shared)
    }

    var fansTile: some View {
        let f = feeds.fans ?? []
        return button({ open(app: "com.apple.ActivityMonitor") }) {
            WidgetTile(theme: theme, size: size) {
                VStack(spacing: 0) {
                    Image(systemName: "fan").font(.system(size: size * (f.isEmpty ? 0.42 : 0.3), weight: .medium))
                    if let rpm = f.max() { Text("\(rpm)").font(.system(size: max(7, size * 0.17), weight: .semibold)).monospacedDigit() }
                }
            }
        }
    }

    func moreHelp(_ w: DockWidget) -> String {
        switch w {
        case .temporizador:
            guard let end = prefs.timerEnd, end > Date() else { return tr("Temporizador: clique para escolher o tempo") }
            return tr("Temporizador: faltam %@ min", "\(Int((end.timeIntervalSinceNow / 60).rounded(.up)))")
        case .contagem:
            guard let c = prefs.countdown else { return tr("Contagem regressiva: clique para escolher a data") }
            let n = dockDaysTo(c.date)
            return n > 0 ? tr("Faltam %@ dias para ", "\(n)") + c.title : n == 0 ? c.title + " " + tr("é hoje!") : c.title + " · " + tr("já passou")
        case .rede:
            guard let n = feeds.net else { return tr("Rede: medindo…") }
            return tr("Rede: baixando %@/s", dockRate(n.down)) + " · " + tr("enviando %@/s", dockRate(n.up))
        case .captura: return tr("Captura de tela: tela, janela ou área")
        case .favoritos: return prefs.bookmarks.isEmpty ? tr("Favoritos: guarde seus sites") : tr("Favoritos: %@ sites", "\(prefs.bookmarks.count)")
        case .colecao: return prefs.collection.isEmpty ? tr("Coleção de apps: junte vários apps num lugar só") : tr("Coleção: %@ apps", "\(prefs.collection.count)")
        case .airdrop: return tr("AirDrop: solte arquivos aqui para mandar")
        case .prateleira: return prefs.shelf.isEmpty ? tr("Prateleira: solte arquivos aqui para guardar") : tr("Prateleira: %@ arquivos", "\(prefs.shelf.count)")
        case .teclado: return tr("Travar o teclado por 30 s para limpar (o mouse continua)")
        case .ventoinhas:
            guard let f = feeds.fans, !f.isEmpty else { return tr("Ventoinhas: este Mac não tem, ou não deixou ler") }
            return tr("Ventoinhas: %@ rpm", f.map(String.init).joined(separator: " · "))
        default: return w.title
        }
    }
}

/// Junta as URLs que chegam de várias threads ao soltar arquivos.
private final class URLBox: @unchecked Sendable {
    private let lock = NSLock()
    private var list: [URL] = []
    var urls: [URL] { lock.lock(); defer { lock.unlock() }; return list }
    func add(_ u: URL) { lock.lock(); list.append(u); lock.unlock() }
}

private struct KeyLockTile: View {
    let theme: DockTheme
    let size: CGFloat
    let track: Color
    @ObservedObject var lock: DockKeyLock

    var body: some View {
        Button { lock.toggle() } label: {
            WidgetTile(theme: theme, size: size) {
                TimelineView(.periodic(from: .now, by: lock.until == nil ? 3600 : 1)) { ctx in
                    if let until = lock.until, until > ctx.date {
                        DockRing(value: until.timeIntervalSince(ctx.date) / 30, color: .red, track: track, label: "\(Int(until.timeIntervalSince(ctx.date).rounded(.up)))", caption: "🔒")
                    } else {
                        Image(systemName: "keyboard").font(.system(size: size * 0.42, weight: .medium))
                    }
                }
            }
        }
        .buttonStyle(.plain)
    }
}
