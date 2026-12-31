import AppKit
import SwiftUI

// Pilha de widgets e conversor da Dock do Mac.

// MARK: Pilha de widgets

/// Vários widgets num lugar só: a roda do mouse em cima troca o da vez. Os
/// pontinhos embaixo mostram quantos são.
struct DockStackSlot: View {
    let ids: [DockWidget]
    let size: CGFloat
    let ink: Color
    let content: (DockWidget) -> AnyView

    @State private var index = 0
    @State private var wheel = DockWheel()

    var body: some View {
        let i = index % ids.count
        content(ids[i])
            .id(ids[i])
            .transition(.opacity)
            .overlay(alignment: .bottom) {
                HStack(spacing: 3) {
                    ForEach(ids.indices, id: \.self) { j in
                        Circle().fill(ink.opacity(j == i ? 0.9 : 0.3)).frame(width: 4, height: 4)
                    }
                }
                .offset(y: size * 0.1 + 2)
                .allowsHitTesting(false)
            }
            .onHover { wheel.over = $0 }
            .onAppear { wheel.start { step in withAnimation(.easeOut(duration: 0.18)) { index = (index + step + ids.count) % ids.count } } }
            .onDisappear { wheel.stop() }
    }
}

/// Ouve a roda do mouse só enquanto a pilha está na Dock e só age com o
/// mouse em cima dela. Um giro troca um widget.
@MainActor
final class DockWheel {
    var over = false
    private var monitor: Any?
    private var last = Date.distantPast

    func start(_ flip: @escaping (Int) -> Void) {
        guard monitor == nil else { return }
        monitor = NSEvent.addLocalMonitorForEvents(matching: .scrollWheel) { [weak self] e in
            // Com ⌘, a roda troca a estação da Dock (DockSwitchWheel).
            guard let self, self.over, !e.modifierFlags.contains(.command) else { return e }
            let d = abs(e.scrollingDeltaY) >= abs(e.scrollingDeltaX) ? e.scrollingDeltaY : e.scrollingDeltaX
            if abs(d) > 1.5, Date().timeIntervalSince(self.last) > 0.35 {
                self.last = Date()
                flip(d > 0 ? -1 : 1)
            }
            return nil
        }
    }

    func stop() {
        if let monitor { NSEvent.removeMonitor(monitor) }
        monitor = nil
    }
}

/// A roda do mouse em cima das estações, ou com ⌘ em qualquer ponto da
/// Dock, troca de estação. Só ouve enquanto a Dock está na tela.
@MainActor
final class DockSwitchWheel {
    var overBar = false
    var overStations = false
    private var monitor: Any?
    private var last = Date.distantPast
    /// O gesto de dois dedos em curso já trocou de estação (uma por gesto).
    private var swiped = false

    func start(_ flip: @escaping (Int) -> Void) {
        guard monitor == nil else { return }
        monitor = NSEvent.addLocalMonitorForEvents(matching: .scrollWheel) { [weak self] e in
            guard let self else { return e }
            // Dois dedos de lado no trackpad, em qualquer ponto da Dock: uma estação por gesto.
            if self.overBar, !self.overStations, e.hasPreciseScrollingDeltas, !e.modifierFlags.contains(.command),
               abs(e.scrollingDeltaX) > abs(e.scrollingDeltaY) * 1.5 {
                if e.phase == .began { self.swiped = false }
                if !self.swiped, e.momentumPhase.isEmpty, abs(e.scrollingDeltaX) > 4 {
                    self.swiped = true
                    flip(e.scrollingDeltaX > 0 ? -1 : 1)
                }
                return nil
            }
            guard self.overStations || (self.overBar && e.modifierFlags.contains(.command)) else { return e }
            let d = abs(e.scrollingDeltaY) >= abs(e.scrollingDeltaX) ? e.scrollingDeltaY : e.scrollingDeltaX
            if abs(d) > 1.5, Date().timeIntervalSince(self.last) > 0.35 {
                self.last = Date()
                flip(d > 0 ? -1 : 1)
            }
            return nil
        }
    }

    func stop() {
        if let monitor { NSEvent.removeMonitor(monitor) }
        monitor = nil
    }
}

// MARK: Conversor

/// Um painel pequeno perto do mouse, que aceita digitação sem tirar o foco
/// do app da frente. Fecha ao clicar fora.
@MainActor
final class DockConverterPanel: NSObject, NSWindowDelegate {
    static let shared = DockConverterPanel()
    private var panel: NSPanel?

    func show() {
        if let panel, panel.isVisible { panel.close(); return }
        let p = KeyPanel(contentRect: NSRect(x: 0, y: 0, width: 300, height: 320), styleMask: [.titled, .closable, .fullSizeContentView, .nonactivatingPanel], backing: .buffered, defer: false)
        p.titlebarAppearsTransparent = true
        p.titleVisibility = .hidden
        p.isMovableByWindowBackground = true
        p.level = .popUpMenu
        p.isReleasedWhenClosed = false
        p.hidesOnDeactivate = false
        p.delegate = self
        p.contentView = NSHostingView(rootView: DockConverterView())
        p.setContentSize(p.contentView?.fittingSize ?? NSSize(width: 300, height: 320))
        let m = NSEvent.mouseLocation
        let screen = NSScreen.screens.first { $0.frame.contains(m) }?.visibleFrame ?? .zero
        var origin = NSPoint(x: m.x - p.frame.width / 2, y: m.y + 24)
        origin.x = min(max(origin.x, screen.minX + 8), screen.maxX - p.frame.width - 8)
        origin.y = min(origin.y, screen.maxY - p.frame.height - 8)
        p.setFrameOrigin(origin)
        p.makeKeyAndOrderFront(nil)
        panel = p
    }

    func windowDidResignKey(_ notification: Notification) {
        panel?.close()
    }

    private final class KeyPanel: NSPanel {
        override var canBecomeKey: Bool { true }
    }
}

enum DockUnits {
    static let categories = ["Distância", "Peso", "Volume", "Velocidade", "Área", "Dados", "Temperatura", "Fuso"]

    static func units(_ cat: String) -> [(name: String, factor: Double)] {
        switch cat {
        case "Distância": return [("km", 1000), ("m", 1), ("cm", 0.01), ("mm", 0.001), ("mi", 1609.344), ("ft", 0.3048), ("in", 0.0254)]
        case "Peso": return [("kg", 1), ("g", 0.001), ("t", 1000), ("lb", 0.45359237), ("oz", 0.028349523125)]
        case "Volume": return [("L", 1), ("ml", 0.001), ("gal", 3.785411784), (tr("xícara"), 0.24), (tr("colher"), 0.015)]
        case "Velocidade": return [("km/h", 1 / 3.6), ("m/s", 1), ("mph", 0.44704), (tr("nó"), 1852.0 / 3600)]
        case "Área": return [("km²", 1e6), ("m²", 1), ("ha", 1e4), ("acre", 4046.8564224), ("ft²", 0.09290304)]
        case "Dados": return [("B", 1), ("KB", 1024), ("MB", pow(1024, 2)), ("GB", pow(1024, 3)), ("TB", pow(1024, 4))]
        case "Temperatura": return [("°C", 0), ("°F", 0), ("K", 0)]
        default: return zones.map { ($0.name, 0) }
        }
    }

    static let zones: [(name: String, id: String)] = [
        ("São Paulo", "America/Sao_Paulo"), ("Lisboa", "Europe/Lisbon"), ("Nova York", "America/New_York"),
        ("Los Angeles", "America/Los_Angeles"), ("Londres", "Europe/London"), ("Tóquio", "Asia/Tokyo"), ("UTC", "UTC"),
    ]

    /// Lê "1.234,5" e "1234.5": com vírgula, ela é a casa decimal.
    static func number(_ text: String) -> Double? {
        let t = text.trimmingCharacters(in: .whitespaces)
        return Double(t.contains(",") ? t.replacingOccurrences(of: ".", with: "").replacingOccurrences(of: ",", with: ".") : t)
    }

    static func format(_ n: Double) -> String {
        if n != 0, abs(n) < 0.001 { return String(format: "%.2e", n) }
        let f = NumberFormatter()
        f.numberStyle = .decimal
        f.maximumFractionDigits = abs(n) < 1 ? 4 : 2
        return f.string(from: NSNumber(value: n)) ?? "\(n)"
    }

    static func rows(_ cat: String, _ unit: String, _ value: String) -> [(String, String)] {
        if cat == "Fuso" { return zoneRows(value, from: zones.first { $0.name == unit }?.id ?? "UTC").filter { $0.0 != unit } }
        let list = units(cat)
        guard let v = number(value), let from = list.first(where: { $0.name == unit }) else { return list.filter { $0.name != unit }.map { ($0.name, "–") } }
        return list.filter { $0.name != unit }.map { u in
            let out = cat == "Temperatura" ? fromC(toC(v, unit), u.name) : v * from.factor / u.factor
            return (u.name, format(out))
        }
    }

    private static func toC(_ v: Double, _ u: String) -> Double { u == "°F" ? (v - 32) * 5 / 9 : u == "K" ? v - 273.15 : v }
    private static func fromC(_ c: Double, _ u: String) -> Double { u == "°F" ? c * 9 / 5 + 32 : u == "K" ? c + 273.15 : c }

    /// O horário "hh:mm" no fuso `from`, hoje, visto em cada fuso da lista.
    static func zoneRows(_ hhmm: String, from: String) -> [(String, String)] {
        let parts = hhmm.split(separator: ":").compactMap { Int($0) }
        guard parts.count == 2, (0..<24).contains(parts[0]), (0..<60).contains(parts[1]), let tz = TimeZone(identifier: from) else { return zones.map { ($0.name, "–") } }
        var cal = Calendar(identifier: .gregorian)
        cal.timeZone = tz
        var c = cal.dateComponents([.year, .month, .day], from: Date())
        c.hour = parts[0]
        c.minute = parts[1]
        guard let at = cal.date(from: c) else { return [] }
        return zones.map { z in
            let f = DateFormatter()
            f.timeZone = TimeZone(identifier: z.id)
            f.dateFormat = "HH:mm"
            return (z.name, f.string(from: at))
        }
    }
}

struct DockConverterView: View {
    @AppStorage("dockConvCat") private var cat = "Distância"
    @AppStorage("dockConvUnit") private var unit = "km"
    @AppStorage("dockConvValue") private var value = "1"
    @FocusState private var typing: Bool

    var body: some View {
        let units = DockUnits.units(cat).map(\.name)
        VStack(alignment: .leading, spacing: 10) {
            Text(tr("Conversor")).font(.headline)
            Picker("", selection: $cat) {
                ForEach(DockUnits.categories, id: \.self) { Text(tr($0)).tag($0) }
            }
            .labelsHidden()
            .onChange(of: cat) { _, c in
                unit = DockUnits.units(c).first?.name ?? ""
                value = c == "Fuso" ? Self.nowText : "1"
            }
            HStack {
                TextField(cat == "Fuso" ? "14:00" : "1", text: $value)
                    .textFieldStyle(.roundedBorder)
                    .font(.system(size: 15, weight: .semibold).monospacedDigit())
                    .focused($typing)
                Picker("", selection: $unit) {
                    ForEach(units, id: \.self) { Text($0).tag($0) }
                }
                .labelsHidden()
                .frame(width: 120)
            }
            Divider()
            ForEach(DockUnits.rows(cat, units.contains(unit) ? unit : units.first ?? "", value), id: \.0) { name, out in
                HStack {
                    Text(name).foregroundStyle(.secondary)
                    Spacer()
                    Text(out).font(.system(size: 13, weight: .medium).monospacedDigit()).textSelection(.enabled)
                }
            }
        }
        .padding(.horizontal, 16)
        .padding(.top, 26)
        .padding(.bottom, 16)
        .frame(width: 300)
        .onAppear { typing = true }
    }

    private static var nowText: String {
        let f = DateFormatter()
        f.dateFormat = "HH:mm"
        return f.string(from: Date())
    }
}
