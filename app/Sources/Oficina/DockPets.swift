import SwiftUI

// MARK: Mascote da Dock

/// Uma forma do desenho: c (círculo cx cy r), e (elipse cx cy rx ry), r (retângulo
/// x y w h raio) ou p (polígono x y ...). Cor: b corpo, d escuro, l claro, k preto,
/// w branco ou #rrggbb. Marca: 1 e 2 são as pernas que se alternam, eye os olhos.
struct PetShape {
    let kind: String
    let v: [CGFloat]
    let fill: String
    let tag: String

    init(_ kind: String, _ v: [CGFloat], _ fill: String, _ tag: String) {
        self.kind = kind
        self.v = v
        self.fill = fill
        self.tag = tag
    }

    var bounds: CGRect {
        switch kind {
        case "c": return CGRect(x: v[0] - v[2], y: v[1] - v[2], width: v[2] * 2, height: v[2] * 2)
        case "e": return CGRect(x: v[0] - v[2], y: v[1] - v[3], width: v[2] * 2, height: v[3] * 2)
        case "r": return CGRect(x: v[0], y: v[1], width: v[2], height: v[3])
        default:
            let xs = stride(from: 0, to: v.count, by: 2).map { v[$0] }, ys = stride(from: 1, to: v.count, by: 2).map { v[$0] }
            let x0 = xs.min() ?? 0, y0 = ys.min() ?? 0
            return CGRect(x: x0, y: y0, width: (xs.max() ?? 0) - x0, height: (ys.max() ?? 0) - y0)
        }
    }

    var path: Path {
        switch kind {
        case "c", "e": return Path(ellipseIn: bounds)
        case "r": return Path(roundedRect: bounds, cornerRadius: min(v[4], v[2] / 2, v[3] / 2))
        default:
            var p = Path()
            p.move(to: CGPoint(x: v[0], y: v[1]))
            for i in stride(from: 2, to: v.count - 1, by: 2) { p.addLine(to: CGPoint(x: v[i], y: v[i + 1])) }
            p.closeSubpath()
            return p
        }
    }
}

func petColor(_ s: String, coat: [String]) -> Color {
    let hex: String
    switch s {
    case "b": hex = coat[0]
    case "d": hex = coat[1]
    case "l": hex = coat[2]
    case "k": hex = "#1c1c1e"
    case "w": hex = "#ffffff"
    default: hex = s
    }
    let n = UInt32(hex.dropFirst(), radix: 16) ?? 0
    return Color(red: Double(n >> 16 & 255) / 255, green: Double(n >> 8 & 255) / 255, blue: Double(n & 255) / 255)
}

/// Por onde o bicho anda e o que está fazendo. Muda a cada medida do processador
/// (5 s); entre uma e outra, o deslocamento é uma animação só, sem relógio próprio.
@MainActor final class DockPetModel: ObservableObject {
    enum Mode { case dorme, senta, anda, corre, come }
    static let shared = DockPetModel()
    @Published private(set) var x: CGFloat = -1
    @Published private(set) var dir: CGFloat = 1
    @Published private(set) var mode: Mode = .senta
    @Published private(set) var food: CGFloat?
    @Published private(set) var love = false
    @Published private(set) var hop = false
    /// O que ele está dizendo agora (o dragão, em vez de falar, solta fogo).
    @Published private(set) var saying: String?
    /// À toa: boceja, estica, lambe ou kata (quem tem espada), uns 2 s de cada vez.
    @Published private(set) var idle: String?
    /// Quanto o bicho sobe para ficar na beirada da tela enquanto a Dock está escondida.
    @Published private(set) var lift: CGFloat = 0
    private(set) var idleStart = Date()
    private var nextIdle = Date().addingTimeInterval(8)
    private var nextSay = Date()
    private var eatUntil = Date.distantPast
    private var last: (load: Double, width: CGFloat, pet: CGFloat, near: Bool) = (0, 300, 42, false)
    static let says = ["gato": "miau", "cachorro": "au au!", "raposa": "yip!", "dino": "RAWR!", "passarinho": "piu piu", "pinguim": "quá!",
                       "fantasma": "buu!", "noel": "Ho ho ho!", "cavaleiro": "Avante!", "robo": "bip bop", "dragao": "",
                       "guerreiro": "Hyah!", "guerreira": "Hyah!"]
    static let idles = ["guerreiro": ["kata", "kata", "estica"], "guerreira": ["kata", "kata", "estica"], "cavaleiro": ["boceja", "estica"],
                        "robo": ["boceja", "estica"], "noel": ["boceja", "estica"], "fantasma": ["boceja", "estica"]]

    var moving: Bool { mode == .anda || mode == .corre || mode == .come }

    func update(load: Double, width: CGFloat, pet: CGFloat, near: Bool, kind: String, reduce: Bool) {
        last = (load, width, pet, near)
        let full = max(0, width - pet - 12)
        // Num cantinho: passeia só perto de onde mora (72% da barra).
        let home = full * 0.72
        let lo = near ? max(0, home - 70) : 0, maxX = near ? min(full, home + 70) : full
        if x < 0 || x > full + 12 { x = home.rounded() }
        var m: Mode = load < 8 ? .dorme : load < 25 ? .senta : load < 60 ? .anda : .corre
        if Date() < eatUntil { m = .come } else if food != nil { m = .corre }
        if reduce && m != .dorme { m = .senta }
        if m != mode { mode = m }
        if !reduce, [.senta, .anda, .corre].contains(m), Date() > nextSay, Double.random(in: 0..<1) < 0.15 {
            nextSay = Date().addingTimeInterval(12)
            saying = Self.says[kind] ?? ""
            Task { @MainActor in
                try? await Task.sleep(nanoseconds: 2_200_000_000)
                self.saying = nil
            }
        }
        if !reduce, m == .senta, idle == nil, saying == nil, Date() > nextIdle, Double.random(in: 0..<1) < 0.25 {
            nextIdle = Date().addingTimeInterval(25)
            idleStart = Date()
            idle = (Self.idles[kind] ?? ["boceja", "estica", "lambe"]).randomElement()
            Task { @MainActor in
                try? await Task.sleep(nanoseconds: 2_000_000_000)
                self.idle = nil
            }
        }
        if food != nil, !reduce { goToFood(maxX: maxX, pet: pet); return }
        guard m == .anda || m == .corre else {
            if m == .senta && Double.random(in: 0..<1) < 0.12 { dir = -dir }
            return
        }
        let step: CGFloat = (m == .corre ? 44 : 16) * 5
        if Double.random(in: 0..<1) < 0.25 || x + dir * step < lo || x + dir * step > maxX { dir = -dir }
        let nx = min(max(x + dir * step, lo), maxX)
        withAnimation(.linear(duration: 5)) { x = nx }
    }

    /// Comida num canto da barra: o bicho corre até lá e come uns segundos.
    func feed() {
        let w = last.width
        food = x + last.pet / 2 < w / 2 ? w * CGFloat.random(in: 0.62...0.87) : w * CGFloat.random(in: 0.12...0.37)
        UserDefaults.standard.set(Date(), forKey: "dockPetFed")
        update(load: last.load, width: last.width, pet: last.pet, near: last.near, kind: "", reduce: DockPower.calm)
    }

    private func goToFood(maxX: CGFloat, pet: CGFloat) {
        guard let f = food else { return }
        let side: CGFloat = f > x + pet / 2 ? 1 : -1
        let goal = min(max(side > 0 ? f - pet * 0.86 : f - pet * 0.14, 0), maxX + 12)
        dir = goal >= x ? 1 : -1
        mode = .corre
        let time = max(0.3, Double(abs(goal - x) / 60))
        withAnimation(.linear(duration: time)) { x = goal }
        Task { @MainActor in
            try? await Task.sleep(nanoseconds: UInt64(time * 1_000_000_000))
            guard self.food == f else { return }
            self.food = nil
            self.dir = side
            self.eatUntil = Date().addingTimeInterval(6)
            self.mode = .come
            try? await Task.sleep(nanoseconds: 6_000_000_000)
            if self.mode == .come { self.mode = .senta }
        }
    }

    /// A Dock escondeu (ou voltou): sobe junto, na mesma curva, o tanto que ela desceu.
    func dock(lift new: CGFloat, duration: Double, showing: Bool) {
        guard new != lift else { return }
        let curve: Animation = showing ? .timingCurve(0.16, 0.9, 0.3, 1, duration: duration) : .timingCurve(0.5, 0, 0.8, 0.4, duration: duration)
        if duration > 0 { withAnimation(curve) { lift = new } } else { lift = new }
    }

    /// Um carinho: pulinho e coração.
    func pet() {
        withAnimation(.easeOut(duration: 0.18)) { hop = true; love = true }
        Task { @MainActor in
            try? await Task.sleep(nanoseconds: 200_000_000)
            withAnimation(.easeIn(duration: 0.22)) { self.hop = false }
            try? await Task.sleep(nanoseconds: 2_800_000_000)
            self.love = false
        }
    }
}

/// O bicho em cima da barra, com a tigela quando tem comida.
struct DockPetView: View {
    let species: (id: String, name: String, coats: [[String]], shapes: [PetShape])
    let coat: Int
    let size: Double
    let memory: Bool
    let near: Bool
    let reading: Bool
    @ObservedObject var feeds: DockFeeds
    @ObservedObject var model = DockPetModel.shared
    let hide: () -> Void
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @ObservedObject private var power = DockPower.shared
    /// "Reduzir movimento" ou a economia de bateria.
    private var reduce: Bool { reduceMotion || power.saving }

    private var petWidth: CGFloat { CGFloat(42 * size) }
    private var load: Double { (memory ? feeds.memory : feeds.cpu) ?? 0 }

    var body: some View {
        GeometryReader { g in
            let pw = petWidth, ph = pw * 25 / 34
            ZStack(alignment: .topLeading) {
                if let f = model.food {
                    DockPetBowl().frame(width: 16, height: 9).offset(x: f - 8, y: -9 + 3)
                }
                TimelineView(.animation(minimumInterval: model.mode == .corre ? 0.13 : 0.25, paused: !(model.moving || model.idle != nil) || reduce)) { tl in
                    let phase = Int(tl.date.timeIntervalSinceReferenceDate / (model.mode == .corre ? 0.13 : 0.25)) % 2
                    let t = model.idle == nil ? 0 : min(1, max(0, tl.date.timeIntervalSince(model.idleStart) / 1.8))
                    Canvas { c, size in draw(c, size: size, phase: phase, idle: t) }
                }
                .frame(width: pw, height: ph)
                .overlay(alignment: .topTrailing) {
                    if model.mode == .dorme {
                        Text("zZ").font(.system(size: 10, weight: .heavy)).foregroundStyle(Color(red: 0.81, green: 0.89, blue: 1)).offset(x: 6, y: -10)
                    }
                }
                .overlay(alignment: .top) {
                    if let say = model.saying, !say.isEmpty {
                        Text(say).font(.system(size: 10, weight: .bold)).foregroundStyle(Color(red: 0.11, green: 0.11, blue: 0.12))
                            .fixedSize().padding(.horizontal, 6).padding(.vertical, 1)
                            .background(.white, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                            .shadow(color: .black.opacity(0.25), radius: 1.5, y: 1)
                            .offset(x: model.dir * pw * 0.2, y: -20)
                    } else if reading && model.mode != .dorme {
                        Text("\(Int(load.rounded()))%").font(.system(size: 9, weight: .bold)).foregroundStyle(.white)
                            .shadow(color: .black.opacity(0.5), radius: 1.5, y: 1).fixedSize().offset(y: -13)
                    }
                }
                .overlay(alignment: .top) {
                    if model.love || model.mode == .come {
                        Text("♥").font(.system(size: 12, weight: .heavy)).foregroundStyle(Color(red: 1, green: 0.22, blue: 0.37)).offset(y: -14)
                    }
                }
                .help(tip)
                .contentShape(Rectangle())
                .onTapGesture { model.pet() }
                .contextMenu {
                    Button(tr("Colocar comida")) { model.feed() }
                    Button(tr("Guardar o mascote")) { hide() }
                }
                .offset(x: model.x + 6, y: -ph + 3 - model.lift + (model.hop ? -10 : 0) + (species.id == "fantasma" && model.mode != .dorme ? -ph * 0.14 : 0))
            }
            .onAppear { model.update(load: load, width: g.size.width, pet: pw, near: near, kind: species.id, reduce: reduce) }
            .onChange(of: load) { model.update(load: load, width: g.size.width, pet: pw, near: near, kind: species.id, reduce: reduce) }
            .onChange(of: g.size.width) { model.update(load: load, width: g.size.width, pet: pw, near: near, kind: species.id, reduce: reduce) }
            .onChange(of: power.saving) { model.update(load: load, width: g.size.width, pet: pw, near: near, kind: species.id, reduce: reduce) }
        }
    }

    private var tip: String {
        let state: String
        switch model.mode {
        case .dorme: state = tr("dormindo")
        case .senta: state = tr("de boa")
        case .anda: state = tr("passeando")
        case .corre: state = tr("correndo")
        case .come: state = tr("comendo")
        }
        let fed = UserDefaults.standard.object(forKey: "dockPetFed") as? Date ?? .distantPast
        let hungry = Date().timeIntervalSince(fed) > 12 * 3600 ? " · " + tr("com fome") : ""
        return "\(species.name) · \(memory ? tr("Memória") : tr("Processador")) \(Int(load.rounded()))% · \(state)\(hungry)"
    }

    /// Ângulo da espada no kata, de 0 a 1: para trás, golpe, volta.
    private func kata(_ t: Double) -> Double {
        let keys: [(Double, Double)] = [(0, 0), (0.2, -70), (0.45, 100), (0.7, -40), (0.85, 15), (1, 0)]
        for i in 1..<keys.count where t <= keys[i].0 {
            let (t0, a0) = keys[i - 1], (t1, a1) = keys[i], k = (t - t0) / (t1 - t0)
            return a0 + (a1 - a0) * (0.5 - cos(k * .pi) / 2)
        }
        return 0
    }

    private func draw(_ g: GraphicsContext, size: CGSize, phase: Int, idle t: Double) {
        let coats = species.coats[min(max(coat, 0), species.coats.count - 1)]
        let s = size.width / 34
        var c = g
        let sleeping = model.mode == .dorme
        // O desenho olha para a direita; virado, espelha. Dormindo, deita.
        c.translateBy(x: model.dir > 0 ? 0 : size.width, y: sleeping ? size.height * (species.id == "fantasma" ? 0.02 : 0.16) : 0)
        c.scaleBy(x: model.dir * s, y: s)
        c.translateBy(x: 2, y: 0)
        if model.mode == .come {
            c.translateBy(x: 16, y: 13)
            c.rotate(by: .degrees(phase == 0 ? 7 : 0))
            c.translateBy(x: -16, y: -13)
        }
        let idle = model.mode == .senta ? model.idle : nil, bump = sin(t * .pi)
        switch idle ?? "" {
        case "boceja":
            c.translateBy(x: 0, y: 25)
            c.scaleBy(x: 1, y: 1 + 0.09 * bump)
            c.translateBy(x: 0, y: -25)
        case "estica":
            c.translateBy(x: 15, y: 25)
            c.rotate(by: .degrees(4 * bump))
            c.scaleBy(x: 1 + 0.14 * bump, y: 1 - 0.14 * bump)
            c.translateBy(x: -15, y: -25)
        case "lambe":
            c.translateBy(x: 22, y: 20)
            c.rotate(by: .degrees(t >= 1 ? 0 : 6.5 + 2.5 * sin(t * .pi * 8)))
            c.translateBy(x: -22, y: -20)
        default: break
        }
        let eyesShut = sleeping || ((idle == "boceja" || idle == "lambe") && t > 0.1 && t < 0.9)
        let swing = idle == "kata" ? kata(t) : 0
        for shape in species.shapes {
            var path = shape.path
            let b = shape.bounds
            if shape.tag == "saber" {
                // A espada de luz se apaga quando ele dorme.
                if sleeping { continue }
                if swing != 0 {
                    path = path.applying(CGAffineTransform(translationX: 21, y: 13).rotated(by: swing * .pi / 180).translatedBy(x: -21, y: -13))
                }
            } else if shape.tag == "eye" && eyesShut {
                path = path.applying(CGAffineTransform(translationX: 0, y: b.midY).scaledBy(x: 1, y: 0.15).translatedBy(x: 0, y: -b.midY))
            } else if shape.tag == "1" || shape.tag == "2" {
                if sleeping {
                    path = path.applying(CGAffineTransform(translationX: 0, y: b.minY).scaledBy(x: 1, y: 0.3).translatedBy(x: 0, y: -b.minY))
                } else if (model.mode == .anda || model.mode == .corre) && (shape.tag == "1") == (phase == 0) {
                    path = path.applying(CGAffineTransform(translationX: 0, y: -1.8))
                }
            }
            c.fill(path, with: .color(petColor(shape.fill, coat: coats)))
        }
        // O dragão, quando "fala", solta fogo pela boca.
        if species.id == "dragao", model.saying != nil {
            let flames: [([CGFloat], Color)] = [([28.5, 10, 36, 7.6, 34, 10.4, 37.5, 11.6, 33.6, 12.6, 28.5, 12.2], Color(red: 1, green: 0.62, blue: 0.04)),
                                                ([28.5, 10.6, 33.4, 9.6, 32.4, 11.2, 28.5, 11.7], Color(red: 1, green: 0.84, blue: 0.04))]
            for (pts, color) in flames { c.fill(PetShape("p", pts, "", "").path, with: .color(color)) }
        }
        // O fantasma dorme dentro de um caldeirão.
        if species.id == "fantasma", sleeping {
            let pot = Color(red: 0.165, green: 0.165, blue: 0.196), rim = Color(red: 0.29, green: 0.29, blue: 0.34)
            c.fill(PetShape("e", [16, 20.6, 8.6, 4], "", "").path, with: .color(pot))
            c.fill(PetShape("r", [6.6, 15.4, 18.8, 2.4, 1.2], "", "").path, with: .color(rim))
            c.fill(PetShape("e", [16, 15.6, 8, 0.9], "", "").path, with: .color(Color(red: 0.49, green: 0.95, blue: 0.6)))
            c.fill(PetShape("r", [9, 23.6, 2, 1.4, 0.5], "", "").path, with: .color(pot))
            c.fill(PetShape("r", [21, 23.6, 2, 1.4, 0.5], "", "").path, with: .color(pot))
        }
    }
}

struct DockPetBowl: View {
    var body: some View {
        Canvas { c, size in
            let s = size.width / 16
            c.scaleBy(x: s, y: s)
            for (x, y, col) in [(5.0, 3.0, Color(red: 0.63, green: 0.32, blue: 0.18)), (8.0, 2.4, Color(red: 0.55, green: 0.27, blue: 0.07)), (11.0, 3.0, Color(red: 0.63, green: 0.32, blue: 0.18))] {
                c.fill(Path(ellipseIn: CGRect(x: x - 1.6, y: y - 1.6, width: 3.2, height: 3.2)), with: .color(col))
            }
            var bowl = Path()
            bowl.move(to: CGPoint(x: 1, y: 3.5))
            bowl.addLine(to: CGPoint(x: 15, y: 3.5))
            bowl.addLine(to: CGPoint(x: 13.4, y: 8.5))
            bowl.addLine(to: CGPoint(x: 2.6, y: 8.5))
            bowl.closeSubpath()
            c.fill(bowl, with: .color(Color(red: 1, green: 0.22, blue: 0.37)))
            c.fill(Path(roundedRect: CGRect(x: 1, y: 3.5, width: 14, height: 1.3), cornerRadius: 0.6), with: .color(Color(red: 1, green: 0.56, blue: 0.64)))
        }
        .allowsHitTesting(false)
    }
}

// Gerado de uma tabela só, a mesma da Dock do Windows e do Linux (core/ui/dock.html).
let dockPetTable: [(id: String, name: String, coats: [[String]], shapes: [PetShape])] = [
    ("gato", "Gato", [["#f0a04b", "#c26d1f", "#ffe2bf"], ["#5b5b66", "#33333a", "#a6a6b3"], ["#f4efe6", "#c9bfae", "#ffffff"], ["#2b2b30", "#121214", "#f2f2f7"]], [PetShape("p", [6, 15, 2, 7, 4, 6, 8, 13], "b", ""), PetShape("r", [8, 18, 2.6, 6, 1.2], "d", "1"), PetShape("r", [16, 18, 2.6, 6, 1.2], "d", "1"), PetShape("e", [14, 16, 9, 5], "b", ""), PetShape("r", [11, 18, 2.6, 6, 1.2], "b", "2"), PetShape("r", [19, 18, 2.6, 6, 1.2], "b", "2"), PetShape("p", [20, 8, 21, 2.5, 24, 6.5], "b", ""), PetShape("p", [25, 6.5, 28, 2.5, 28.5, 8], "b", ""), PetShape("c", [24.5, 11, 5], "b", ""), PetShape("e", [25, 13.2, 2.6, 1.6], "l", ""), PetShape("c", [22.8, 10.3, 0.9], "k", "eye"), PetShape("c", [26.2, 10.3, 0.9], "k", "eye"), PetShape("c", [27.5, 12.4, 0.6], "#ff8fa3", "")]),
    ("cachorro", "Cachorro", [["#c98b52", "#8a5a2b", "#f3dcc0"], ["#2f2f35", "#17171a", "#d9d9df"], ["#f7f1e3", "#d8b98c", "#ffffff"], ["#e0b04b", "#a87918", "#fff1cf"]], [PetShape("p", [6, 14, 3, 7, 5, 6.5, 8, 12], "b", ""), PetShape("r", [8, 18, 2.8, 6, 1.2], "d", "1"), PetShape("r", [16, 18, 2.8, 6, 1.2], "d", "1"), PetShape("e", [14, 16, 9, 5.2], "b", ""), PetShape("e", [15, 17.5, 5, 2.5], "l", ""), PetShape("r", [11, 18, 2.8, 6, 1.2], "b", "2"), PetShape("r", [19, 18, 2.8, 6, 1.2], "b", "2"), PetShape("c", [23.5, 10.5, 5.2], "b", ""), PetShape("e", [27.8, 12.6, 3.2, 2.3], "l", ""), PetShape("e", [20.6, 10.5, 1.8, 3.6], "d", ""), PetShape("c", [30.6, 11.9, 1], "k", ""), PetShape("c", [23.8, 9.4, 0.9], "k", "eye"), PetShape("c", [26.6, 9.6, 0.9], "k", "eye")]),
    ("raposa", "Raposa", [["#f2762e", "#b44d14", "#fff3e6"], ["#d8d4cf", "#9c958d", "#ffffff"], ["#6b4a3a", "#3d2a20", "#e9d5c4"], ["#ece8f5", "#b7b0c8", "#ffffff"]], [PetShape("e", [5, 13, 4.6, 2.8], "b", ""), PetShape("c", [1.6, 12.2, 1.6], "l", ""), PetShape("r", [9, 18, 2.4, 6, 1.1], "k", "1"), PetShape("r", [17, 18, 2.4, 6, 1.1], "k", "1"), PetShape("e", [14, 16, 8.5, 4.8], "b", ""), PetShape("e", [16, 18, 4.5, 2.2], "l", ""), PetShape("r", [12, 18, 2.4, 6, 1.1], "d", "2"), PetShape("r", [20, 18, 2.4, 6, 1.1], "d", "2"), PetShape("p", [20.5, 8.5, 21, 2, 24.5, 7], "b", ""), PetShape("p", [25, 7, 28.5, 2, 28.5, 9], "b", ""), PetShape("p", [20, 10, 30.5, 12.5, 24, 15.5], "l", ""), PetShape("c", [24.5, 10.5, 4.6], "b", ""), PetShape("p", [24, 12, 31, 12.8, 25.5, 15.2], "l", ""), PetShape("c", [31, 12.6, 0.8], "k", ""), PetShape("c", [23.2, 9.8, 0.85], "k", "eye"), PetShape("c", [26.4, 9.8, 0.85], "k", "eye")]),
    ("dino", "Dino", [["#5cc96b", "#2e8a3b", "#c9f2c9"], ["#8f7cf0", "#5340b8", "#ddd6ff"], ["#f2b84b", "#b67c12", "#ffeac0"], ["#ff7aa8", "#c23f6d", "#ffe0ec"]], [PetShape("p", [7, 13, 0, 19, 7, 18.5], "b", ""), PetShape("r", [9, 18, 3.2, 6, 1.4], "d", "1"), PetShape("p", [8, 11, 9.5, 8, 11, 11, 12.5, 8, 14, 11, 15.5, 8, 17, 11], "d", ""), PetShape("e", [13, 15.5, 8, 5.5], "b", ""), PetShape("e", [14, 17.5, 5, 3], "l", ""), PetShape("r", [14.5, 18, 3.2, 6, 1.4], "b", "2"), PetShape("r", [18, 4.5, 10, 8, 3.4], "b", ""), PetShape("r", [18.5, 10.5, 7, 6, 2.5], "b", ""), PetShape("r", [21, 14, 3, 1.4, 0.7], "d", ""), PetShape("c", [24.5, 7.6, 1], "k", "eye"), PetShape("r", [25, 10.4, 2.6, 0.8, 0.4], "d", "")]),
    ("dragao", "Dragão", [["#e5484d", "#a3242a", "#ffd4a8"], ["#3aa5ff", "#1d63b8", "#d4ecff"], ["#a05cf0", "#6930b8", "#f1d9ff"], ["#30d158", "#1b8a39", "#e1ffd9"]], [PetShape("p", [7, 13, 0, 17, 3, 18.5, 7, 17], "b", ""), PetShape("p", [0, 17, -1, 14.5, 2, 15.5], "d", ""), PetShape("p", [10, 11, 13, 2.5, 15.5, 7, 19, 4, 17, 12], "d", ""), PetShape("r", [9, 18, 3, 6, 1.4], "d", "1"), PetShape("e", [13.5, 15.5, 7.5, 5.2], "b", ""), PetShape("e", [14, 17.6, 4.6, 2.6], "l", ""), PetShape("r", [15, 18, 3, 6, 1.4], "b", "2"), PetShape("r", [19, 6, 9.5, 7.5, 3.2], "b", ""), PetShape("r", [18.5, 11, 6, 5.5, 2.4], "b", ""), PetShape("p", [20, 6.5, 19.5, 2.5, 22.5, 6], "l", ""), PetShape("p", [24, 6, 25, 2.2, 26.5, 6.2], "l", ""), PetShape("c", [24.6, 8.8, 1], "k", "eye"), PetShape("c", [28, 10.6, 0.5], "d", "")]),
    ("passarinho", "Passarinho", [["#3aa5ff", "#1d63b8", "#fff1c9"], ["#ffcc00", "#c79400", "#fff8d9"], ["#e5484d", "#a3242a", "#ffe0d6"], ["#4cd5b8", "#1f927a", "#e3fff8"]], [PetShape("p", [9, 15, 3, 13, 4, 17], "d", ""), PetShape("r", [14, 19.5, 1.1, 4.5, 0.5], "#ff9f0a", "1"), PetShape("r", [17.5, 19.5, 1.1, 4.5, 0.5], "#ff9f0a", "2"), PetShape("c", [16, 15, 6.2], "b", ""), PetShape("e", [17, 17, 4, 3.2], "l", ""), PetShape("e", [13.5, 15, 3.6, 2.4], "d", ""), PetShape("c", [20.5, 10, 4.2], "b", ""), PetShape("p", [24, 9, 28, 10.4, 24, 11.8], "#ff9f0a", ""), PetShape("c", [21.6, 9.2, 0.95], "k", "eye")]),
    ("pinguim", "Pinguim", [["#2b2f3a", "#151820", "#ffffff"], ["#3d5a80", "#22344d", "#f4f7fb"], ["#6b6f7a", "#41444c", "#ffffff"], ["#5e4b3a", "#36291f", "#fff6e9"]], [PetShape("e", [13.5, 22.6, 2.6, 1.2], "#ff9f0a", "1"), PetShape("e", [19, 22.6, 2.6, 1.2], "#ff9f0a", "2"), PetShape("e", [16, 14.5, 6.6, 8.4], "b", ""), PetShape("e", [17, 15.6, 4.4, 6.6], "l", ""), PetShape("e", [9.8, 15, 1.6, 4.6], "d", ""), PetShape("c", [18.2, 8.6, 1], "k", "eye"), PetShape("p", [20.5, 9.6, 24.5, 10.5, 20.5, 11.6], "#ff9f0a", ""), PetShape("c", [15.2, 8.6, 1], "k", "eye")]),
    ("fantasma", "Fantasma", [["#f4f6ff", "#c9cfe8", "#ffffff"], ["#d8f7e4", "#9fd9b6", "#ffffff"], ["#ffe1f0", "#f2a9cc", "#ffffff"], ["#e1e7ff", "#9aa6e8", "#ffffff"]], [PetShape("r", [8, 3, 16, 17, 8], "b", ""), PetShape("c", [10, 20, 2.2], "b", "1"), PetShape("c", [14.4, 20.6, 2.2], "b", "2"), PetShape("c", [18.8, 20, 2.2], "b", "1"), PetShape("c", [22, 20.4, 2], "b", "2"), PetShape("e", [13, 10, 1.4, 2], "k", "eye"), PetShape("e", [19, 10, 1.4, 2], "k", "eye"), PetShape("e", [16, 14.6, 1.6, 1.2], "d", ""), PetShape("e", [11, 13, 1.3, 0.8], "#ff8fa3", ""), PetShape("e", [21, 13, 1.3, 0.8], "#ff8fa3", "")]),
    ("noel", "Papai Noel", [["#e5484d", "#a3242a", "#ffffff"], ["#30a46c", "#1b6b44", "#ffffff"], ["#3e63dd", "#253f99", "#ffffff"], ["#8e5ad8", "#5a2f9c", "#ffffff"]], [PetShape("r", [11, 18, 3, 6, 1.2], "k", "1"), PetShape("e", [15, 14.5, 7.5, 6.5], "b", ""), PetShape("e", [15, 20, 7, 1.6], "l", ""), PetShape("r", [17, 18, 3, 6, 1.2], "k", "2"), PetShape("r", [7.6, 13.6, 14.8, 2.2, 0.6], "k", ""), PetShape("r", [13.8, 13.2, 3, 3, 0.6], "#ffcc00", ""), PetShape("e", [19.5, 14, 1.8, 3], "d", ""), PetShape("c", [19, 7.5, 4.5], "#ffd9b8", ""), PetShape("p", [16.5, 10, 24, 8.5, 23, 13.5, 19, 15.5, 16, 12.5], "l", ""), PetShape("p", [14.5, 6.2, 13, 1.6, 24, 5.8], "b", ""), PetShape("c", [13, 1.8, 1.7], "l", ""), PetShape("r", [14, 4.8, 10.5, 2.4, 1.2], "l", ""), PetShape("c", [21, 7.6, 0.8], "k", "eye"), PetShape("c", [23.4, 9, 0.9], "#ff8fa3", "")]),
    ("cavaleiro", "Cavaleiro", [["#aeb6bf", "#6b7480", "#e5484d"], ["#d4af37", "#8a6d12", "#3e63dd"], ["#5b5f6b", "#33363d", "#30a46c"], ["#3b3f4a", "#1d2026", "#bf5af2"]], [PetShape("p", [10, 11, 5.5, 21, 11, 19.5], "l", ""), PetShape("r", [11, 18, 2.8, 6, 1], "d", "1"), PetShape("r", [9.5, 10.5, 11, 9, 3], "b", ""), PetShape("r", [9.5, 14, 11, 1.6, 0.6], "d", ""), PetShape("r", [16.5, 18, 2.8, 6, 1], "d", "2"), PetShape("r", [22, 5, 1.3, 10.5, 0.6], "#e8ecf1", ""), PetShape("r", [20.3, 15.2, 4.7, 1.4, 0.6], "#ffcc00", ""), PetShape("r", [22, 16.4, 1.3, 2.6, 0.5], "#8a5a2b", ""), PetShape("e", [19.8, 15.5, 1.8, 2.4], "d", ""), PetShape("p", [12, 3.5, 8.5, 0.5, 15.5, 1.8], "l", ""), PetShape("r", [10, 2.5, 10, 9, 4], "b", ""), PetShape("r", [14.5, 5.4, 6, 2.2, 0.9], "k", ""), PetShape("c", [17.6, 6.5, 0.75], "w", "eye"), PetShape("c", [19.4, 6.5, 0.75], "w", "eye")]),
    ("robo", "Robô", [["#b8c2cc", "#6d7885", "#5ee0ff"], ["#ffb020", "#b87300", "#fff1b8"], ["#7d8cff", "#4251c9", "#c9ffde"], ["#ff6b6b", "#b83232", "#ffe1e1"]], [PetShape("r", [15.4, 1, 1.2, 4, 0.6], "d", ""), PetShape("c", [16, 1.4, 1.4], "#ff453a", ""), PetShape("r", [11, 18, 3, 6, 1], "d", "1"), PetShape("r", [18, 18, 3, 6, 1], "d", "2"), PetShape("r", [9, 11, 14, 9, 2.5], "b", ""), PetShape("r", [13, 13.5, 6, 3.5, 1.2], "l", ""), PetShape("r", [10, 4, 12, 8, 3], "b", ""), PetShape("r", [11.5, 5.5, 9, 5, 2], "#1c2430", ""), PetShape("c", [14, 8, 1.2], "l", "eye"), PetShape("c", [18, 8, 1.2], "l", "eye")]),
    ("guerreiro", "Guerreiro", [["#a87b4f", "#5a3d22", "#4fb8ff"], ["#2b2b30", "#121214", "#ff453a"], ["#e8e1d4", "#9a8a70", "#30d158"], ["#5a7d4f", "#33492b", "#ffd60a"]], [PetShape("r", [20.1, 0.6, 1.9, 11.2, 0.95], "l", "saber"), PetShape("r", [20.65, 1.2, 0.8, 10.2, 0.4], "w", "saber"), PetShape("r", [20.4, 11.5, 1.3, 3.6, 0.5], "#9aa3ad", "saber"), PetShape("r", [12, 18, 2.8, 6, 1], "d", "1"), PetShape("r", [16, 18, 2.8, 6, 1], "d", "2"), PetShape("p", [11.5, 9.5, 18.5, 9.5, 20.5, 20, 9.5, 20], "b", ""), PetShape("p", [14.2, 9.5, 16.2, 9.5, 15.6, 13.6, 14.8, 13.6], "#f1e6d2", ""), PetShape("r", [10.6, 14, 9.2, 1.6, 0.6], "d", ""), PetShape("r", [17.5, 11, 3.6, 1.9, 0.9], "b", ""), PetShape("c", [21, 12.6, 1.2], "#ffd9b8", ""), PetShape("c", [15.5, 6, 3.7], "#ffd9b8", ""), PetShape("p", [11.7, 6.2, 12.3, 2.8, 15, 1.8, 18.6, 2.6, 19.3, 4.8, 16, 4, 13.6, 4.6, 13, 7.5], "#4a3020", ""), PetShape("c", [16.8, 6.3, 0.7], "k", "eye"), PetShape("c", [18.5, 6.3, 0.7], "k", "eye")]),
    ("guerreira", "Guerreira", [["#e8e1d4", "#9a8a70", "#4fb8ff"], ["#5b4a8a", "#2f2550", "#bf5af2"], ["#2b2b30", "#121214", "#ff453a"], ["#d4af37", "#8a6d12", "#ff9f0a"]], [PetShape("r", [20.1, 0.6, 1.9, 11.2, 0.95], "l", "saber"), PetShape("r", [20.65, 1.2, 0.8, 10.2, 0.4], "w", "saber"), PetShape("r", [20.4, 11.5, 1.3, 3.6, 0.5], "#9aa3ad", "saber"), PetShape("r", [12, 18, 2.8, 6, 1], "d", "1"), PetShape("r", [16, 18, 2.8, 6, 1], "d", "2"), PetShape("p", [11.5, 9.5, 18.5, 9.5, 20.5, 20, 9.5, 20], "b", ""), PetShape("p", [14.2, 9.5, 16.2, 9.5, 15.6, 13.6, 14.8, 13.6], "#f1e6d2", ""), PetShape("r", [10.6, 14, 9.2, 1.6, 0.6], "d", ""), PetShape("r", [17.5, 11, 3.6, 1.9, 0.9], "b", ""), PetShape("c", [21, 12.6, 1.2], "#ffd9b8", ""), PetShape("p", [11.4, 6, 12.6, 10.8, 14, 10.4, 13.4, 6], "#6b3a1f", ""), PetShape("c", [15.5, 6, 3.7], "#ffd9b8", ""), PetShape("p", [11.7, 6.2, 12.3, 2.8, 15, 1.7, 18.6, 2.5, 19.3, 4.8, 16, 4, 13.6, 4.4, 13, 7.5], "#6b3a1f", ""), PetShape("c", [11.6, 3.4, 1.9], "#6b3a1f", ""), PetShape("c", [16.8, 6.3, 0.7], "k", "eye"), PetShape("c", [18.5, 6.3, 0.7], "k", "eye"), PetShape("e", [18.6, 8, 0.9, 0.5], "#ff8fa3", "")]),
]
