import AppKit
import Carbon
import SwiftUI

// Widgets da Dock do Mac que vieram depois: uso do Codex e do OpenCode,
// cronômetro, relógio mundial e progresso do tempo. O uso dos agentes vem
// do core (`/v1/usage/agentes`), que lê os registros locais de cada um.

struct AgentLimit: Decodable, Equatable {
    let kind: String
    let percent: Double
    let resetsAt: Double?

    enum CodingKeys: String, CodingKey {
        case kind, percent
        case resetsAt = "resets_at"
    }
}

struct AgentProvider: Decodable, Equatable {
    let name: String
    let tokens: UInt64
    let cost: Double
}

struct AgentUse: Decodable, Equatable {
    let found: Bool
    let today: UInt64
    let week: UInt64
    let costToday: Double?
    let costWeek: Double?
    let month: UInt64?
    let costMonth: Double?
    let topModel: String?
    let limits: [AgentLimit]
    let providers: [AgentProvider]

    enum CodingKeys: String, CodingKey {
        case found, today, week, limits, providers
        case costToday = "cost_today"
        case costWeek = "cost_week"
        case month
        case costMonth = "cost_month"
        case topModel = "top_model"
    }

    func limit(_ kind: String) -> AgentLimit? { limits.first { $0.kind == kind } }
}

struct AgentsData: Decodable, Equatable {
    let codex: AgentUse
    let opencode: AgentUse
}

/// Tokens em texto curto: 980 mil, 2,3 M.
func dockTokens(_ n: UInt64) -> String {
    let v = Double(n)
    if v >= 1_000_000 { return String(format: "%.1f M", v / 1_000_000).replacingOccurrences(of: ".", with: ",") }
    if v >= 1_000 { return String(format: "%.0f mil", v / 1_000) }
    return "\(n)"
}

/// Dólares em texto curto: $0,42 ou $12.
func dockUSD(_ v: Double) -> String {
    v >= 10 ? "$\(Int(v.rounded()))" : "$" + String(format: "%.2f", v).replacingOccurrences(of: ".", with: ",")
}

// MARK: Cronômetro

/// Guardado nos ajustes, para sobreviver a fechar o app.
@MainActor
final class DockStopwatch: ObservableObject {
    static let shared = DockStopwatch()

    @Published private(set) var started: Date?
    @Published private(set) var acc: TimeInterval
    @Published private(set) var laps: [TimeInterval]

    private let defaults = UserDefaults.standard

    private init() {
        started = defaults.object(forKey: "dockCronoStart") as? Date
        acc = defaults.double(forKey: "dockCronoAcc")
        laps = defaults.array(forKey: "dockCronoLaps") as? [TimeInterval] ?? []
    }

    var running: Bool { started != nil }
    func elapsed(at now: Date = Date()) -> TimeInterval { acc + (started.map { now.timeIntervalSince($0) } ?? 0) }

    func toggle() {
        if let s = started { acc += Date().timeIntervalSince(s); started = nil } else { started = Date() }
        save()
    }

    func lap() {
        guard running else { return }
        laps = Array(([elapsed()] + laps).prefix(20))
        save()
    }

    func reset() {
        started = nil
        acc = 0
        laps = []
        save()
    }

    private func save() {
        defaults.set(started, forKey: "dockCronoStart")
        defaults.set(acc, forKey: "dockCronoAcc")
        defaults.set(laps, forKey: "dockCronoLaps")
    }
}

/// 12:34,5 (ou 1:02:03 depois de uma hora).
func dockWatchText(_ t: TimeInterval) -> String {
    let ms = Int(t * 1000)
    let h = ms / 3_600_000, m = ms / 60_000 % 60, s = ms / 1000 % 60, c = ms / 100 % 10
    if h > 0 { return "\(h):" + String(format: "%02d:%02d", m, s) }
    return "\(m):" + String(format: "%02d", s) + ",\(c)"
}

// MARK: Relógio mundial

let dockZoneList: [(String, String)] = [
    ("São Paulo", "America/Sao_Paulo"), ("Lisboa", "Europe/Lisbon"), ("Londres", "Europe/London"), ("Paris", "Europe/Paris"),
    ("Berlim", "Europe/Berlin"), ("Nova York", "America/New_York"), ("Chicago", "America/Chicago"), ("Los Angeles", "America/Los_Angeles"),
    ("Cidade do México", "America/Mexico_City"), ("Buenos Aires", "America/Argentina/Buenos_Aires"), ("Dubai", "Asia/Dubai"),
    ("Índia", "Asia/Kolkata"), ("Singapura", "Asia/Singapore"), ("Xangai", "Asia/Shanghai"), ("Tóquio", "Asia/Tokyo"), ("Sydney", "Australia/Sydney"),
]

/// Até quatro cidades; as duas primeiras aparecem na Dock.
func dockZones() -> [(String, TimeZone)] {
    let saved = UserDefaults.standard.stringArray(forKey: "dockZones") ?? []
    let list = saved.compactMap { name in dockZoneList.first { $0.0 == name }.flatMap { z in TimeZone(identifier: z.1).map { (z.0, $0) } } }
    if !list.isEmpty { return Array(list.prefix(4)) }
    return [("Lisboa", TimeZone(identifier: "Europe/Lisbon")!), ("Nova York", TimeZone(identifier: "America/New_York")!)]
}

func dockZoneTime(_ tz: TimeZone, _ d: Date) -> String {
    let f = DateFormatter()
    f.timeZone = tz
    f.dateFormat = "HH:mm"
    return f.string(from: d)
}

// MARK: Progresso do tempo

/// Quanto do dia, da semana (começa na segunda), do mês e do ano já passou.
func dockProgress(_ d: Date) -> (day: Int, week: Int, month: Int, year: Int) {
    var cal = Calendar(identifier: .gregorian)
    cal.firstWeekday = 2
    func pc(_ c: Calendar.Component) -> Int {
        guard let i = cal.dateInterval(of: c, for: d) else { return 0 }
        return min(100, Int(d.timeIntervalSince(i.start) / i.duration * 100))
    }
    return (pc(.day), pc(.weekOfYear), pc(.month), pc(.year))
}

// MARK: Contribuições no GitHub

struct DockContrib: Equatable {
    let total: Int
    /// Contagem de cada dia, domingo a sábado, semana a semana.
    let days: [Int]

    /// Só o que o desenho precisa, da resposta do `gh api graphql`.
    static func parse(_ data: Data) -> DockContrib? {
        guard let j = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let cal = ((j["data"] as? [String: Any])?["viewer"] as? [String: Any]).flatMap({ ($0["contributionsCollection"] as? [String: Any])?["contributionCalendar"] as? [String: Any] }),
              let weeks = cal["weeks"] as? [[String: Any]] else { return nil }
        let days = weeks.flatMap { ($0["contributionDays"] as? [[String: Any]]) ?? [] }.map { $0["contributionCount"] as? Int ?? 0 }
        return days.isEmpty ? nil : DockContrib(total: cal["totalContributions"] as? Int ?? days.reduce(0, +), days: days)
    }

    /// Dias seguidos com contribuição até hoje (ontem vale, se hoje ainda está vazio).
    var streak: Int {
        var i = days.count - 1, n = 0
        if i >= 0, days[i] == 0 { i -= 1 }
        while i >= 0, days[i] > 0 { n += 1; i -= 1 }
        return n
    }
}

/// As últimas `weeks` semanas em quadradinhos; um verde só, mais forte com mais.
struct DockHeatmap: View {
    let days: [Int]
    let weeks: Int
    let ink: Color

    var body: some View {
        Canvas { ctx, size in
            let cols = (days.count + 6) / 7, from = max(0, cols - weeks), top = max(1, days.max() ?? 1)
            let cell = min(size.width / CGFloat(weeks), size.height / 7)
            let gap = cell * 0.18
            let x0 = (size.width - cell * CGFloat(weeks)) / 2, y0 = (size.height - cell * 7) / 2
            for c in 0..<weeks {
                for r in 0..<7 {
                    let i = (from + c) * 7 + r
                    let n = i < days.count ? days[i] : -1
                    let rect = CGRect(x: x0 + CGFloat(c) * cell, y: y0 + CGFloat(r) * cell, width: cell - gap, height: cell - gap)
                    let color: Color = n > 0 ? Color(red: 0.18, green: 0.75, blue: 0.33).opacity([0.38, 0.58, 0.8, 1][min(3, Int(Double(n) / Double(top) * 4 - 1e-9))]) : ink.opacity(n < 0 ? 0.05 : 0.13)
                    ctx.fill(Path(roundedRect: rect, cornerRadius: cell * 0.22), with: .color(color))
                }
            }
        }
    }
}

// MARK: Layout do teclado

struct DockInputSource: Equatable {
    let code: String
    let region: String
    let name: String
}

/// A fonte de entrada em uso: idioma ("PT"), região se houver, e o nome do sistema.
func dockInputSource() -> DockInputSource? {
    guard let src = TISCopyCurrentKeyboardInputSource()?.takeRetainedValue() else { return nil }
    return dockDescribe(src)
}

func dockDescribe(_ src: TISInputSource) -> DockInputSource {
    func prop(_ key: CFString) -> AnyObject? { TISGetInputSourceProperty(src, key).map { Unmanaged<AnyObject>.fromOpaque($0).takeUnretainedValue() } }
    let name = prop(kTISPropertyLocalizedName) as? String ?? ""
    let lang = (prop(kTISPropertyInputSourceLanguages) as? [String])?.first ?? ""
    let parts = lang.split(separator: "-").map(String.init)
    let code = parts.first.map { $0.uppercased() } ?? String(name.prefix(2)).uppercased()
    return DockInputSource(code: code, region: parts.count > 1 ? parts[parts.count - 1].uppercased() : "", name: name)
}

/// Os layouts que dá para escolher (os da barra de menus do macOS).
func dockInputSources() -> [TISInputSource] {
    let filter = [kTISPropertyInputSourceCategory as String: kTISCategoryKeyboardInputSource as Any, kTISPropertyInputSourceIsSelectCapable as String: true] as CFDictionary
    return (TISCreateInputSourceList(filter, false)?.takeRetainedValue() as? [TISInputSource]) ?? []
}

// MARK: Atalhos

/// Roda o `shortcuts` do macOS; devolve a saída se deu certo.
func dockRunShortcuts(_ args: [String]) -> Data? {
    let p = Process()
    p.executableURL = URL(fileURLWithPath: "/usr/bin/shortcuts")
    p.arguments = args
    let out = Pipe()
    p.standardOutput = out
    p.standardError = Pipe()
    guard (try? p.run()) != nil else { return nil }
    let data = out.fileHandleForReading.readDataToEndOfFile()
    p.waitUntilExit()
    return p.terminationStatus == 0 ? data : nil
}

// MARK: As placas

extension DockWidgetsRow {
    private var loadIfNeeded: () -> Void { { if store.agents == nil { store.loadAgents?() } } }

    var codexTile: some View {
        let c = store.agents?.codex
        let h5 = c?.limit("5h"), wk = c?.limit("semana") ?? c?.limit("mes")
        let p = (h5 ?? wk)?.percent ?? 0
        let color: Color = p >= 90 ? .red : p >= 70 ? .orange : Color(red: 0.06, green: 0.64, blue: 0.5)
        return button({ agentMenu(codex: true) }) {
            WidgetTile(theme: theme, size: size) {
                if h5 != nil || wk != nil {
                    DockRing(value: p / 100, color: color, track: track, label: "\(Int(p.rounded()))%", caption: h5 != nil ? "5H" : wk?.kind == "mes" ? tr("MÊS") : tr("SEM"))
                } else {
                    DockRing(value: 0, color: color, track: track, label: c?.found == true ? dockTokens(c!.today).replacingOccurrences(of: " ", with: "") : "–", caption: tr("HOJE"))
                }
            }
        }
        .onAppear(perform: loadIfNeeded)
    }

    var opencodeTile: some View {
        let o = store.agents?.opencode
        let money = (o?.costToday ?? 0) > 0
        let label = o?.found == true ? (money ? dockUSD(o!.costToday!) : dockTokens(o!.today).replacingOccurrences(of: " ", with: "")) : "–"
        return button({ agentMenu(codex: false) }) {
            WidgetTile(theme: theme, size: size) {
                DockRing(value: 0, color: Color(red: 0.96, green: 0.65, blue: 0.14), track: track, label: label, caption: tr("HOJE"))
            }
        }
        .onAppear(perform: loadIfNeeded)
    }

    func agentMenu(codex: Bool) {
        let name = codex ? "Codex" : "OpenCode"
        var items: [NSMenuItem] = []
        let info = { (t: String) in items.append(BlockMenuItem(t, enabled: false) {}) }
        if let u = codex ? store.agents?.codex : store.agents?.opencode {
            if !u.found {
                info(tr("Não encontrei o %@ neste computador", name))
            } else {
                let f = DateFormatter()
                f.setLocalizedDateFormatFromTemplate("EEE HH:mm")
                for l in u.limits {
                    let back = l.resetsAt.map { " · " + tr("volta %@", f.string(from: Date(timeIntervalSince1970: $0))) } ?? ""
                    info((l.kind == "5h" ? tr("Janela de 5 h") : l.kind == "mes" ? tr("Mês") : tr("Semana")) + ": \(Int(l.percent.rounded()))%" + back)
                }
                if !u.limits.isEmpty { items.append(.separator()) }
                info(tr("Hoje") + ": " + dockTokens(u.today) + " tokens" + ((u.costToday ?? 0) > 0 ? " · " + dockUSD(u.costToday!) : ""))
                info(tr("Na semana") + ": " + dockTokens(u.week) + " tokens" + ((u.costWeek ?? 0) > 0 ? " · " + dockUSD(u.costWeek!) : ""))
                if let m = u.month { info(tr("Em 30 dias") + ": " + dockTokens(m) + " tokens" + ((u.costMonth ?? 0) > 0 ? " · " + dockUSD(u.costMonth!) : "")) }
                if let model = u.topModel { info(tr("Modelo mais usado") + ": " + model) }
                for p in u.providers {
                    info("   " + p.name + ": " + dockTokens(p.tokens) + (p.cost > 0 ? " · " + dockUSD(p.cost) : ""))
                }
            }
        } else {
            info(tr("Lendo…"))
        }
        items.append(.separator())
        items.append(BlockMenuItem(tr("Atualizar"), symbol: "arrow.clockwise") { store.loadAgents?() })
        popMenu(items)
    }

    var cronoTile: some View {
        DockCronoTile(theme: theme, size: size, track: track) { cronoMenu() }
    }

    func cronoMenu() {
        let w = DockStopwatch.shared
        var items: [NSMenuItem] = [BlockMenuItem(dockWatchText(w.elapsed()), enabled: false) {}]
        items.append(BlockMenuItem(w.running ? tr("Pausar") : tr("Começar"), symbol: w.running ? "pause.fill" : "play.fill") { w.toggle() })
        if w.running { items.append(BlockMenuItem(tr("Volta"), symbol: "flag") { w.lap() }) }
        if w.elapsed() > 0 { items.append(BlockMenuItem(tr("Zerar"), symbol: "arrow.counterclockwise") { w.reset() }) }
        if !w.laps.isEmpty {
            items.append(.separator())
            for (i, l) in w.laps.enumerated() {
                let split = l - (i + 1 < w.laps.count ? w.laps[i + 1] : 0)
                items.append(BlockMenuItem(tr("Volta %@", "\(w.laps.count - i)") + ": " + dockWatchText(split), enabled: false) {})
            }
        }
        popMenu(items)
    }

    var zonesTile: some View {
        button(zonesMenu) {
            WidgetTile(theme: theme, size: size, wide: true) {
                TimelineView(.everyMinute) { ctx in
                    VStack(alignment: .leading, spacing: roomy ? 2 : 0) {
                        ForEach(Array(dockZones().prefix(2).enumerated()), id: \.offset) { _, z in
                            HStack(spacing: 4) {
                                Text(z.0).opacity(0.7).lineLimit(1).minimumScaleFactor(0.7)
                                Spacer(minLength: 2)
                                Text(dockZoneTime(z.1, ctx.date)).fontWeight(.bold).monospacedDigit()
                            }
                        }
                    }
                    .font(.system(size: max(8, size * 0.2)))
                    .padding(.horizontal, size * 0.16)
                }
            }
        }
    }

    func zonesMenu() {
        let now = Date()
        let current = dockZones()
        let save = { (names: [String]) in UserDefaults.standard.set(names, forKey: "dockZones"); prefs.objectWillChange.send() }
        var items: [NSMenuItem] = []
        for (i, z) in current.enumerated() {
            items.append(BlockMenuItem("\(z.0)  \(dockZoneTime(z.1, now))", symbol: "globe", enabled: current.count > 1) {
                save(current.enumerated().filter { $0.offset != i }.map { $0.element.0 })
            })
        }
        if current.count > 1 { items.append(BlockMenuItem(tr("Clique numa cidade para tirar"), enabled: false) {}) }
        if current.count < 4 {
            items.append(.separator())
            let add = NSMenuItem(title: tr("Adicionar cidade"), action: nil, keyEquivalent: "")
            let sub = NSMenu()
            for z in dockZoneList where !current.contains(where: { $0.0 == z.0 }) {
                sub.addItem(BlockMenuItem(z.0) { save(current.map(\.0) + [z.0]) })
            }
            add.submenu = sub
            items.append(add)
        }
        popMenu(items)
    }

    var progressTile: some View {
        button(progressMenu) {
            WidgetTile(theme: theme, size: size) {
                TimelineView(.everyMinute) { ctx in
                    let p = dockProgress(ctx.date)
                    ZStack {
                        DockRing(value: Double(p.year) / 100, color: Color(red: 0.37, green: 0.36, blue: 0.9), track: track, label: "")
                            .padding(size * 0.02)
                        DockRing(value: Double(p.day) / 100, color: Color(red: 0.75, green: 0.35, blue: 0.95), track: .clear, label: "\(p.day)%", caption: tr("DIA"))
                            .padding(size * 0.1)
                    }
                }
            }
        }
    }

    func progressMenu() {
        let p = dockProgress(Date())
        popMenu([(tr("Dia"), p.day), (tr("Semana"), p.week), (tr("Mês"), p.month), (tr("Ano"), p.year)].map { (name: String, v: Int) -> NSMenuItem in
            let bar = String(repeating: "▰", count: v / 10) + String(repeating: "▱", count: 10 - v / 10)
            return BlockMenuItem("\(name)  \(bar)  \(v)%", enabled: false) {}
        })
    }

    var layoutTile: some View {
        let s = feeds.inputSource
        return button(layoutMenu) {
            WidgetTile(theme: theme, size: size) {
                if let s {
                    VStack(spacing: 1) {
                        Text(s.code).font(.system(size: size * 0.3, weight: .heavy))
                        if roomy, !s.region.isEmpty { Text(s.region).font(.system(size: size * 0.14, weight: .semibold)).opacity(0.6) }
                    }
                } else {
                    Image(systemName: "keyboard").font(.system(size: size * 0.4, weight: .medium))
                }
            }
        }
    }

    func layoutMenu() {
        let current = feeds.inputSource?.name
        let items: [NSMenuItem] = dockInputSources().map { (src: TISInputSource) -> NSMenuItem in
            let d = dockDescribe(src)
            let item = BlockMenuItem(d.name) { _ = TISSelectInputSource(src) }
            item.state = d.name == current ? .on : .off
            return item
        }
        popMenu(items.isEmpty ? [BlockMenuItem(tr("Nenhum outro layout ligado"), enabled: false) {}] : items)
    }

    var contribTile: some View {
        button(contribMenu) {
            WidgetTile(theme: theme, size: size, wide: true) {
                DockHeatmap(days: feeds.contrib?.days ?? [], weeks: 17, ink: theme.ink)
                    .padding(.horizontal, size * 0.12)
                    .padding(.vertical, size * 0.16)
            }
        }
    }

    func contribMenu() {
        var items: [NSMenuItem] = []
        if let c = feeds.contrib {
            let info = { (t: String) in items.append(BlockMenuItem(t, enabled: false) {}) }
            info(tr("No último ano") + ": \(c.total)")
            info(tr("Nos últimos 7 dias") + ": \(c.days.suffix(7).reduce(0, +))")
            info(tr("Dias seguidos") + ": \(c.streak)")
            info(tr("Melhor dia") + ": \(c.days.max() ?? 0)")
        } else {
            items.append(BlockMenuItem(tr("Instale o GitHub CLI e entre com gh auth login"), enabled: false) {})
        }
        items.append(.separator())
        items.append(BlockMenuItem(tr("Atualizar"), symbol: "arrow.clockwise") { feeds.loadContrib() })
        popMenu(items)
    }

    /// Os Atalhos do macOS: lista pelo `shortcuts` do sistema e roda o escolhido.
    func shortcutsMenu() {
        Task.detached {
            let names = dockRunShortcuts(["list"]).map { String(decoding: $0, as: UTF8.self).split(separator: "\n").map(String.init).filter { !$0.isEmpty } } ?? []
            await MainActor.run {
                var items: [NSMenuItem] = names.prefix(40).map { name in
                    BlockMenuItem(name, symbol: "play.fill") { Task.detached { _ = dockRunShortcuts(["run", name]) } }
                }
                if items.isEmpty { items.append(BlockMenuItem(tr("Nenhum atalho ainda"), enabled: false) {}) }
                items.append(.separator())
                items.append(BlockMenuItem(tr("Abrir o app Atalhos"), symbol: "arrow.up.forward.app") {
                    if let url = NSWorkspace.shared.urlForApplication(withBundleIdentifier: "com.apple.shortcuts") { NSWorkspace.shared.openApplication(at: url, configuration: .init()) }
                })
                popMenu(items)
            }
        }
    }

    func agentsHelp(_ w: DockWidget) -> String {
        switch w {
        case .atalhos: return tr("Atalhos: clique para rodar um atalho do macOS")
        case .layout:
            guard let s = feeds.inputSource else { return tr("Layout do teclado") }
            return tr("Layout do teclado: %@", s.name) + " · " + tr("clique para trocar")
        case .contribuicoes:
            guard let c = feeds.contrib else { return tr("Contribuições no GitHub: carregando…") }
            return tr("%@ contribuições no último ano", "\(c.total)") + " · " + tr("%@ dias seguidos", "\(c.streak)")
        case .codex:
            guard let c = store.agents?.codex else { return tr("Codex: lendo…") }
            guard c.found else { return tr("Não encontrei o %@ neste computador", "Codex") }
            if let h = c.limit("5h") { return tr("Codex: 5 h em %@%", "\(Int(h.percent.rounded()))") }
            return tr("Codex hoje: %@ tokens", dockTokens(c.today))
        case .opencode:
            guard let o = store.agents?.opencode else { return tr("OpenCode: lendo…") }
            guard o.found else { return tr("Não encontrei o %@ neste computador", "OpenCode") }
            return tr("OpenCode hoje: %@ tokens", dockTokens(o.today)) + ((o.costToday ?? 0) > 0 ? " · " + dockUSD(o.costToday!) : "")
        case .cronometro:
            let s = DockStopwatch.shared
            return s.running ? tr("Cronômetro: %@", dockWatchText(s.elapsed())) : s.elapsed() > 0 ? tr("Cronômetro parado em %@", dockWatchText(s.elapsed())) : tr("Cronômetro: clique para começar")
        case .mundial:
            return dockZones().map { "\($0.0) \(dockZoneTime($0.1, Date()))" }.joined(separator: " · ")
        case .progresso:
            let p = dockProgress(Date())
            return tr("Dia %@%", "\(p.day)") + " · " + tr("ano %@%", "\(p.year)")
        default: return w.title
        }
    }
}

/// Fica de olho no cronômetro; só atualiza a cada segundo enquanto ele corre.
@MainActor
struct DockCronoTile: View {
    let theme: DockTheme
    let size: CGFloat
    let track: Color
    let action: () -> Void
    @ObservedObject private var watch = DockStopwatch.shared

    var body: some View {
        Button(action: action) {
            WidgetTile(theme: theme, size: size) {
                TimelineView(.periodic(from: .now, by: watch.running ? 1 : 3600)) { ctx in
                    let t = watch.elapsed(at: ctx.date)
                    let s = Int(t)
                    DockRing(value: Double(s % 60) / 60, color: watch.running ? .green : .gray, track: track,
                             label: s >= 3600 ? "\(s / 3600)h" + String(format: "%02d", s / 60 % 60) : "\(s / 60):" + String(format: "%02d", s % 60),
                             caption: watch.running ? tr("RODANDO") : t > 0 ? tr("PAUSA") : tr("CRONO"))
                }
            }
        }
        .buttonStyle(.plain)
    }
}
