import AppKit
import SwiftUI

// MARK: Neve na tela toda

/// Neve por cima de tudo (só no Mac): cai sem pegar cliques e assenta em cima das
/// janelas. Nevadas de 20 s a cada 80 s, a 24 quadros por segundo; entre uma e
/// outra só confere de 2 em 2 s se alguma janela mexeu (a neve dela cai). Liga em
/// "Neve na tela toda", no menu da Dock, com um tema de Natal.
@MainActor final class ScreenSnow {
    static let shared = ScreenSnow()
    static let key = "dockScreenSnow"
    private var panels: [NSPanel] = []
    private var screensObserver: NSObjectProtocol?

    static var wanted: Bool { UserDefaults.standard.bool(forKey: key) }

    func update(on: Bool) {
        let reduce = NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
        let want = on && !reduce
        if want != !panels.isEmpty || (on && reduce) { NSLog("Oficina: neve na tela %@%@", want ? "ligada" : "desligada", on && reduce ? " (Reduzir movimento está ligado)" : "") }
        if want && panels.isEmpty { show() } else if !want && !panels.isEmpty { hide() }
    }

    private func show() {
        for screen in NSScreen.screens {
            let p = NSPanel(contentRect: screen.frame, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
            p.level = NSWindow.Level(rawValue: NSWindow.Level.floating.rawValue - 1)
            p.isOpaque = false
            p.backgroundColor = .clear
            p.hasShadow = false
            p.ignoresMouseEvents = true
            p.collectionBehavior = [.canJoinAllSpaces, .stationary, .ignoresCycle, .fullScreenAuxiliary]
            p.contentView = NSHostingView(rootView: ScreenSnowView(model: ScreenSnowModel(screen: screen.frame)))
            p.setFrame(screen.frame, display: false)
            p.orderFrontRegardless()
            panels.append(p)
        }
        screensObserver = NotificationCenter.default.addObserver(forName: NSApplication.didChangeScreenParametersNotification, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self, !self.panels.isEmpty else { return }
                self.hide()
                self.show()
            }
        }
    }

    private func hide() {
        panels.forEach { $0.orderOut(nil) }
        panels = []
        if let o = screensObserver { NotificationCenter.default.removeObserver(o); screensObserver = nil }
    }
}

/// O estado de uma tela: flocos no ar, bordas de cima das janelas à vista e a neve
/// assentada em cada janela (some quando a janela mexe ou fecha).
@MainActor final class ScreenSnowModel {
    struct Flake { var x, y, v, r, p: CGFloat }
    struct Edge { let id: Int; let y: CGFloat; let x0: CGFloat; let x1: CGFloat }
    struct Pile { var rect: CGRect; var heights: [CGFloat] }
    static let bucket: CGFloat = 6
    static let maxHeight: CGFloat = 12

    let screen: CGRect
    private(set) var flakes: [Flake] = []
    private(set) var edges: [Edge] = []
    private(set) var piles: [Int: Pile] = [:]
    var spawning = true
    private var last: Date?
    private var lastWindows = Date.distantPast

    private var logged = false

    init(screen: CGRect) { self.screen = screen }

    /// Janelas comuns à vista, da frente para a de trás, nas coordenadas desta tela
    /// (origem em cima, à esquerda). Devolve se algo mudou.
    @discardableResult
    func refreshWindows() -> Bool {
        lastWindows = Date()
        let mainHeight = NSScreen.screens.first?.frame.height ?? screen.height
        let top = mainHeight - screen.maxY
        let me = Int(getpid())
        let list = (CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]]) ?? []
        var rects: [(Int, CGRect)] = []
        for w in list {
            guard (w[kCGWindowLayer as String] as? Int) == 0, (w[kCGWindowOwnerPID as String] as? Int) != me,
                  (w[kCGWindowAlpha as String] as? Double ?? 1) > 0.1,
                  let id = w[kCGWindowNumber as String] as? Int,
                  let b = w[kCGWindowBounds as String] as? NSDictionary,
                  let r = CGRect(dictionaryRepresentation: b as CFDictionary),
                  r.width > 80, r.height > 40 else { continue }
            let v = CGRect(x: r.minX - screen.minX, y: r.minY - top, width: r.width, height: r.height)
            guard v.maxX > 0, v.minX < screen.width, v.minY > 4, v.minY < screen.height else { continue }
            rects.append((id, v))
        }
        // A borda de cima de cada janela, menos o que as da frente tapam.
        var newEdges: [Edge] = []
        for (i, (id, r)) in rects.enumerated() {
            var spans: [(CGFloat, CGFloat)] = [(max(0, r.minX), min(screen.width, r.maxX))]
            for (_, f) in rects[..<i] where f.minY - 1 <= r.minY && r.minY <= f.maxY {
                spans = spans.flatMap { s -> [(CGFloat, CGFloat)] in
                    if f.maxX <= s.0 || f.minX >= s.1 { return [s] }
                    return [(s.0, f.minX), (f.maxX, s.1)].filter { $0.1 - $0.0 > 4 }
                }
            }
            newEdges += spans.map { Edge(id: id, y: r.minY, x0: $0.0, x1: $0.1) }
        }
        // Janela que mexeu, mudou de tamanho ou fechou: a neve dela cai.
        let now = Dictionary(rects, uniquingKeysWith: { a, _ in a })
        var changed = false
        for (id, pile) in piles where now[id] != pile.rect {
            piles[id] = nil
            changed = true
        }
        let edgesChanged = newEdges.map { "\($0.id):\($0.x0):\($0.x1):\($0.y)" } != edges.map { "\($0.id):\($0.x0):\($0.x1):\($0.y)" }
        edges = newEdges
        if !logged { logged = true; NSLog("Oficina: neve na tela vê %d janelas e %d bordas", rects.count, newEdges.count) }
        for (id, r) in rects where piles[id] == nil && edges.contains(where: { $0.id == id }) {
            piles[id] = Pile(rect: r, heights: Array(repeating: 0, count: Int(r.width / Self.bucket) + 1))
        }
        return changed || (edgesChanged && !piles.values.allSatisfy { $0.heights.allSatisfy { $0 == 0 } })
    }

    /// Um quadro da nevada: cria, move e assenta flocos. Devolve se ainda há flocos.
    func step(now: Date, size: CGSize) -> Bool {
        let dt = CGFloat(min(0.1, now.timeIntervalSince(last ?? now)))
        last = now
        if now.timeIntervalSince(lastWindows) > 1 { refreshWindows() }
        // Leve, normal ou nevasca: a mesma escolha da neve da barra.
        let level = DockSnowPile.shared.intensity
        let want = Int(size.width / 1440 * [70, 140, 240][max(0, min(2, level))])
        let spread = flakes.isEmpty
        if spawning { while flakes.count < want { flakes.append(newFlake(width: size.width, height: spread ? size.height : 0)) } }
        var kept: [Flake] = []
        kept.reserveCapacity(flakes.count)
        for var f in flakes {
            let y0 = f.y
            f.y += f.v * dt
            f.p += dt * 1.2
            f.x += sin(f.p) * 18 * dt
            if f.y > size.height + 4 { if spawning { kept.append(newFlake(width: size.width, height: 0)) }; continue }
            if let e = edges.first(where: { f.x >= $0.x0 && f.x <= $0.x1 && y0 <= $0.y - height(e: $0, x: f.x) && f.y >= $0.y - height(e: $0, x: f.x) }) {
                land(e, x: f.x, amount: [1.2, 2, 3][max(0, min(2, level))])
                if spawning { kept.append(newFlake(width: size.width, height: 0)) }
                continue
            }
            kept.append(f)
        }
        flakes = kept
        return !flakes.isEmpty
    }

    /// Um floco novo acima da tela; no começo da nevada, espalhado pela tela inteira.
    private func newFlake(width: CGFloat, height: CGFloat) -> Flake {
        Flake(x: .random(in: 0...width), y: height > 0 ? .random(in: -40...height) : -.random(in: 4...300), v: .random(in: 34...70), r: .random(in: 0.9...2.6), p: .random(in: 0...6))
    }

    private func height(e: Edge, x: CGFloat) -> CGFloat {
        guard let pile = piles[e.id] else { return 0 }
        let i = Int((x - pile.rect.minX) / Self.bucket)
        return pile.heights.indices.contains(i) ? pile.heights[i] : 0
    }

    private func land(_ e: Edge, x: CGFloat, amount: CGFloat) {
        guard var pile = piles[e.id] else { return }
        let i = Int((x - pile.rect.minX) / Self.bucket)
        for (k, add) in [(i, 1), (i - 1, 0.5), (i + 1, 0.5), (i - 2, 0.2), (i + 2, 0.2)] as [(Int, CGFloat)] where pile.heights.indices.contains(k) {
            pile.heights[k] = min(Self.maxHeight, pile.heights[k] + add * amount)
        }
        piles[e.id] = pile
    }

    func draw(_ g: GraphicsContext, flakesToo: Bool) {
        // A neve assentada: só no trecho de cada borda que está à vista.
        for e in edges {
            guard let pile = piles[e.id] else { continue }
            var path = Path()
            let start = max(0, Int((e.x0 - pile.rect.minX) / Self.bucket)), end = min(pile.heights.count - 1, Int((e.x1 - pile.rect.minX) / Self.bucket))
            guard start < end, pile.heights[start...end].contains(where: { $0 > 0.3 }) else { continue }
            path.move(to: CGPoint(x: e.x0, y: e.y + 1))
            for i in start...end {
                let x = min(max(pile.rect.minX + (CGFloat(i) + 0.5) * Self.bucket, e.x0), e.x1)
                path.addLine(to: CGPoint(x: x, y: e.y + 1 - pile.heights[i]))
            }
            path.addLine(to: CGPoint(x: e.x1, y: e.y + 1))
            path.closeSubpath()
            g.fill(path, with: .color(.white.opacity(0.95)))
        }
        guard flakesToo else { return }
        for f in flakes where f.y > 0 {
            g.fill(Path(ellipseIn: CGRect(x: f.x - f.r, y: f.y - f.r, width: f.r * 2, height: f.r * 2)), with: .color(.white.opacity(0.85)))
        }
    }
}

struct ScreenSnowView: View {
    let model: ScreenSnowModel
    @State private var animating = true
    @State private var redraw = 0

    var body: some View {
        TimelineView(.animation(minimumInterval: 1.0 / 24, paused: !animating)) { tl in
            Canvas { g, size in
                _ = redraw
                if animating { _ = model.step(now: tl.date, size: size) }
                model.draw(g, flakesToo: animating)
            }
        }
        .allowsHitTesting(false)
        .task {
            let model = model
            await MainActor.run { model.refreshWindows() }
            while !Task.isCancelled {
                // 20 s de neve caindo, depois os últimos flocos chegam ao chão.
                await MainActor.run { model.spawning = true }
                animating = true
                try? await Task.sleep(nanoseconds: 20_000_000_000)
                await MainActor.run { model.spawning = false }
                try? await Task.sleep(nanoseconds: 8_000_000_000)
                animating = false
                redraw += 1
                // Parada: de 2 em 2 s vê se alguma janela mexeu.
                for _ in 0..<26 {
                    try? await Task.sleep(nanoseconds: 2_000_000_000)
                    if await MainActor.run(body: { model.refreshWindows() }) { redraw += 1 }
                }
            }
        }
    }
}
