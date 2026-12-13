import AppKit
import EventKit
import IOKit.ps
import SwiftUI

// Temas e widgets da Dock do Mac, os mesmos da Dock do Windows, feitos em
// SwiftUI. Nada fica verificando em ciclo curto: cada widget mede só quando
// está na Dock, e o relógio anda de minuto em minuto.

// MARK: Temas

enum DockTheme: String, CaseIterable, Identifiable {
    case vidro, claro, grafite, faisca, neon, papel, canarinho

    var id: String { rawValue }

    var title: String {
        switch self {
        case .vidro: return tr("Vidro escuro")
        case .claro: return tr("Vidro claro")
        case .grafite: return tr("Grafite")
        case .faisca: return tr("Faísca")
        case .neon: return tr("Neon")
        case .papel: return tr("Papel")
        case .canarinho: return tr("Canarinho")
        }
    }

    var dark: Bool { ![.claro, .papel, .canarinho].contains(self) }
    /// Fundo de vidro do sistema (os outros são cor sólida).
    var glass: Bool { [.vidro, .claro, .faisca].contains(self) }

    var ink: Color {
        switch self {
        case .claro: return Color(red: 0.11, green: 0.11, blue: 0.13)
        case .papel: return Color(red: 0.24, green: 0.18, blue: 0.12)
        case .canarinho: return Color(red: 0, green: 0.27, blue: 0.13)
        default: return .white
        }
    }

    /// Cor da barra por cima do vidro (ou a barra inteira, sem vidro).
    var bar: Color {
        switch self {
        case .vidro: return .black.opacity(0.12)
        case .claro: return .white.opacity(0.35)
        case .faisca: return Color(red: 1, green: 0.55, blue: 0.1).opacity(0.10)
        case .grafite: return Color(red: 0.16, green: 0.17, blue: 0.19)
        case .neon: return Color(red: 0.05, green: 0.04, blue: 0.11)
        case .papel: return Color(red: 0.96, green: 0.93, blue: 0.87)
        case .canarinho: return Color(red: 1, green: 0.84, blue: 0.0)
        }
    }

    var stroke: Color {
        switch self {
        case .vidro, .grafite: return .white.opacity(0.14)
        case .claro: return .white.opacity(0.7)
        case .faisca: return Color(red: 1, green: 0.62, blue: 0.16).opacity(0.65)
        case .neon: return Color(red: 1, green: 0.2, blue: 0.85)
        case .papel: return Color(red: 0.55, green: 0.45, blue: 0.33).opacity(0.35)
        case .canarinho: return Color(red: 0, green: 0.61, blue: 0.23)
        }
    }

    /// Brilho em volta da barra (Neon e Faísca).
    var glow: Color? {
        switch self {
        case .neon: return Color(red: 1, green: 0.2, blue: 0.85).opacity(0.55)
        case .faisca: return Color(red: 1, green: 0.55, blue: 0.1).opacity(0.35)
        default: return nil
        }
    }

    /// Fundo das placas dos widgets.
    var tile: Color {
        switch self {
        case .claro: return .white.opacity(0.55)
        case .papel: return .white.opacity(0.6)
        case .canarinho: return Color(red: 0, green: 0.61, blue: 0.23).opacity(0.14)
        case .neon: return Color(red: 0.2, green: 0.9, blue: 1).opacity(0.10)
        default: return .white.opacity(0.10)
        }
    }

    var accent: Color {
        switch self {
        case .neon: return Color(red: 0.2, green: 0.95, blue: 1)
        case .canarinho: return Color(red: 0, green: 0.47, blue: 0.85)
        case .papel: return Color(red: 0.85, green: 0.42, blue: 0.12)
        default: return Color(red: 1, green: 0.62, blue: 0.16)
        }
    }
}

// MARK: Widgets

enum DockWidget: String, CaseIterable, Identifiable {
    case claude, relogio, analogico, clima, agenda, sistema, bateria, foco, agua, downloads, lixeira

    var id: String { rawValue }

    var title: String {
        switch self {
        case .claude: return tr("Uso do Claude")
        case .relogio: return tr("Relógio")
        case .analogico: return tr("Relógio analógico")
        case .clima: return tr("Clima")
        case .agenda: return tr("Agenda")
        case .sistema: return tr("Sistema")
        case .bateria: return tr("Bateria")
        case .foco: return tr("Foco")
        case .agua: return tr("Água")
        case .downloads: return tr("Downloads")
        case .lixeira: return tr("Lixeira")
        }
    }

    var wide: Bool { self == .relogio || self == .clima }
}

struct DockCity: Codable, Equatable {
    var name: String
    var lat: Double
    var lon: Double
}

/// Escolhas da Dock que não vêm dos Ajustes do macOS.
@MainActor
final class DockPrefs: ObservableObject {
    @Published var theme: DockTheme { didSet { defaults.set(theme.rawValue, forKey: "dockTheme") } }
    @Published var widgets: [DockWidget] { didSet { defaults.set(widgets.map(\.rawValue), forKey: "dockWidgets") } }
    @Published var city: DockCity? { didSet { defaults.set(try? JSONEncoder().encode(city), forKey: "dockCity") } }
    @Published private(set) var water = 0
    @Published var focusEnd: Date? { didSet { defaults.set(focusEnd, forKey: "dockFocusEnd") } }
    @Published var focusMinutes: Int { didSet { defaults.set(focusMinutes, forKey: "dockFocusMinutes") } }
    let waterGoal = 8

    private let defaults = UserDefaults.standard

    init() {
        theme = DockTheme(rawValue: defaults.string(forKey: "dockTheme") ?? "") ?? .vidro
        let saved = defaults.stringArray(forKey: "dockWidgets")?.compactMap(DockWidget.init(rawValue:))
        widgets = saved ?? [.claude, .relogio, .clima, .sistema, .downloads, .lixeira]
        city = (defaults.data(forKey: "dockCity")).flatMap { try? JSONDecoder().decode(DockCity.self, from: $0) }
        focusEnd = (defaults.object(forKey: "dockFocusEnd") as? Date).flatMap { $0 > Date() ? $0 : nil }
        focusMinutes = defaults.object(forKey: "dockFocusMinutes") as? Int ?? 25
        water = defaults.string(forKey: "dockWaterDay") == Self.today ? defaults.integer(forKey: "dockWater") : 0
    }

    private static var today: String {
        let c = Calendar.current.dateComponents([.year, .month, .day], from: Date())
        return "\(c.year ?? 0)-\(c.month ?? 0)-\(c.day ?? 0)"
    }

    func toggle(_ w: DockWidget) {
        if let i = widgets.firstIndex(of: w) {
            widgets.remove(at: i)
        } else {
            // Volta para a ordem da lista, para os widgets não ficarem soltos.
            let order = DockWidget.allCases
            widgets.append(w)
            widgets.sort { order.firstIndex(of: $0)! < order.firstIndex(of: $1)! }
        }
    }

    func drink(_ delta: Int) {
        if defaults.string(forKey: "dockWaterDay") != Self.today { water = 0 }
        water = max(0, water + delta)
        defaults.set(water, forKey: "dockWater")
        defaults.set(Self.today, forKey: "dockWaterDay")
    }
}

// MARK: Dados dos widgets

struct DockWeather: Equatable {
    var temp: Int
    var code: Int
    var day: Bool
    var days: [Day]

    struct Day: Equatable {
        var date: Date
        var code: Int
        var max: Int
        var min: Int
    }
}

struct DockEvent: Equatable {
    var title: String
    var start: Date
    var allDay: Bool
}

struct DockDownload: Equatable {
    var url: URL
    var added: Date
}

/// Mede o que os widgets mostram. Cada medida só roda com o widget na Dock e
/// a Dock à vista; o resto do tempo, nada acorda.
@MainActor
final class DockFeeds: ObservableObject {
    @Published private(set) var weather: DockWeather?
    @Published private(set) var cpu: Double?
    @Published private(set) var memory: Double?
    @Published private(set) var battery: (percent: Int, charging: Bool)?
    @Published private(set) var downloads: [DockDownload] = []
    @Published private(set) var trashFull: Bool?
    @Published private(set) var events: [DockEvent] = []
    @Published private(set) var calendarAllowed = false

    var newDownloads: Int {
        let seen = UserDefaults.standard.object(forKey: "dockDownloadsSeen") as? Date ?? .distantPast
        return downloads.filter { $0.added > seen }.count
    }

    private var active: Set<DockWidget> = []
    private var visible = true
    private var timers: [DockWidget: Timer] = [:]
    private var lastTicks: (busy: UInt64, total: UInt64)?
    private var downloadsWatch: DispatchSourceFileSystemObject?
    private var trashWatch: DispatchSourceFileSystemObject?
    private let eventStore = EKEventStore()
    private var eventsObserver: NSObjectProtocol?
    private var weatherCity: DockCity?
    private var weatherAt = Date.distantPast

    /// Liga só as medidas dos widgets que estão na Dock.
    func sync(widgets: [DockWidget], city: DockCity?, visible: Bool) {
        let want = Set(widgets)
        let changedCity = city != weatherCity
        guard want != active || visible != self.visible || changedCity else { return }
        active = want
        self.visible = visible
        weatherCity = city
        for (w, t) in timers where !want.contains(w) || !visible {
            t.invalidate()
            timers[w] = nil
        }
        if !want.contains(.downloads) { downloadsWatch?.cancel(); downloadsWatch = nil }
        if !want.contains(.lixeira) { trashWatch?.cancel(); trashWatch = nil }
        if !want.contains(.agenda), let o = eventsObserver { NotificationCenter.default.removeObserver(o); eventsObserver = nil }
        guard visible else { return }
        if want.contains(.sistema) { every(.sistema, 5) { $0.measureSystem() } }
        if want.contains(.bateria) { every(.bateria, 60) { $0.measureBattery() } }
        if want.contains(.clima) {
            if changedCity { weather = nil; weatherAt = .distantPast }
            every(.clima, 1800) { $0.loadWeather() }
        }
        if want.contains(.agenda) {
            every(.agenda, 300) { $0.loadEvents() }
            if eventsObserver == nil {
                eventsObserver = NotificationCenter.default.addObserver(forName: .EKEventStoreChanged, object: eventStore, queue: .main) { [weak self] _ in
                    MainActor.assumeIsolated { self?.loadEvents() }
                }
            }
        }
        if want.contains(.downloads), downloadsWatch == nil {
            downloadsWatch = watch(Self.downloadsDir) { $0.loadDownloads() }
            loadDownloads()
        }
        if want.contains(.lixeira), trashWatch == nil {
            trashWatch = watch(Self.trashDir) { $0.loadTrash() }
            loadTrash()
        }
    }

    private func every(_ w: DockWidget, _ seconds: TimeInterval, _ run: @escaping (DockFeeds) -> Void) {
        guard timers[w] == nil else { return }
        run(self)
        let t = Timer(timeInterval: seconds, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated { if let self { run(self) } }
        }
        t.tolerance = seconds * 0.2
        RunLoop.main.add(t, forMode: .common)
        timers[w] = t
    }

    private func watch(_ url: URL, _ run: @escaping (DockFeeds) -> Void) -> DispatchSourceFileSystemObject? {
        let fd = open(url.path, O_EVTONLY)
        guard fd >= 0 else { return nil }
        let src = DispatchSource.makeFileSystemObjectSource(fileDescriptor: fd, eventMask: [.write, .rename, .delete], queue: .main)
        src.setEventHandler { [weak self] in MainActor.assumeIsolated { if let self { run(self) } } }
        src.setCancelHandler { close(fd) }
        src.resume()
        return src
    }

    // Processador e memória, pelo próprio kernel.
    private func measureSystem() {
        var info = host_cpu_load_info()
        var count = mach_msg_type_number_t(MemoryLayout<host_cpu_load_info>.size / MemoryLayout<integer_t>.size)
        let r = withUnsafeMutablePointer(to: &info) {
            $0.withMemoryRebound(to: integer_t.self, capacity: Int(count)) { host_statistics(mach_host_self(), HOST_CPU_LOAD_INFO, $0, &count) }
        }
        if r == KERN_SUCCESS {
            let user = UInt64(info.cpu_ticks.0), system = UInt64(info.cpu_ticks.1), idle = UInt64(info.cpu_ticks.2), nice = UInt64(info.cpu_ticks.3)
            let busy = user + system + nice, total = busy + idle
            if let last = lastTicks, total > last.total {
                cpu = Double(busy - last.busy) / Double(total - last.total) * 100
            }
            lastTicks = (busy, total)
        }
        var vm = vm_statistics64()
        var vmCount = mach_msg_type_number_t(MemoryLayout<vm_statistics64>.size / MemoryLayout<integer_t>.size)
        let v = withUnsafeMutablePointer(to: &vm) {
            $0.withMemoryRebound(to: integer_t.self, capacity: Int(vmCount)) { host_statistics64(mach_host_self(), HOST_VM_INFO64, $0, &vmCount) }
        }
        if v == KERN_SUCCESS {
            let page = UInt64(vm_kernel_page_size)
            let used = (UInt64(vm.active_count) + UInt64(vm.wire_count) + UInt64(vm.compressor_page_count)) * page
            memory = min(100, Double(used) / Double(ProcessInfo.processInfo.physicalMemory) * 100)
        }
    }

    private func measureBattery() {
        guard let info = IOPSCopyPowerSourcesInfo()?.takeRetainedValue(),
              let list = IOPSCopyPowerSourcesList(info)?.takeRetainedValue() as? [CFTypeRef] else { battery = nil; return }
        for ps in list {
            guard let d = IOPSGetPowerSourceDescription(info, ps)?.takeUnretainedValue() as? [String: Any],
                  d[kIOPSTypeKey] as? String == kIOPSInternalBatteryType,
                  let now = d[kIOPSCurrentCapacityKey] as? Int, let max = d[kIOPSMaxCapacityKey] as? Int, max > 0 else { continue }
            let charging = d[kIOPSIsChargingKey] as? Bool ?? false || d[kIOPSPowerSourceStateKey] as? String == kIOPSACPowerValue
            battery = (Int((Double(now) / Double(max) * 100).rounded()), charging)
            return
        }
        battery = nil
    }

    func loadWeather(force: Bool = false) {
        guard let city = weatherCity else { weather = nil; return }
        guard force || Date().timeIntervalSince(weatherAt) > 600 else { return }
        weatherAt = Date()
        var c = URLComponents(string: "https://api.open-meteo.com/v1/forecast")!
        c.queryItems = [
            URLQueryItem(name: "latitude", value: String(city.lat)),
            URLQueryItem(name: "longitude", value: String(city.lon)),
            URLQueryItem(name: "current", value: "temperature_2m,weather_code,is_day"),
            URLQueryItem(name: "daily", value: "weather_code,temperature_2m_max,temperature_2m_min"),
            URLQueryItem(name: "timezone", value: "auto"),
            URLQueryItem(name: "forecast_days", value: "5"),
        ]
        guard let url = c.url else { return }
        Task { [weak self] in
            guard let got = try? await URLSession.shared.data(from: url),
                  let j = try? JSONSerialization.jsonObject(with: got.0) as? [String: Any],
                  let cur = j["current"] as? [String: Any], let t = cur["temperature_2m"] as? Double else { return }
            var days: [DockWeather.Day] = []
            if let d = j["daily"] as? [String: Any], let dates = d["time"] as? [String], let codes = d["weather_code"] as? [Int],
               let hi = d["temperature_2m_max"] as? [Double], let lo = d["temperature_2m_min"] as? [Double] {
                let f = DateFormatter()
                f.dateFormat = "yyyy-MM-dd"
                for i in dates.indices where i < codes.count && i < hi.count && i < lo.count {
                    if let date = f.date(from: dates[i]) { days.append(.init(date: date, code: codes[i], max: Int(hi[i].rounded()), min: Int(lo[i].rounded()))) }
                }
            }
            let w = DockWeather(temp: Int(t.rounded()), code: cur["weather_code"] as? Int ?? 0, day: (cur["is_day"] as? Int ?? 1) == 1, days: days)
            await MainActor.run { self?.weather = w }
        }
    }

    /// Procura a cidade pelo nome (geocodificação da Open-Meteo, sem pedir localização).
    static func findCity(_ name: String) async -> DockCity? {
        var c = URLComponents(string: "https://geocoding-api.open-meteo.com/v1/search")!
        c.queryItems = [URLQueryItem(name: "name", value: name), URLQueryItem(name: "count", value: "1"), URLQueryItem(name: "language", value: "pt")]
        guard let url = c.url, let got = try? await URLSession.shared.data(from: url),
              let j = try? JSONSerialization.jsonObject(with: got.0) as? [String: Any],
              let r = (j["results"] as? [[String: Any]])?.first,
              let lat = r["latitude"] as? Double, let lon = r["longitude"] as? Double else { return nil }
        return DockCity(name: r["name"] as? String ?? name, lat: lat, lon: lon)
    }

    func loadEvents() {
        calendarAllowed = EKEventStore.authorizationStatus(for: .event) == .fullAccess
        guard calendarAllowed else { events = []; return }
        let now = Date()
        let end = Calendar.current.date(byAdding: .day, value: 2, to: Calendar.current.startOfDay(for: now)) ?? now.addingTimeInterval(172_800)
        let p = eventStore.predicateForEvents(withStart: now.addingTimeInterval(-3600), end: end, calendars: nil)
        events = eventStore.events(matching: p)
            .filter { $0.status != .canceled && ($0.isAllDay || $0.endDate > now) }
            .sorted { $0.startDate < $1.startDate }
            .prefix(12)
            .map { DockEvent(title: $0.title ?? tr("Evento"), start: $0.startDate, allDay: $0.isAllDay) }
    }

    func askCalendar() {
        Task { [weak self] in
            _ = try? await self?.eventStore.requestFullAccessToEvents()
            await MainActor.run { self?.loadEvents() }
        }
    }

    static let downloadsDir = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("Downloads")
    static let trashDir = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent(".Trash")

    func loadDownloads() {
        let keys: [URLResourceKey] = [.addedToDirectoryDateKey, .creationDateKey]
        let items = (try? FileManager.default.contentsOfDirectory(at: Self.downloadsDir, includingPropertiesForKeys: keys, options: [.skipsHiddenFiles])) ?? []
        downloads = items.compactMap { url -> DockDownload? in
            guard !url.lastPathComponent.hasSuffix(".download"), !url.lastPathComponent.hasSuffix(".crdownload") else { return nil }
            let v = try? url.resourceValues(forKeys: Set(keys))
            return DockDownload(url: url, added: v?.addedToDirectoryDate ?? v?.creationDate ?? .distantPast)
        }
        .sorted { $0.added > $1.added }
        .prefix(12)
        .map { $0 }
    }

    func markDownloadsSeen() {
        UserDefaults.standard.set(Date(), forKey: "dockDownloadsSeen")
        objectWillChange.send()
    }

    /// Cheia ou vazia. Sem acesso à pasta (o macOS pede Acesso Total ao Disco), fica sem saber.
    func loadTrash() {
        guard let items = try? FileManager.default.contentsOfDirectory(atPath: Self.trashDir.path) else { trashFull = nil; return }
        trashFull = items.contains { $0 != ".DS_Store" }
    }
}

// MARK: Desenho

/// Ícone do tempo pelo código WMO da Open-Meteo.
func weatherSymbol(_ code: Int, day: Bool = true) -> String {
    switch code {
    case 0: return day ? "sun.max.fill" : "moon.stars.fill"
    case 1, 2: return day ? "cloud.sun.fill" : "cloud.moon.fill"
    case 3: return "cloud.fill"
    case 45, 48: return "cloud.fog.fill"
    case 51...57: return "cloud.drizzle.fill"
    case 61...67, 80...82: return "cloud.rain.fill"
    case 71...77, 85, 86: return "cloud.snow.fill"
    case 95...99: return "cloud.bolt.rain.fill"
    default: return "cloud.fill"
    }
}

/// Item de menu que roda um bloco (para os menus dos widgets).
final class BlockMenuItem: NSMenuItem {
    private let block: () -> Void

    init(_ title: String, symbol: String? = nil, image: NSImage? = nil, enabled: Bool = true, _ block: @escaping () -> Void) {
        self.block = block
        super.init(title: title, action: enabled ? #selector(run) : nil, keyEquivalent: "")
        target = self
        if let symbol { self.image = NSImage(systemSymbolName: symbol, accessibilityDescription: nil) }
        if let image { self.image = image }
        isEnabled = enabled
    }

    @available(*, unavailable) required init(coder: NSCoder) { fatalError() }

    @objc private func run() { block() }
}

/// Abre um menu onde está o mouse (os widgets são botões dentro de um painel
/// que não ganha foco, então o menu vem do AppKit).
func popMenu(_ items: [NSMenuItem]) {
    let menu = NSMenu()
    menu.autoenablesItems = false
    for i in items { menu.addItem(i) }
    menu.popUp(positioning: nil, at: NSEvent.mouseLocation, in: nil)
}

/// Placa de um widget: quadrada (ou dupla), no estilo do tema.
struct WidgetTile<Content: View>: View {
    let theme: DockTheme
    let size: CGFloat
    var wide = false
    var badge: Int = 0
    @ViewBuilder var content: Content

    var body: some View {
        content
            .frame(width: wide ? size * 2.1 : size, height: size)
            .background(theme.tile, in: RoundedRectangle(cornerRadius: size * 0.24, style: .continuous))
            .overlay(alignment: .topTrailing) {
                if badge > 0 {
                    Text(badge > 99 ? "99+" : "\(badge)")
                        .font(.system(size: 10, weight: .bold))
                        .monospacedDigit()
                        .foregroundStyle(.white)
                        .padding(.horizontal, 5)
                        .frame(minWidth: 17, minHeight: 17)
                        .background(Color(red: 1, green: 0.23, blue: 0.19), in: Capsule())
                        .offset(x: 5, y: -5)
                }
            }
            .foregroundStyle(theme.ink)
    }
}

/// Anel de progresso com um texto no meio.
struct DockRing: View {
    let value: Double
    let color: Color
    let track: Color
    let label: String
    var caption: String?

    var body: some View {
        ZStack {
            Circle().stroke(track, lineWidth: 3.5)
            Circle()
                .trim(from: 0, to: min(max(value, 0), 1))
                .stroke(color, style: StrokeStyle(lineWidth: 3.5, lineCap: .round))
                .rotationEffect(.degrees(-90))
            VStack(spacing: -1) {
                Text(label).font(.system(size: 10, weight: .bold)).monospacedDigit()
                if let caption { Text(caption).font(.system(size: 6.5, weight: .semibold)).opacity(0.7) }
            }
        }
        .padding(7)
    }
}

struct AnalogClock: View {
    let date: Date
    let ink: Color
    let accent: Color

    var body: some View {
        Canvas { ctx, size in
            let r = min(size.width, size.height) / 2
            let c = CGPoint(x: size.width / 2, y: size.height / 2)
            ctx.stroke(Path(ellipseIn: CGRect(x: c.x - r + 1, y: c.y - r + 1, width: 2 * r - 2, height: 2 * r - 2)), with: .color(ink.opacity(0.25)), lineWidth: 1.5)
            for i in 0..<12 {
                let a = Double(i) / 12 * 2 * .pi
                var p = Path()
                p.move(to: CGPoint(x: c.x + sin(a) * r * 0.78, y: c.y - cos(a) * r * 0.78))
                p.addLine(to: CGPoint(x: c.x + sin(a) * r * 0.88, y: c.y - cos(a) * r * 0.88))
                ctx.stroke(p, with: .color(ink.opacity(0.5)), lineWidth: i % 3 == 0 ? 1.6 : 0.8)
            }
            let k = Calendar.current.dateComponents([.hour, .minute], from: date)
            let m = Double(k.minute ?? 0), h = Double((k.hour ?? 0) % 12) + m / 60
            func hand(_ angle: Double, _ len: Double, _ width: CGFloat, _ color: Color) {
                var p = Path()
                p.move(to: c)
                p.addLine(to: CGPoint(x: c.x + sin(angle) * r * len, y: c.y - cos(angle) * r * len))
                ctx.stroke(p, with: .color(color), style: StrokeStyle(lineWidth: width, lineCap: .round))
            }
            hand(h / 12 * 2 * .pi, 0.5, 2.4, ink)
            hand(m / 60 * 2 * .pi, 0.72, 1.6, ink)
            ctx.fill(Path(ellipseIn: CGRect(x: c.x - 2, y: c.y - 2, width: 4, height: 4)), with: .color(accent))
        }
        .padding(6)
    }
}

// MARK: A fileira de widgets

struct DockWidgetsRow: View {
    @ObservedObject var store: DockStore
    @ObservedObject var prefs: DockPrefs
    @ObservedObject var feeds: DockFeeds
    let vertical: Bool
    let askName: (_ title: String, _ initial: String, _ done: @escaping (String) -> Void) -> Void

    private var theme: DockTheme { prefs.theme }
    private var size: CGFloat { store.look.tile }

    var body: some View {
        let stack = vertical ? AnyLayout(VStackLayout(spacing: 8)) : AnyLayout(HStackLayout(alignment: .bottom, spacing: 8))
        stack {
            ForEach(prefs.widgets.filter { !vertical || !$0.wide }) { w in
                tile(w)
                    .contextMenu { settingsMenu }
                    .help(help(w))
                    .accessibilityLabel(help(w))
            }
        }
    }

    // MARK: Cada widget

    @ViewBuilder private func tile(_ w: DockWidget) -> some View {
        switch w {
        case .claude: claude
        case .relogio: clock
        case .analogico: analog
        case .clima: weather
        case .agenda: agenda
        case .sistema: system
        case .bateria: battery
        case .foco: focus
        case .agua: water
        case .downloads: downloads
        case .lixeira: trash
        }
    }

    private func button<L: View>(_ action: @escaping () -> Void, @ViewBuilder _ label: () -> L) -> some View {
        Button(action: action, label: label).buttonStyle(.plain)
    }

    private var track: Color { theme.ink.opacity(0.15) }

    private var claude: some View {
        let session = store.usage?.limits.first { $0.kind == "session" }
        let p = session?.percent ?? 0
        let color: Color = p >= 90 ? .red : p >= 70 ? .orange : theme.accent
        return button({ store.openChat() }) {
            WidgetTile(theme: theme, size: size) {
                DockRing(value: p / 100, color: color, track: track, label: session == nil ? "–" : "\(Int(p.rounded()))%", caption: "5H")
            }
        }
    }

    private var clock: some View {
        button({ open(app: "com.apple.iCal") }) {
            WidgetTile(theme: theme, size: size, wide: true) {
                TimelineView(.everyMinute) { ctx in
                    VStack(spacing: 0) {
                        Text(ctx.date, format: .dateTime.hour().minute())
                            .font(.system(size: size * 0.36, weight: .semibold))
                            .monospacedDigit()
                        Text(ctx.date, format: .dateTime.weekday(.abbreviated).day().month(.abbreviated))
                            .font(.system(size: max(9, size * 0.19)))
                            .opacity(0.65)
                    }
                }
            }
        }
    }

    private var analog: some View {
        button({ open(app: "com.apple.iCal") }) {
            WidgetTile(theme: theme, size: size) {
                TimelineView(.everyMinute) { ctx in AnalogClock(date: ctx.date, ink: theme.ink, accent: theme.accent) }
            }
        }
    }

    private var weather: some View {
        button(weatherMenu) {
            WidgetTile(theme: theme, size: size, wide: true) {
                if let w = feeds.weather, let city = prefs.city {
                    HStack(spacing: 6) {
                        Image(systemName: weatherSymbol(w.code, day: w.day))
                            .symbolRenderingMode(.multicolor)
                            .font(.system(size: size * 0.42))
                        VStack(alignment: .leading, spacing: 0) {
                            Text("\(w.temp)°").font(.system(size: size * 0.32, weight: .semibold)).monospacedDigit()
                            Text(city.name).font(.system(size: max(9, size * 0.17))).opacity(0.65).lineLimit(1)
                        }
                    }
                    .padding(.horizontal, 6)
                } else {
                    VStack(spacing: 2) {
                        Image(systemName: "cloud.sun.fill").symbolRenderingMode(.multicolor).font(.system(size: size * 0.36))
                        Text(prefs.city == nil ? tr("Escolha a cidade") : "--°").font(.system(size: max(9, size * 0.17))).opacity(0.7)
                    }
                }
            }
        }
    }

    private var todayLeft: [DockEvent] {
        feeds.events.filter { !$0.allDay && Calendar.current.isDateInToday($0.start) && $0.start > Date() }
    }

    private var agenda: some View {
        let soon = todayLeft.first.map { $0.start.timeIntervalSinceNow < 900 } ?? false
        return button(agendaMenu) {
            WidgetTile(theme: theme, size: size, badge: todayLeft.count) {
                TimelineView(.everyMinute) { ctx in
                    VStack(spacing: 0) {
                        Text(ctx.date, format: .dateTime.weekday(.abbreviated))
                            .font(.system(size: max(8, size * 0.16), weight: .bold))
                            .textCase(.uppercase)
                            .foregroundStyle(Color(red: 1, green: 0.23, blue: 0.19))
                        Text(ctx.date, format: .dateTime.day())
                            .font(.system(size: size * 0.42, weight: .medium))
                            .monospacedDigit()
                            .foregroundStyle(soon ? Color.orange : theme.ink)
                    }
                }
            }
        }
    }

    private var system: some View {
        let cpu = feeds.cpu ?? 0
        return button({ open(app: "com.apple.ActivityMonitor") }) {
            WidgetTile(theme: theme, size: size) {
                DockRing(value: cpu / 100, color: cpu > 80 ? .red : theme.accent, track: track, label: "\(Int(cpu.rounded()))%", caption: "CPU")
            }
        }
    }

    private var battery: some View {
        let b = feeds.battery
        return button({ openSettings("x-apple.systempreferences:com.apple.Battery-Settings.extension") }) {
            WidgetTile(theme: theme, size: size) {
                if let b {
                    DockRing(value: Double(b.percent) / 100, color: b.percent <= 20 && !b.charging ? .red : .green, track: track,
                             label: "\(b.percent)%", caption: b.charging ? "⚡︎" : nil)
                } else {
                    Image(systemName: "powerplug.fill").font(.system(size: size * 0.38)).opacity(0.7)
                }
            }
        }
    }

    private var focus: some View {
        button(focusClick) {
            WidgetTile(theme: theme, size: size) {
                TimelineView(.everyMinute) { ctx in
                    if let end = prefs.focusEnd, end > ctx.date {
                        let left = end.timeIntervalSince(ctx.date)
                        DockRing(value: left / Double(prefs.focusMinutes * 60), color: theme.accent, track: track, label: "\(Int((left / 60).rounded(.up)))", caption: "MIN")
                    } else {
                        Image(systemName: "timer").font(.system(size: size * 0.4, weight: .medium))
                    }
                }
            }
        }
    }

    private var water: some View {
        button({ prefs.drink(1) }) {
            WidgetTile(theme: theme, size: size) {
                DockRing(value: Double(prefs.water) / Double(prefs.waterGoal), color: Color(red: 0.2, green: 0.6, blue: 1), track: track,
                         label: "\(prefs.water)/\(prefs.waterGoal)", caption: "💧")
            }
        }
    }

    private var downloads: some View {
        button(downloadsMenu) {
            WidgetTile(theme: theme, size: size, badge: feeds.newDownloads) {
                Image(systemName: "arrow.down.circle.fill")
                    .symbolRenderingMode(.hierarchical)
                    .foregroundStyle(Color(red: 0.2, green: 0.55, blue: 1))
                    .font(.system(size: size * 0.5))
            }
        }
    }

    private var trash: some View {
        button({ NSWorkspace.shared.open(DockFeeds.trashDir) }) {
            WidgetTile(theme: theme, size: size) {
                Image(systemName: feeds.trashFull == true ? "trash.fill" : "trash")
                    .font(.system(size: size * 0.44, weight: .regular))
                    .opacity(0.85)
            }
        }
    }

    // MARK: Ações

    private func open(app id: String) {
        guard let url = NSWorkspace.shared.urlForApplication(withBundleIdentifier: id) else { return }
        NSWorkspace.shared.openApplication(at: url, configuration: NSWorkspace.OpenConfiguration())
    }

    private func openSettings(_ link: String) {
        if let url = URL(string: link) { NSWorkspace.shared.open(url) }
    }

    private func chooseCity() {
        askName(tr("Cidade do clima"), prefs.city?.name ?? "") { name in
            Task { @MainActor in
                if let city = await DockFeeds.findCity(name) {
                    prefs.city = city
                } else {
                    store.say(tr("Não achei a cidade %@.", name))
                }
            }
        }
    }

    private func weatherMenu() {
        guard prefs.city != nil else { chooseCity(); return }
        var items: [NSMenuItem] = []
        if let w = feeds.weather {
            let f = DateFormatter()
            f.setLocalizedDateFormatFromTemplate("EEE d")
            for d in w.days {
                let item = BlockMenuItem("\(f.string(from: d.date))   \(d.max)° / \(d.min)°", symbol: weatherSymbol(d.code), enabled: false) {}
                items.append(item)
            }
            items.append(.separator())
        }
        items.append(BlockMenuItem(tr("Atualizar"), symbol: "arrow.clockwise") { feeds.loadWeather(force: true) })
        items.append(BlockMenuItem(tr("Trocar cidade…"), symbol: "location") { chooseCity() })
        popMenu(items)
    }

    private func agendaMenu() {
        guard feeds.calendarAllowed else {
            popMenu([BlockMenuItem(tr("Permitir acesso à agenda…"), symbol: "calendar.badge.checkmark") { feeds.askCalendar() }])
            return
        }
        var items: [NSMenuItem] = []
        let time = DateFormatter()
        time.setLocalizedDateFormatFromTemplate("HH:mm")
        let day = DateFormatter()
        day.setLocalizedDateFormatFromTemplate("EEEE d")
        var lastDay: Date?
        for e in feeds.events.prefix(8) {
            let d = Calendar.current.startOfDay(for: e.start)
            if d != lastDay {
                if lastDay != nil { items.append(.separator()) }
                let title = Calendar.current.isDateInToday(d) ? tr("Hoje") : Calendar.current.isDateInTomorrow(d) ? tr("Amanhã") : day.string(from: d)
                items.append(BlockMenuItem(title, enabled: false) {})
                lastDay = d
            }
            items.append(BlockMenuItem("\(e.allDay ? tr("Dia todo") : time.string(from: e.start))   \(e.title)") { open(app: "com.apple.iCal") })
        }
        if items.isEmpty { items.append(BlockMenuItem(tr("Nada na agenda até amanhã"), enabled: false) {}) }
        items.append(.separator())
        items.append(BlockMenuItem(tr("Abrir o Calendário"), symbol: "calendar") { open(app: "com.apple.iCal") })
        popMenu(items)
    }

    private func focusClick() {
        if let end = prefs.focusEnd, end > Date() {
            popMenu([BlockMenuItem(tr("Parar o foco"), symbol: "stop.fill") { prefs.focusEnd = nil }])
        } else {
            popMenu([15, 25, 45, 60].map { m in
                BlockMenuItem(tr("Focar por %@ min", "\(m)"), symbol: "timer") {
                    prefs.focusMinutes = m
                    prefs.focusEnd = Date().addingTimeInterval(TimeInterval(m * 60))
                    store.say(tr("Foco de %@ minutos. Eu aviso quando acabar.", "\(m)"))
                }
            })
        }
    }

    private func downloadsMenu() {
        var items: [NSMenuItem] = feeds.downloads.map { f in
            let icon = NSWorkspace.shared.icon(forFile: f.url.path)
            icon.size = NSSize(width: 18, height: 18)
            return BlockMenuItem(f.url.lastPathComponent, image: icon) { NSWorkspace.shared.open(f.url) }
        }
        if items.isEmpty { items.append(BlockMenuItem(tr("Nada em Downloads"), enabled: false) {}) }
        items.append(.separator())
        items.append(BlockMenuItem(tr("Abrir Downloads"), symbol: "folder") { NSWorkspace.shared.open(DockFeeds.downloadsDir) })
        feeds.markDownloadsSeen()
        popMenu(items)
    }

    private func help(_ w: DockWidget) -> String {
        switch w {
        case .claude:
            let s = store.usage?.limits.first { $0.kind == "session" }
            return s.map { tr("Sessão do Claude: %@%", "\(Int($0.percent.rounded()))") } ?? tr("Uso do Claude")
        case .clima:
            guard let w = feeds.weather, let c = prefs.city else { return tr("Clima: clique para escolher a cidade") }
            return "\(c.name): \(w.temp)°"
        case .agenda:
            guard feeds.calendarAllowed else { return tr("Agenda: clique para permitir o acesso") }
            guard let next = todayLeft.first else { return tr("Nada mais hoje") }
            let f = DateFormatter()
            f.setLocalizedDateFormatFromTemplate("HH:mm")
            return "\(f.string(from: next.start)) · \(next.title)"
        case .sistema:
            return tr("Processador %@%", "\(Int((feeds.cpu ?? 0).rounded()))") + " · " + tr("Memória %@%", "\(Int((feeds.memory ?? 0).rounded()))")
        case .bateria:
            return feeds.battery.map { tr("Bateria %@%", "\($0.percent)") + ($0.charging ? " · " + tr("carregando") : "") } ?? tr("Sem bateria")
        case .foco: return prefs.focusEnd == nil ? tr("Foco: clique para começar") : tr("Foco")
        case .agua: return "\(tr("Água")): \(prefs.water)/\(prefs.waterGoal) · " + tr("clique a cada copo")
        case .downloads: return feeds.newDownloads > 0 ? tr("Downloads: %@ novos", "\(feeds.newDownloads)") : tr("Downloads")
        case .lixeira: return feeds.trashFull == true ? tr("Lixeira com itens") : tr("Lixeira")
        default: return w.title
        }
    }

    // MARK: Ajustes (botão direito em qualquer widget)

    @ViewBuilder var settingsMenu: some View {
        Menu(tr("Tema")) {
            ForEach(DockTheme.allCases) { t in
                Button { prefs.theme = t } label: {
                    if t == prefs.theme { Label(t.title, systemImage: "checkmark") } else { Text(t.title) }
                }
            }
        }
        Menu(tr("Widgets")) {
            ForEach(DockWidget.allCases) { w in
                Button { prefs.toggle(w) } label: {
                    if prefs.widgets.contains(w) { Label(w.title, systemImage: "checkmark") } else { Text(w.title) }
                }
            }
        }
        if prefs.widgets.contains(.clima) { Button(tr("Cidade do clima…")) { chooseCity() } }
        if prefs.widgets.contains(.agua) { Button(tr("Zerar a água de hoje")) { prefs.drink(-prefs.water) } }
        if prefs.widgets.contains(.lixeira), feeds.trashFull == true {
            Divider()
            Button(tr("Esvaziar a Lixeira…")) { emptyTrash() }
        }
    }

    private func emptyTrash() {
        NSApp.activate(ignoringOtherApps: true)
        let alert = NSAlert()
        alert.messageText = tr("Esvaziar a Lixeira?")
        alert.informativeText = tr("Os itens são apagados para sempre.")
        alert.addButton(withTitle: tr("Esvaziar"))
        alert.addButton(withTitle: tr("Cancelar"))
        guard alert.runModal() == .alertFirstButtonReturn else { return }
        NSAppleScript(source: "tell application \"Finder\" to empty trash")?.executeAndReturnError(nil)
        feeds.loadTrash()
    }
}
