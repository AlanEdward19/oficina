import AppKit
import EventKit
import IOKit.ps
import SwiftUI
import UniformTypeIdentifiers

// Temas e widgets da Dock do Mac, os mesmos da Dock do Windows, feitos em
// SwiftUI. Nada fica verificando em ciclo curto: cada widget mede só quando
// está na Dock, e o relógio anda de minuto em minuto.

// MARK: Temas

enum DockTheme: String, CaseIterable, Identifiable {
    case vidro, claro, vidroLiquido = "vidro-liquido", grafite, faisca, flutuante, prateleira, neon, papel, canarinho
    case meiaNoite = "meia-noite", cristal, foguete
    case natal, noiteDeNeve = "noite-de-neve", bengala
    case halloween, noiteAssombrada = "noite-assombrada", doces
    case juizoFinal = "juizo-final", armadura, mutante, galaxia, ladoSombrio = "lado-sombrio"
    case magiaEscarlate = "magia-escarlate", magiaEsmeralda = "magia-esmeralda", magiaSafira = "magia-safira", magiaAmbar = "magia-ambar"

    var id: String { rawValue }

    var title: String {
        switch self {
        case .vidro: return tr("Vidro escuro")
        case .claro: return tr("Vidro claro")
        case .grafite: return tr("Grafite")
        case .faisca: return tr("Faísca")
        case .flutuante: return tr("Flutuante")
        case .prateleira: return tr("Prateleira")
        case .vidroLiquido: return tr("Vidro líquido")
        case .neon: return tr("Neon")
        case .papel: return tr("Papel")
        case .canarinho: return tr("Canarinho")
        case .meiaNoite: return tr("Meia-noite")
        case .cristal: return tr("Cristal")
        case .foguete: return tr("Foguete")
        case .natal: return tr("Natal")
        case .noiteDeNeve: return tr("Noite de neve")
        case .bengala: return tr("Bengala doce")
        case .halloween: return tr("Halloween")
        case .noiteAssombrada: return tr("Noite assombrada")
        case .doces: return tr("Doces")
        case .juizoFinal: return tr("Juízo Final")
        case .armadura: return tr("Armadura")
        case .mutante: return tr("Mutante")
        case .galaxia: return tr("Galáxia")
        case .ladoSombrio: return tr("Lado sombrio")
        case .magiaEscarlate: return tr("Magia escarlate")
        case .magiaEsmeralda: return tr("Magia esmeralda")
        case .magiaSafira: return tr("Magia safira")
        case .magiaAmbar: return tr("Magia âmbar")
        }
    }

    /// Temas de época da mesma família ganham os mesmos enfeites.
    var family: DockTheme? {
        switch self {
        case .natal, .noiteDeNeve, .bengala: return .natal
        case .halloween, .noiteAssombrada, .doces: return .halloween
        default: return nil
        }
    }

    /// O tema da época do ano, para quem liga "Tema da época".
    static func season(_ date: Date = Date()) -> DockTheme? {
        let c = Calendar.current.dateComponents([.month, .day], from: date)
        switch (c.month ?? 0, c.day ?? 0) {
        case (12, _), (1, 1...6): return .natal
        case (10, 24...31), (11, 1): return .halloween
        default: return nil
        }
    }

    var dark: Bool { ![.claro, .papel, .canarinho, .cristal, .bengala, .doces, .magiaAmbar].contains(self) }
    /// As quatro casas da Magia: velas flutuando em cima da barra.
    var magic: Bool { [.magiaEscarlate, .magiaEsmeralda, .magiaSafira, .magiaAmbar].contains(self) }
    /// Fundo de vidro do sistema (os outros são cor sólida).
    var glass: Bool { [.vidro, .claro, .faisca, .cristal].contains(self) }

    var ink: Color {
        switch self {
        case .claro: return Color(red: 0.11, green: 0.11, blue: 0.13)
        case .papel: return Color(red: 0.24, green: 0.18, blue: 0.12)
        case .canarinho: return Color(red: 0, green: 0.27, blue: 0.13)
        case .cristal: return Color(red: 0.1, green: 0.14, blue: 0.2)
        case .bengala: return Color(red: 0.48, green: 0.05, blue: 0.08)
        case .doces: return Color(red: 0.23, green: 0.1, blue: 0)
        case .magiaAmbar: return Color(red: 0.12, green: 0.09, blue: 0)
        default: return .white
        }
    }

    /// O fundo da barra: a cor, ou um degradê nos temas que pedem.
    var fill: AnyShapeStyle {
        let down = { (stops: [Gradient.Stop]) in AnyShapeStyle(LinearGradient(stops: stops, startPoint: .top, endPoint: .bottom)) }
        switch self {
        case .meiaNoite: return down([.init(color: Color(red: 0.08, green: 0.09, blue: 0.22), location: 0), .init(color: Color(red: 0.02, green: 0.03, blue: 0.09), location: 1)])
        case .cristal:
            return down([.init(color: .white.opacity(0.8), location: 0), .init(color: Color(red: 0.89, green: 0.93, blue: 0.97).opacity(0.7), location: 0.46),
                         .init(color: Color(red: 0.7, green: 0.78, blue: 0.88).opacity(0.72), location: 0.5), .init(color: Color(red: 0.83, green: 0.89, blue: 0.95).opacity(0.78), location: 1)])
        case .foguete: return down([.init(color: Color(red: 0.13, green: 0.06, blue: 0.05), location: 0), .init(color: Color(red: 0.05, green: 0.02, blue: 0.02), location: 1)])
        case .noiteDeNeve: return down([.init(color: Color(red: 0.09, green: 0.16, blue: 0.31), location: 0), .init(color: Color(red: 0.03, green: 0.06, blue: 0.16), location: 1)])
        case .noiteAssombrada: return down([.init(color: Color(red: 0.05, green: 0.13, blue: 0.14), location: 0), .init(color: Color(red: 0.02, green: 0.05, blue: 0.06), location: 1)])
        case .doces:
            let w = Color(red: 1, green: 0.98, blue: 0.93), y = Color(red: 1, green: 0.73, blue: 0.12), o = Color(red: 1, green: 0.45, blue: 0.09)
            return down([.init(color: w, location: 0), .init(color: w, location: 0.32), .init(color: y, location: 0.32), .init(color: y, location: 0.64), .init(color: o, location: 0.64), .init(color: o, location: 1)])
        case .juizoFinal: return down([.init(color: Color(red: 0.28, green: 0.31, blue: 0.33), location: 0), .init(color: Color(red: 0.12, green: 0.13, blue: 0.15), location: 1)])
        case .armadura:
            return down([.init(color: Color(red: 0.8, green: 0.17, blue: 0.16), location: 0), .init(color: Color(red: 0.59, green: 0.07, blue: 0.07), location: 0.48), .init(color: Color(red: 0.41, green: 0.03, blue: 0.04), location: 1)])
        case .mutante: return down([.init(color: Color(red: 0.1, green: 0.24, blue: 0.58), location: 0), .init(color: Color(red: 0.04, green: 0.11, blue: 0.31), location: 1)])
        case .galaxia: return down([.init(color: Color(red: 0.02, green: 0.03, blue: 0.07), location: 0), .init(color: Color(red: 0, green: 0, blue: 0.02), location: 1)])
        case .ladoSombrio: return down([.init(color: Color(red: 0.1, green: 0.02, blue: 0.03), location: 0), .init(color: Color(red: 0.02, green: 0, blue: 0), location: 1)])
        case .magiaEscarlate: return down([.init(color: Color(red: 0.43, green: 0.07, blue: 0.1), location: 0), .init(color: Color(red: 0.2, green: 0.02, blue: 0.04), location: 1)])
        case .magiaEsmeralda: return down([.init(color: Color(red: 0.06, green: 0.27, blue: 0.17), location: 0), .init(color: Color(red: 0.02, green: 0.1, blue: 0.06), location: 1)])
        case .magiaSafira: return down([.init(color: Color(red: 0.09, green: 0.17, blue: 0.39), location: 0), .init(color: Color(red: 0.03, green: 0.06, blue: 0.17), location: 1)])
        case .magiaAmbar: return down([.init(color: Color(red: 0.96, green: 0.78, blue: 0.2), location: 0), .init(color: Color(red: 0.84, green: 0.63, blue: 0.07), location: 1)])
        default: return AnyShapeStyle(bar)
        }
    }

    /// Cor da barra por cima do vidro (ou a barra inteira, sem vidro).
    var bar: Color {
        switch self {
        case .vidro: return .black.opacity(0.12)
        case .claro: return .white.opacity(0.35)
        case .faisca: return Color(red: 1, green: 0.55, blue: 0.1).opacity(0.10)
        case .flutuante, .prateleira: return .clear
        case .vidroLiquido: return .white.opacity(0.08)
        case .grafite: return Color(red: 0.16, green: 0.17, blue: 0.19)
        case .neon: return Color(red: 0.05, green: 0.04, blue: 0.11)
        case .papel: return Color(red: 0.96, green: 0.93, blue: 0.87)
        case .canarinho: return Color(red: 1, green: 0.84, blue: 0.0)
        case .natal: return Color(red: 0.07, green: 0.29, blue: 0.19)
        case .halloween: return Color(red: 0.17, green: 0.06, blue: 0.25)
        case .meiaNoite: return Color(red: 0.05, green: 0.06, blue: 0.16)
        case .cristal: return .white.opacity(0.3)
        case .foguete: return Color(red: 0.1, green: 0.04, blue: 0.03)
        case .noiteDeNeve: return Color(red: 0.06, green: 0.11, blue: 0.23)
        case .bengala: return Color(red: 1, green: 0.98, blue: 0.98)
        case .noiteAssombrada: return Color(red: 0.04, green: 0.1, blue: 0.11)
        case .doces: return Color(red: 1, green: 0.73, blue: 0.12)
        case .juizoFinal: return Color(red: 0.18, green: 0.2, blue: 0.22)
        case .armadura: return Color(red: 0.59, green: 0.07, blue: 0.07)
        case .mutante: return Color(red: 0.06, green: 0.16, blue: 0.42)
        case .galaxia: return Color(red: 0.01, green: 0.01, blue: 0.04)
        case .ladoSombrio: return Color(red: 0.06, green: 0.01, blue: 0.01)
        case .magiaEscarlate: return Color(red: 0.31, green: 0.05, blue: 0.07)
        case .magiaEsmeralda: return Color(red: 0.04, green: 0.18, blue: 0.11)
        case .magiaSafira: return Color(red: 0.06, green: 0.11, blue: 0.28)
        case .magiaAmbar: return Color(red: 0.9, green: 0.7, blue: 0.13)
        }
    }

    var stroke: Color {
        switch self {
        case .vidro, .grafite: return .white.opacity(0.14)
        case .claro: return .white.opacity(0.7)
        case .faisca: return Color(red: 1, green: 0.62, blue: 0.16).opacity(0.65)
        case .flutuante, .prateleira: return .clear
        case .vidroLiquido: return .white.opacity(0.7)
        case .neon: return Color(red: 1, green: 0.2, blue: 0.85)
        case .papel: return Color(red: 0.55, green: 0.45, blue: 0.33).opacity(0.35)
        case .canarinho: return Color(red: 0, green: 0.61, blue: 0.23)
        case .natal: return Color(red: 0.89, green: 0.73, blue: 0.29)
        case .halloween: return Color(red: 1, green: 0.54, blue: 0.12)
        case .meiaNoite: return Color(red: 0.55, green: 0.63, blue: 1).opacity(0.45)
        case .cristal: return .white.opacity(0.95)
        case .foguete: return Color(red: 1, green: 0.35, blue: 0.12)
        case .noiteDeNeve: return Color(red: 0.87, green: 0.94, blue: 1)
        case .bengala: return Color(red: 0.84, green: 0.13, blue: 0.17)
        case .noiteAssombrada: return Color(red: 0.49, green: 1, blue: 0.69)
        case .doces: return Color(red: 0.65, green: 0.29, blue: 0)
        case .juizoFinal: return Color(red: 0.12, green: 0.42, blue: 0.23)
        case .armadura: return Color(red: 0.94, green: 0.76, blue: 0.29)
        case .mutante: return Color(red: 1, green: 0.8, blue: 0)
        case .galaxia: return Color(red: 0.5, green: 0.83, blue: 1)
        case .ladoSombrio: return Color(red: 1, green: 0.16, blue: 0.16)
        case .magiaEscarlate: return Color(red: 0.85, green: 0.68, blue: 0.24)
        case .magiaEsmeralda: return Color(red: 0.79, green: 0.82, blue: 0.85)
        case .magiaSafira: return Color(red: 0.75, green: 0.54, blue: 0.29)
        case .magiaAmbar: return Color(red: 0.11, green: 0.11, blue: 0.12)
        }
    }

    /// Brilho em volta da barra (Neon e Faísca).
    var glow: Color? {
        switch self {
        case .neon: return Color(red: 1, green: 0.2, blue: 0.85).opacity(0.55)
        case .faisca: return Color(red: 1, green: 0.55, blue: 0.1).opacity(0.35)
        case .halloween: return Color(red: 1, green: 0.54, blue: 0.12).opacity(0.4)
        case .natal: return Color(red: 1, green: 0.84, blue: 0.42).opacity(0.25)
        case .foguete: return Color(red: 1, green: 0.35, blue: 0.12).opacity(0.45)
        case .noiteAssombrada: return Color(red: 0.49, green: 1, blue: 0.69).opacity(0.35)
        case .noiteDeNeve: return Color.white.opacity(0.2)
        case .meiaNoite: return Color(red: 0.55, green: 0.63, blue: 1).opacity(0.25)
        case .juizoFinal: return Color(red: 0.18, green: 0.82, blue: 0.42).opacity(0.4)
        case .armadura: return Color(red: 0.94, green: 0.76, blue: 0.29).opacity(0.3)
        case .mutante: return Color(red: 1, green: 0.8, blue: 0).opacity(0.3)
        case .galaxia: return Color(red: 0.31, green: 0.71, blue: 1).opacity(0.55)
        case .ladoSombrio: return Color(red: 1, green: 0.16, blue: 0.16).opacity(0.55)
        case .magiaEscarlate: return Color(red: 0.85, green: 0.68, blue: 0.24).opacity(0.3)
        case .magiaEsmeralda: return Color(red: 0.79, green: 0.82, blue: 0.85).opacity(0.25)
        case .magiaSafira: return Color(red: 0.75, green: 0.54, blue: 0.29).opacity(0.3)
        default: return nil
        }
    }

    /// Fundo das placas dos widgets.
    var tile: Color {
        switch self {
        case .claro: return .white.opacity(0.55)
        case .flutuante: return Color(red: 0.08, green: 0.08, blue: 0.09).opacity(0.5)
        case .prateleira, .vidroLiquido: return .white.opacity(0.18)
        case .papel: return .white.opacity(0.6)
        case .canarinho: return Color(red: 0, green: 0.61, blue: 0.23).opacity(0.14)
        case .neon: return Color(red: 0.2, green: 0.9, blue: 1).opacity(0.10)
        case .halloween: return Color(red: 1, green: 0.54, blue: 0.12).opacity(0.13)
        case .cristal: return .white.opacity(0.45)
        case .bengala: return .white.opacity(0.8)
        case .doces: return .white.opacity(0.42)
        case .foguete: return Color(red: 1, green: 0.47, blue: 0.16).opacity(0.1)
        case .noiteAssombrada: return Color(red: 0.49, green: 1, blue: 0.69).opacity(0.1)
        case .juizoFinal: return Color(red: 0.18, green: 0.82, blue: 0.42).opacity(0.1)
        case .armadura: return Color(red: 1, green: 0.84, blue: 0.47).opacity(0.14)
        case .mutante: return Color(red: 1, green: 0.8, blue: 0).opacity(0.12)
        case .galaxia: return Color(red: 0.5, green: 0.83, blue: 1).opacity(0.1)
        case .ladoSombrio: return Color(red: 1, green: 0.16, blue: 0.16).opacity(0.1)
        case .magiaEscarlate, .magiaSafira: return Color(red: 0.85, green: 0.68, blue: 0.24).opacity(0.12)
        case .magiaAmbar: return .black.opacity(0.1)
        default: return .white.opacity(0.10)
        }
    }

    var accent: Color {
        switch self {
        case .neon: return Color(red: 0.2, green: 0.95, blue: 1)
        case .canarinho: return Color(red: 0, green: 0.47, blue: 0.85)
        case .papel: return Color(red: 0.85, green: 0.42, blue: 0.12)
        case .natal: return Color(red: 1, green: 0.84, blue: 0.42)
        case .meiaNoite: return Color(red: 0.6, green: 0.67, blue: 1)
        case .cristal: return Color(red: 0.18, green: 0.55, blue: 1)
        case .foguete: return Color(red: 1, green: 0.69, blue: 0.13)
        case .noiteDeNeve: return Color(red: 0.62, green: 0.83, blue: 1)
        case .bengala: return Color(red: 0.84, green: 0.13, blue: 0.17)
        case .noiteAssombrada: return Color(red: 0.49, green: 1, blue: 0.69)
        case .doces: return Color(red: 1, green: 0.45, blue: 0.09)
        case .juizoFinal: return Color(red: 0.18, green: 0.82, blue: 0.42)
        case .armadura: return Color(red: 1, green: 0.84, blue: 0.42)
        case .mutante: return Color(red: 1, green: 0.8, blue: 0)
        case .galaxia: return Color(red: 0.5, green: 0.83, blue: 1)
        case .ladoSombrio: return Color(red: 1, green: 0.16, blue: 0.16)
        case .magiaEscarlate: return Color(red: 0.95, green: 0.79, blue: 0.3)
        case .magiaEsmeralda: return Color(red: 0.84, green: 0.87, blue: 0.89)
        case .magiaSafira: return Color(red: 0.88, green: 0.66, blue: 0.41)
        case .magiaAmbar: return Color(red: 0.11, green: 0.11, blue: 0.12)
        default: return Color(red: 1, green: 0.62, blue: 0.16)
        }
    }
}

// MARK: Widgets

enum DockWidget: String, CaseIterable, Identifiable {
    case claude, relogio, analogico, clima, agenda, lembretes, tarefas, nota, sistema, bateria, foco, agua, github, contagotas, transferencia, emojis, midia, conversor
    case temporizador, contagem, rede, captura, favoritos, colecao, airdrop, prateleira, teclado, ventoinhas
    case codex, opencode, cronometro, mundial, progresso, layout, contribuicoes, atalhos
    case espaco, espacoGrande = "espaco-grande"
    case downloads, lixeira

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
        case .lembretes: return tr("Lembretes")
        case .tarefas: return tr("Tarefas")
        case .nota: return tr("Nota")
        case .github: return tr("GitHub")
        case .contagotas: return tr("Conta-gotas")
        case .transferencia: return tr("Área de transferência")
        case .emojis: return tr("Emojis")
        case .midia: return tr("Música")
        case .conversor: return tr("Conversor")
        case .temporizador: return tr("Temporizador")
        case .contagem: return tr("Contagem regressiva")
        case .rede: return tr("Rede")
        case .captura: return tr("Captura de tela")
        case .favoritos: return tr("Favoritos")
        case .colecao: return tr("Coleção de apps")
        case .airdrop: return tr("AirDrop")
        case .prateleira: return tr("Prateleira")
        case .teclado: return tr("Travar o teclado")
        case .ventoinhas: return tr("Ventoinhas")
        case .codex: return tr("Uso do Codex")
        case .opencode: return tr("Uso do OpenCode")
        case .cronometro: return tr("Cronômetro")
        case .mundial: return tr("Relógio mundial")
        case .progresso: return tr("Progresso do tempo")
        case .layout: return tr("Layout do teclado")
        case .contribuicoes: return tr("Contribuições no GitHub")
        case .atalhos: return tr("Atalhos")
        case .espaco: return tr("Espaço pequeno")
        case .espacoGrande: return tr("Espaço grande")
        }
    }

    var wide: Bool { self == .relogio || self == .clima || self == .midia || self == .mundial || self == .contribuicoes }
}

struct DockTask: Codable, Equatable, Identifiable {
    var id = UUID().uuidString
    var text: String
    var done = false
}

struct DockReminder: Codable, Equatable, Identifiable {
    var id = UUID().uuidString
    var text: String
    var at: Date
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
    /// Widgets só da estação em uso (nil: os da Dock). Quem guarda é a estação (onStation).
    @Published var stationWidgets: [DockWidget]? = nil { didSet { onStation(stationWidgets) } }
    var onStation: ([DockWidget]?) -> Void = { _ in }
    /// Os widgets que aparecem agora: os da estação, se ela tiver, senão os da Dock.
    var shownWidgets: [DockWidget] { stationWidgets ?? widgets }
    @Published var city: DockCity? { didSet { defaults.set(try? JSONEncoder().encode(city), forKey: "dockCity") } }
    @Published private(set) var water = 0
    @Published var focusEnd: Date? { didSet { defaults.set(focusEnd, forKey: "dockFocusEnd") } }
    @Published var focusMinutes: Int { didSet { defaults.set(focusMinutes, forKey: "dockFocusMinutes") } }
    /// Pomodoro: quantos focos já fechou nesta rodada (nil: foco avulso).
    @Published var pomodoro: Int? { didSet { defaults.set(pomodoro, forKey: "dockPomodoro") } }
    /// O bloco que está correndo é uma pausa do Pomodoro.
    @Published var focusPause: Bool { didSet { defaults.set(focusPause, forKey: "dockFocusPause") } }
    @Published var note: String { didSet { defaults.set(note, forKey: "dockNote") } }
    @Published var tasks: [DockTask] { didSet { store(tasks, "dockTasks") } }
    @Published var reminders: [DockReminder] { didSet { store(reminders, "dockReminders") } }
    @Published var colors: [String] { didSet { defaults.set(colors, forKey: "dockColors") } }
    @Published var iconPack: String? { didSet { defaults.set(iconPack, forKey: "dockIconPack") } }
    @Published var seasonal: Bool { didSet { defaults.set(seasonal, forKey: "dockSeasonal") } }
    /// A estação troca sozinha com o Foco do macOS (pede Acesso Total ao Disco).
    @Published var followFocus: Bool { didSet { defaults.set(followFocus, forKey: "dockFollowFocus") } }
    /// Miniaturas das janelas ao parar o mouse num app aberto (pede Gravação de Tela).
    @Published var previews: Bool { didSet { defaults.set(previews, forKey: "dockPreviews") } }
    /// Bandeja ao arrastar arquivos (vão para a Prateleira).
    @Published var dropZone: Bool { didSet { defaults.set(dropZone, forKey: "dockDropZone") } }
    /// Mascote que anda em cima da barra (nil: nenhum), pelagem, tamanho e o que ele segue.
    @Published var pet: String? { didSet { defaults.set(pet, forKey: "dockPet") } }
    @Published var petCoat: Int { didSet { defaults.set(petCoat, forKey: "dockPetCoat") } }
    @Published var petSize: Double { didSet { defaults.set(petSize, forKey: "dockPetSize") } }
    /// Passeia só num cantinho da barra, perto de onde mora.
    @Published var petNear: Bool { didSet { defaults.set(petNear, forKey: "dockPetNear") } }
    /// Mostra a medida (processador ou memória) em cima do bicho.
    @Published var petReading: Bool { didSet { defaults.set(petReading, forKey: "dockPetReading") } }
    /// Com a Dock escondida, o mascote continua na beirada da tela.
    @Published var petStays: Bool { didSet { defaults.set(petStays, forKey: "dockPetStays") } }
    @Published var petMemory: Bool { didSet { defaults.set(petMemory, forKey: "dockPetMemory") } }
    /// Widgets empilhados num lugar só (a roda do mouse troca o da vez).
    @Published var stacks: [[DockWidget]] { didSet { defaults.set(stacks.map { $0.map(\.rawValue) }, forKey: "dockStacks") } }
    @Published var timerEnd: Date? { didSet { defaults.set(timerEnd, forKey: "dockTimerEnd") } }
    @Published var timerMinutes: Int { didSet { defaults.set(timerMinutes, forKey: "dockTimerMinutes") } }
    @Published var countdown: DockCountdown? { didSet { store(countdown, "dockCountdown") } }
    @Published var bookmarks: [DockBookmark] { didSet { store(bookmarks, "dockBookmarks") } }
    /// Caminhos dos apps da coleção.
    @Published var collection: [String] { didSet { defaults.set(collection, forKey: "dockCollection") } }
    /// Arquivos guardados na prateleira (só os caminhos; os arquivos não saem do lugar).
    @Published var shelf: [String] { didSet { defaults.set(shelf, forKey: "dockShelf") } }
    /// Estilo de cada widget (bateria → "estado", nota → "rosa"…).
    @Published var styles: [String: String] { didSet { defaults.set(styles, forKey: "dockWidgetStyles") } }
    /// Meta de tokens do Claude por dia (0: sem meta), para o estilo "Tokens do dia".
    @Published var claudeBudget: Int { didSet { defaults.set(claudeBudget, forKey: "dockClaudeBudget") } }
    /// Animação ao abrir um app: pular, pulsar, tremer ou nada.
    @Published var launch: String { didSet { defaults.set(launch, forKey: "dockLaunch") } }
    /// Ajustes por cima do tema: cantos, cor da barra (vidro tingido) e contorno. Vazio: o do tema.
    @Published var corners: String { didSet { defaults.set(corners, forKey: "dockCorners") } }
    @Published var barTint: String { didSet { defaults.set(barTint, forKey: "dockBarTint") } }
    @Published var outline: String { didSet { defaults.set(outline, forKey: "dockOutline") } }
    /// Opacidade da barra (1: a do tema), brilho em volta ("sem", "forte") e reflexos dos ícones ("sim", "nao").
    @Published var barOpacity: Double { didSet { defaults.set(barOpacity, forKey: "dockBarOpacity") } }
    @Published var glow: String { didSet { defaults.set(glow, forKey: "dockGlow") } }
    @Published var reflect: String { didSet { defaults.set(reflect, forKey: "dockReflect") } }
    /// Cor da marca de app aberto: a do tema ou a da estação em uso ("estacao").
    @Published var indColor: String { didSet { defaults.set(indColor, forKey: "dockIndColor") } }
    /// Ao passar o mouse: "" segue a Dock do macOS; "ampliar", "crescer" ou "nada".
    @Published var hover: String { didSet { defaults.set(hover, forKey: "dockHover") } }
    /// Com ocultação ligada: some só quando uma janela encosta na barra.
    @Published var smartHide: Bool { didSet { defaults.set(smartHide, forKey: "dockSmartHide") } }
    /// Uma Dock em cada monitor (a principal fica no primeiro).
    @Published var allScreens: Bool { didSet { defaults.set(allScreens, forKey: "dockAllScreens") } }
    /// Estilo dos ícones e das placas dos widgets: "", "placas", "mono" ou "faisca".
    @Published var iconStyle: String { didSet { defaults.set(iconStyle, forKey: "dockIconStyle") } }
    /// Quanto a Dock espera, com o mouse fora, para sumir (0 = na hora).
    @Published var hideDelay: Double { didSet { defaults.set(hideDelay, forKey: "dockHideDelay") } }
    /// Apps abertos: só os que têm janela na Mesa da frente.
    @Published var spaceApps: Bool { didSet { defaults.set(spaceApps, forKey: "dockSpaceApps") } }
    /// Fora da tomada, os enfeites param (DockPower).
    @Published var batterySaver: Bool { didSet { defaults.set(batterySaver, forKey: DockPower.key); DockPower.shared.refresh() } }
    /// Com "Em todos os monitores": "" esconde em todos, "principal" ou "outros".
    @Published var hideOn: String { didSet { defaults.set(hideOn, forKey: "dockHideOn") } }
    /// Tamanho dos ícones: 0 segue a Dock do macOS; senão de 32 a 96 pontos.
    @Published var size: Double { didSet { defaults.set(size, forKey: "dockSize") } }
    /// Marca de app aberto: ponto ou linha.
    @Published var indicator: String { didSet { defaults.set(indicator, forKey: "dockIndicator") } }
    let waterGoal = 8

    private let defaults = UserDefaults.standard

    init() {
        theme = DockTheme(rawValue: defaults.string(forKey: "dockTheme") ?? "") ?? .vidro
        let saved = defaults.stringArray(forKey: "dockWidgets")?.compactMap(DockWidget.init(rawValue:))
        widgets = saved ?? [.claude, .relogio, .clima, .sistema, .downloads, .lixeira]
        city = (defaults.data(forKey: "dockCity")).flatMap { try? JSONDecoder().decode(DockCity.self, from: $0) }
        focusEnd = (defaults.object(forKey: "dockFocusEnd") as? Date).flatMap { $0 > Date() ? $0 : nil }
        focusMinutes = defaults.object(forKey: "dockFocusMinutes") as? Int ?? 25
        pomodoro = defaults.object(forKey: "dockPomodoro") as? Int
        focusPause = defaults.bool(forKey: "dockFocusPause")
        water = defaults.string(forKey: "dockWaterDay") == Self.today ? defaults.integer(forKey: "dockWater") : 0
        note = defaults.string(forKey: "dockNote") ?? ""
        tasks = Self.load("dockTasks") ?? []
        reminders = (Self.load("dockReminders") ?? []).filter { $0.at > Date().addingTimeInterval(-3600) }
        colors = defaults.stringArray(forKey: "dockColors") ?? []
        iconPack = defaults.string(forKey: "dockIconPack")
        seasonal = defaults.bool(forKey: "dockSeasonal")
        followFocus = defaults.bool(forKey: "dockFollowFocus")
        previews = defaults.bool(forKey: "dockPreviews")
        dropZone = defaults.object(forKey: "dockDropZone") as? Bool ?? true
        pet = defaults.string(forKey: "dockPet").flatMap { id in dockPetTable.contains { $0.id == id } ? id : nil }
        petCoat = defaults.integer(forKey: "dockPetCoat")
        petSize = defaults.object(forKey: "dockPetSize") as? Double ?? (defaults.bool(forKey: "dockPetBig") ? 1.35 : 1)
        petNear = defaults.bool(forKey: "dockPetNear")
        petReading = defaults.bool(forKey: "dockPetReading")
        petStays = defaults.object(forKey: "dockPetStays") as? Bool ?? true
        petMemory = defaults.bool(forKey: "dockPetMemory")
        stacks = ((defaults.array(forKey: "dockStacks") as? [[String]]) ?? []).map { $0.compactMap(DockWidget.init(rawValue:)) }.filter { $0.count > 1 }
        timerEnd = (defaults.object(forKey: "dockTimerEnd") as? Date).flatMap { $0 > Date() ? $0 : nil }
        timerMinutes = defaults.object(forKey: "dockTimerMinutes") as? Int ?? 5
        countdown = Self.load("dockCountdown")
        styles = defaults.dictionary(forKey: "dockWidgetStyles") as? [String: String] ?? [:]
        claudeBudget = defaults.integer(forKey: "dockClaudeBudget")
        launch = defaults.string(forKey: "dockLaunch") ?? "pular"
        corners = defaults.string(forKey: "dockCorners") ?? ""
        barTint = defaults.string(forKey: "dockBarTint") ?? ""
        outline = defaults.string(forKey: "dockOutline") ?? ""
        barOpacity = defaults.object(forKey: "dockBarOpacity") as? Double ?? 1
        glow = defaults.string(forKey: "dockGlow") ?? ""
        reflect = defaults.string(forKey: "dockReflect") ?? ""
        indColor = defaults.string(forKey: "dockIndColor") ?? ""
        hover = defaults.string(forKey: "dockHover") ?? ""
        smartHide = defaults.bool(forKey: "dockSmartHide")
        allScreens = defaults.bool(forKey: "dockAllScreens")
        batterySaver = defaults.object(forKey: DockPower.key) as? Bool ?? true
        spaceApps = defaults.bool(forKey: "dockSpaceApps")
        hideDelay = defaults.object(forKey: "dockHideDelay") as? Double ?? 0
        iconStyle = defaults.string(forKey: "dockIconStyle") ?? ""
        hideOn = defaults.string(forKey: "dockHideOn") ?? ""
        size = defaults.object(forKey: "dockSize") as? Double ?? 0
        indicator = defaults.string(forKey: "dockIndicator") ?? "ponto"
        bookmarks = Self.load("dockBookmarks") ?? []
        collection = defaults.stringArray(forKey: "dockCollection") ?? []
        shelf = (defaults.stringArray(forKey: "dockShelf") ?? []).filter { FileManager.default.fileExists(atPath: $0) }
    }

    /// Os lugares da Dock: um widget sozinho ou uma pilha, na ordem da lista.
    func slots(vertical: Bool) -> [[DockWidget]] {
        let shown = shownWidgets.filter { !vertical || !$0.wide }
        var out: [[DockWidget]] = []
        var used = Set<DockWidget>()
        for w in shown where !used.contains(w) {
            let group = stacks.first { $0.contains(w) }?.filter(shown.contains) ?? [w]
            used.formUnion(group)
            out.append(group.isEmpty ? [w] : group)
        }
        return out
    }

    /// Junta o lugar com o seguinte numa pilha só.
    func stack(_ slot: [DockWidget], with next: [DockWidget]) {
        stacks.removeAll { !Set($0).isDisjoint(with: slot + next) }
        stacks.append(slot + next)
    }

    func unstack(_ slot: [DockWidget]) {
        stacks.removeAll { !Set($0).isDisjoint(with: slot) }
    }

    private func store<T: Encodable>(_ value: T, _ key: String) {
        defaults.set(try? JSONEncoder().encode(value), forKey: key)
    }

    private static func load<T: Decodable>(_ key: String) -> T? {
        UserDefaults.standard.data(forKey: key).flatMap { try? JSONDecoder().decode(T.self, from: $0) }
    }

    private static var today: String {
        let c = Calendar.current.dateComponents([.year, .month, .day], from: Date())
        return "\(c.year ?? 0)-\(c.month ?? 0)-\(c.day ?? 0)"
    }

    func toggle(_ w: DockWidget) {
        var list = shownWidgets
        if let i = list.firstIndex(of: w) {
            list.remove(at: i)
            stacks = stacks.map { $0.filter { $0 != w } }.filter { $0.count > 1 }
        } else {
            // Volta para a ordem da lista, para os widgets não ficarem soltos.
            let order = DockWidget.allCases
            list.append(w)
            list.sort { order.firstIndex(of: $0)! < order.firstIndex(of: $1)! }
        }
        if stationWidgets != nil { stationWidgets = list } else { widgets = list }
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

struct DockPR: Equatable {
    var title: String
    var repo: String
    var url: URL
    var review: Bool
}

struct DockEvent: Equatable {
    var title: String
    var start: Date
    var allDay: Bool
}

struct DockNowPlaying: Equatable {
    var title: String
    var artist: String
    var playing: Bool
    var app: String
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
    @Published private(set) var prs: [DockPR] = []
    @Published private(set) var githubProblem: String?
    @Published private(set) var nowPlaying: DockNowPlaying?
    /// Bytes por segundo recebidos e enviados.
    @Published private(set) var net: DockNet?
    /// As últimas 30 medidas da rede, para o gráfico.
    @Published private(set) var netHistory: [DockNet] = []
    /// Rotações por minuto de cada ventoinha (vazio: o Mac não tem, ou não deixou ler).
    @Published private(set) var fans: [Int]?
    /// Calendário de contribuições do GitHub (o gráfico verde do perfil).
    @Published private(set) var contrib: DockContrib?
    /// Fonte de entrada (layout do teclado) em uso.
    @Published private(set) var inputSource: DockInputSource?
    private var inputObserver: NSObjectProtocol?
    var lastNet: (rx: UInt64, tx: UInt64, at: Date)?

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
    private var mediaObservers: [NSObjectProtocol] = []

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
        // A música chega por aviso do próprio player (Música e Spotify), sem
        // perguntar de tempos em tempos.
        if want.contains(.midia), mediaObservers.isEmpty {
            for (name, app) in [("com.apple.Music.playerInfo", "com.apple.Music"), ("com.spotify.client.PlaybackStateChanged", "com.spotify.client")] {
                mediaObservers.append(DistributedNotificationCenter.default().addObserver(forName: .init(name), object: nil, queue: .main) { [weak self] n in
                    let info = n.userInfo ?? [:]
                    let state = info["Player State"] as? String ?? ""
                    let title = info["Name"] as? String ?? ""
                    let artist = info["Artist"] as? String ?? ""
                    MainActor.assumeIsolated { self?.mediaChanged(app: app, state: state, title: title, artist: artist) }
                })
            }
        } else if !want.contains(.midia), !mediaObservers.isEmpty {
            for o in mediaObservers { DistributedNotificationCenter.default().removeObserver(o) }
            mediaObservers = []
            nowPlaying = nil
        }
        if !want.contains(.layout), let o = inputObserver { DistributedNotificationCenter.default().removeObserver(o); inputObserver = nil; inputSource = nil }
        if !want.contains(.rede) || !visible { lastNet = nil }
        guard visible else { return }
        if want.contains(.sistema) { every(.sistema, 5) { $0.measureSystem() } }
        if want.contains(.rede) { every(.rede, 5) { $0.measureNet() } }
        if want.contains(.ventoinhas) { every(.ventoinhas, 10) { $0.measureFans() } }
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
        if want.contains(.github) { every(.github, 600) { $0.loadGithub() } }
        if want.contains(.contribuicoes) { every(.contribuicoes, 1800) { $0.loadContrib() } }
        // O layout chega pelo aviso do próprio sistema quando muda.
        if want.contains(.layout), inputObserver == nil {
            inputSource = dockInputSource()
            inputObserver = DistributedNotificationCenter.default().addObserver(forName: .init("com.apple.Carbon.TISNotifySelectedKeyboardInputSourceChanged"), object: nil, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated { self?.inputSource = dockInputSource() }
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

    private func mediaChanged(app: String, state: String, title: String, artist: String) {
        if state == "Stopped" || title.isEmpty {
            if nowPlaying?.app == app { nowPlaying = nil }
            return
        }
        nowPlaying = DockNowPlaying(title: title, artist: artist, playing: state == "Playing", app: app)
    }

    /// Tocar, pausar e pular no player da vez (o último que avisou; senão o
    /// Spotify, se estiver aberto; senão o Música). Pede a permissão de
    /// automação na primeira vez.
    func setNet(_ value: DockNet?) {
        net = value
        if let value { netHistory = Array((netHistory + [value]).suffix(30)) }
    }
    func setFans(_ value: [Int]) { fans = value }

    func mediaCommand(_ command: String) {
        let running = Set(NSWorkspace.shared.runningApplications.compactMap(\.bundleIdentifier))
        let app = nowPlaying?.app ?? (running.contains("com.spotify.client") ? "com.spotify.client" : "com.apple.Music")
        if command == "playpause", var n = nowPlaying { n.playing.toggle(); nowPlaying = n }
        NSAppleScript(source: "tell application id \"\(app)\" to \(command)")?.executeAndReturnError(nil)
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

    /// Seus PRs abertos e os que esperam sua revisão, pelo `gh` já logado: o
    /// pedido sai do `gh`, com a conta dele, e nada passa pela Oficina.
    func loadGithub() {
        Task.detached { [weak self] in
            let mine = Self.gh(["api", "-X", "GET", "search/issues", "-f", "q=is:open is:pr author:@me archived:false", "-f", "per_page=20"])
            let review = Self.gh(["api", "-X", "GET", "search/issues", "-f", "q=is:open is:pr review-requested:@me archived:false", "-f", "per_page=20"])
            await MainActor.run {
                guard let self else { return }
                guard let mine, let review else {
                    self.prs = []
                    self.githubProblem = tr("Instale o GitHub CLI e entre com gh auth login")
                    return
                }
                self.githubProblem = nil
                self.prs = Self.parsePRs(review, review: true) + Self.parsePRs(mine, review: false)
            }
        }
    }

    func loadContrib() {
        Task.detached { [weak self] in
            let data = Self.gh(["api", "graphql", "-f", "query={viewer{contributionsCollection{contributionCalendar{totalContributions weeks{contributionDays{contributionCount date}}}}}}"])
            let parsed = data.flatMap(DockContrib.parse)
            await MainActor.run { self?.contrib = parsed }
        }
    }

    nonisolated private static func gh(_ args: [String]) -> Data? {
        let p = Process()
        p.executableURL = URL(fileURLWithPath: "/usr/bin/env")
        p.arguments = ["gh"] + args
        var env = ProcessInfo.processInfo.environment
        env["PATH"] = "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:" + (env["PATH"] ?? "")
        p.environment = env
        let out = Pipe()
        p.standardOutput = out
        p.standardError = Pipe()
        guard (try? p.run()) != nil else { return nil }
        let data = out.fileHandleForReading.readDataToEndOfFile()
        p.waitUntilExit()
        return p.terminationStatus == 0 ? data : nil
    }

    private static func parsePRs(_ data: Data, review: Bool) -> [DockPR] {
        guard let j = try? JSONSerialization.jsonObject(with: data) as? [String: Any], let items = j["items"] as? [[String: Any]] else { return [] }
        return items.compactMap { i in
            guard let title = i["title"] as? String, let link = i["html_url"] as? String, let url = URL(string: link) else { return nil }
            let repo = (i["repository_url"] as? String)?.split(separator: "/").suffix(2).joined(separator: "/") ?? ""
            return DockPR(title: title, repo: repo, url: url, review: review)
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
    /// Largura em placas, para quem precisa de mais que a dupla (a música).
    var span: CGFloat?
    var badge: Int = 0
    @ViewBuilder var content: Content
    @Environment(\.dockIconStyle) private var style
    /// O tema escreve em branco (barra escura).
    private var lightInk: Bool { theme.ink == .white }

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: size * 0.24, style: .continuous)
        content
            .saturation(style == "mono" || style == "faisca" ? 0 : 1)
            .brightness(style == "faisca" ? 0.25 : 0)
            .frame(width: size * (span ?? (wide ? 2.1 : 1)), height: size)
            .background {
                // As placas vestem o estilo dos ícones (como os pacotes do PrimoDock), sempre legíveis.
                switch style {
                // Placa sólida: branca nos temas claros, grafite nos escuros (o que é branco segue visível).
                case "placas": shape.fill(lightInk ? Color(white: 0.17) : .white).shadow(color: .black.opacity(0.25), radius: 1, y: 1)
                case "faisca": shape.fill(DockStyledIcon.tintGradient)
                default: shape.fill(theme.tile)
                }
            }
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
            .foregroundStyle(style == "faisca" ? .white : theme.ink)
    }
}

private struct DockIconStyleKey: EnvironmentKey { static let defaultValue = "" }
extension EnvironmentValues {
    /// Estilo dos ícones da Dock, para as placas dos widgets acompanharem.
    var dockIconStyle: String {
        get { self[DockIconStyleKey.self] }
        set { self[DockIconStyleKey.self] = newValue }
    }
}

/// Ícone de app no estilo escolhido: original, numa placa branca, em tons de
/// cinza ou tingido com a cor da Faísca.
struct DockStyledIcon: View {
    let image: NSImage
    let size: CGFloat
    let style: String

    static var tintGradient: LinearGradient {
        let c = FaiscaAvatar.bodyColor
        return LinearGradient(colors: [c.opacity(0.75), c, c.opacity(0.85)], startPoint: .topLeading, endPoint: .bottomTrailing)
    }

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: size * 0.23, style: .continuous)
        switch style {
        case "placas":
            Image(nsImage: image).resizable().interpolation(.high)
                .frame(width: size * 0.68, height: size * 0.68)
                .frame(width: size, height: size)
                .background(shape.fill(.white).shadow(color: .black.opacity(0.2), radius: 1, y: 1))
        case "mono":
            Image(nsImage: image).resizable().interpolation(.high)
                .frame(width: size, height: size)
                .saturation(0).contrast(1.15)
        case "faisca":
            ZStack {
                shape.fill(Self.tintGradient).padding(size * 0.07)
                Image(nsImage: image).resizable().interpolation(.high)
                    .saturation(0).contrast(1.25).blendMode(.luminosity)
            }
            .frame(width: size, height: size)
            .compositingGroup()
        default:
            Image(nsImage: image).resizable().interpolation(.high)
                .frame(width: size, height: size)
        }
    }
}

/// Anel de progresso com um texto no meio. Pequeno, fica só o número.
struct DockRing: View {
    let value: Double
    let color: Color
    let track: Color
    let label: String
    var caption: String?

    var body: some View {
        GeometryReader { g in
            let d = min(g.size.width, g.size.height)
            let line = max(2, d * 0.07)
            ZStack {
                Circle().stroke(track, lineWidth: line)
                Circle()
                    .trim(from: 0, to: min(max(value, 0), 1))
                    .stroke(color, style: StrokeStyle(lineWidth: line, lineCap: .round))
                    .rotationEffect(.degrees(-90))
                VStack(spacing: -1) {
                    Text(label).font(.system(size: max(6, d * 0.2), weight: .bold)).monospacedDigit().lineLimit(1).minimumScaleFactor(0.5)
                    if let caption, d >= 34 { Text(caption).font(.system(size: d * 0.13, weight: .semibold)).opacity(0.7) }
                }
                .padding(.horizontal, line)
            }
            .padding(d * 0.14)
            .frame(width: g.size.width, height: g.size.height)
        }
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

    var theme: DockTheme { store.theme(prefs) }
    var size: CGFloat { store.look.tile }

    var body: some View {
        let gap = dockGap(size)
        let stack = vertical ? AnyLayout(VStackLayout(spacing: gap)) : AnyLayout(HStackLayout(alignment: .bottom, spacing: gap))
        let slots = prefs.slots(vertical: vertical)
        stack {
            ForEach(Array(slots.enumerated()), id: \.element) { i, slot in
                Group {
                    if slot.count > 1 {
                        DockStackSlot(ids: slot, size: size, ink: theme.ink) { w in
                            AnyView(tile(w).help(help(w)).accessibilityLabel(help(w)))
                        }
                    } else {
                        tile(slot[0]).help(help(slot[0])).accessibilityLabel(help(slot[0]))
                    }
                }
                .contextMenu {
                    if slot.count == 1, !slot[0].styles.isEmpty {
                        let w = slot[0]
                        Picker(w == .nota ? tr("Cor") : tr("Estilo"), selection: Binding(get: { prefs.style(w) }, set: { prefs.styles[w.rawValue] = $0 })) {
                            ForEach(Array(w.styles.enumerated()), id: \.offset) { _, st in Text(st.name).tag(st.id) }
                        }
                        if w == .claude && prefs.style(.claude) == "tokens" {
                            Picker(tr("Meta por dia"), selection: $prefs.claudeBudget) {
                                Text(tr("Sem meta")).tag(0)
                                ForEach([1_000_000, 5_000_000, 20_000_000], id: \.self) { n in Text(dockTokens(UInt64(n))).tag(n) }
                            }
                        }
                    }
                    if slot.count > 1 {
                        Button(tr("Desfazer a pilha")) { prefs.unstack(slot) }
                    } else if i + 1 < slots.count {
                        Button(tr("Empilhar com o próximo")) { prefs.stack(slot, with: slots[i + 1]) }
                    }
                    Divider()
                    settingsMenu
                }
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
        case .lembretes: reminders
        case .tarefas: tasks
        case .nota: note
        case .github: github
        case .contagotas: picker
        case .transferencia: symbolTile("doc.on.clipboard") { store.openClipboard() }
        case .emojis: symbolTile("face.smiling") { NSApp.orderFrontCharacterPalette(nil) }
        case .midia: media
        case .conversor: symbolTile("arrow.left.arrow.right") { DockConverterPanel.shared.show() }
        case .temporizador: timerTile
        case .contagem: countdownTile
        case .rede: netTile
        case .captura: symbolTile("camera.viewfinder") { openScreenshot() }
        case .favoritos: symbolTile("star.fill", color: .yellow) { bookmarksMenu() }
        case .colecao: collectionTile
        case .airdrop: airdropTile
        case .prateleira: shelfTile
        case .teclado: keyLockTile
        case .ventoinhas: fansTile
        case .codex: codexTile
        case .opencode: opencodeTile
        case .cronometro: cronoTile
        case .mundial: zonesTile
        case .progresso: progressTile
        case .layout: layoutTile
        case .contribuicoes: contribTile
        case .espaco, .espacoGrande:
            Color.clear.frame(width: vertical ? size : size * (w == .espaco ? 0.4 : 1), height: vertical ? size * (w == .espaco ? 0.4 : 1) : size)
        case .atalhos: symbolTile("square.2.layers.3d.top.filled", color: Color(red: 0.36, green: 0.36, blue: 0.95)) { shortcutsMenu() }
        }
    }

    private var media: some View {
        let now = feeds.nowPlaying
        let feeds = self.feeds
        func control(_ cmd: String) -> () -> Void { { feeds.mediaCommand(cmd) } }
        return WidgetTile(theme: theme, size: size, wide: true, span: now == nil ? 2.1 : 3.2) {
            HStack(spacing: size * 0.08) {
                if let now {
                    if let icon = NSWorkspace.shared.urlForApplication(withBundleIdentifier: now.app).map({ NSWorkspace.shared.icon(forFile: $0.path) }) {
                        Image(nsImage: icon).resizable().frame(width: size * 0.56, height: size * 0.56)
                    }
                    VStack(alignment: .leading, spacing: 1) {
                        Text(now.title).font(.system(size: max(9, size * 0.2), weight: .semibold)).lineLimit(1)
                        if roomy, !now.artist.isEmpty {
                            Text(now.artist).font(.system(size: max(8, size * 0.17))).opacity(0.7).lineLimit(1)
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    button(control("playpause")) {
                        Image(systemName: now.playing ? "pause.fill" : "play.fill").font(.system(size: size * 0.3)).frame(width: size * 0.42, height: size * 0.6).contentShape(Rectangle())
                    }
                } else {
                    ForEach([("previous track", "backward.fill"), ("playpause", "playpause.fill"), ("next track", "forward.fill")], id: \.0) { cmd, symbol in
                        button(control(cmd)) {
                            Image(systemName: symbol).font(.system(size: size * 0.3)).frame(maxWidth: .infinity, maxHeight: .infinity).contentShape(Rectangle())
                        }
                    }
                }
            }
            .padding(.horizontal, size * 0.14)
        }
    }

    func symbolTile(_ symbol: String, badge: Int = 0, color: Color? = nil, _ action: @escaping () -> Void) -> some View {
        button(action) {
            WidgetTile(theme: theme, size: size, badge: badge) {
                Image(systemName: symbol)
                    .font(.system(size: size * 0.42, weight: .medium))
                    .foregroundStyle(color ?? theme.ink)
            }
        }
    }

    private var pendingReminders: [DockReminder] { prefs.reminders.filter { $0.at > Date() }.sorted { $0.at < $1.at } }

    @ViewBuilder private var reminders: some View {
        let list = pendingReminders
        switch prefs.style(.lembretes, vertical: vertical) {
        case "proximo":
            button(remindersMenu) {
                WidgetTile(theme: theme, size: size, wide: true) {
                    DockEventText(when: list.first.map { dockWhen($0.at) } ?? tr("Lembretes"), title: list.first?.text ?? tr("Nada pendente"),
                                  extra: list.count > 1 ? tr("mais %@", "\(list.count - 1)") : nil, accent: theme.accent, size: size)
                        .padding(.horizontal, size * 0.16)
                }
            }
        case "contagem":
            button(remindersMenu) {
                WidgetTile(theme: theme, size: size) {
                    VStack(spacing: 1) {
                        Text("\(list.count)").font(.system(size: size * 0.32, weight: .bold)).monospacedDigit()
                        if roomy { Text(list.count == 1 ? tr("lembrete") : tr("lembretes")).font(.system(size: size * 0.13, weight: .semibold)).opacity(0.6) }
                    }
                }
            }
        default:
            symbolTile("bell.fill", badge: list.count, remindersMenu)
        }
    }

    private var tasks: some View {
        symbolTile("checklist", badge: prefs.tasks.filter { !$0.done }.count, tasksMenu)
    }

    private var note: some View {
        button(editNote) {
            WidgetTile(theme: theme, size: size) {
                ZStack(alignment: .topLeading) {
                    RoundedRectangle(cornerRadius: size * 0.14, style: .continuous)
                        .fill(dockNoteColors(prefs.style(.nota)).0)
                    VStack(alignment: .leading, spacing: 2) {
                        ForEach(0..<3, id: \.self) { i in
                            Capsule().fill(Color.black.opacity(0.22)).frame(width: size * (i == 2 ? 0.3 : 0.48), height: 2)
                        }
                    }
                    .padding(size * 0.14)
                }
                .padding(size * 0.14)
            }
        }
    }

    private var github: some View {
        let reviews = feeds.prs.filter(\.review).count
        return button(githubMenu) {
            WidgetTile(theme: theme, size: size, badge: reviews > 0 ? reviews : feeds.prs.count) {
                Image(systemName: "arrow.triangle.pull")
                    .font(.system(size: size * 0.4, weight: .semibold))
                    .foregroundStyle(reviews > 0 ? Color.orange : theme.ink)
            }
        }
    }

    private var picker: some View {
        let last = prefs.colors.first.map(colorFromHex)
        return button(pickColor) {
            WidgetTile(theme: theme, size: size) {
                ZStack(alignment: .bottomTrailing) {
                    Image(systemName: "eyedropper.halffull").font(.system(size: size * 0.4, weight: .medium))
                    if let last {
                        Circle().fill(last).frame(width: size * 0.26, height: size * 0.26)
                            .overlay(Circle().strokeBorder(theme.ink.opacity(0.3)))
                            .offset(x: size * 0.12, y: size * 0.1)
                    }
                }
            }
        }
    }

    func button<L: View>(_ action: @escaping () -> Void, @ViewBuilder _ label: () -> L) -> some View {
        Button(action: action, label: label).buttonStyle(.plain)
    }

    var track: Color { theme.ink.opacity(0.15) }
    /// Com ícones pequenos (a barra encolheu para caber), os textos miúdos saem.
    var roomy: Bool { size >= 34 }

    private var claude: some View {
        let session = store.usage?.limits.first { $0.kind == "session" }
        let tokens = prefs.style(.claude) == "tokens"
        let today = store.usage?.today ?? 0, goal = prefs.claudeBudget
        let p = tokens ? (goal > 0 ? min(100, Double(today) / Double(goal) * 100) : 0) : session?.percent ?? 0
        let color: Color = p >= 90 ? .red : p >= 70 ? .orange : tokens ? Color(red: 0.85, green: 0.47, blue: 0.34) : theme.accent
        return button({ store.openChat() }) {
            WidgetTile(theme: theme, size: size) {
                if tokens {
                    DockRing(value: p / 100, color: color, track: track, label: store.usage == nil ? "–" : dockTokens(today), caption: tr("HOJE"))
                } else {
                    DockRing(value: p / 100, color: color, track: track, label: session == nil ? "–" : "\(Int(p.rounded()))%", caption: "5H")
                }
            }
        }
    }

    private var clock: some View {
        button({ open(app: "com.apple.iCal") }) {
            WidgetTile(theme: theme, size: size, wide: true) {
                TimelineView(.everyMinute) { ctx in
                    VStack(spacing: 0) {
                        Text(ctx.date, format: .dateTime.hour().minute())
                            .font(.system(size: size * (roomy ? 0.36 : 0.5), weight: .semibold))
                            .monospacedDigit()
                        if roomy {
                            Text(ctx.date, format: .dateTime.weekday(.abbreviated).day().month(.abbreviated))
                                .font(.system(size: max(9, size * 0.19)))
                                .opacity(0.65)
                        }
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

    @ViewBuilder private var weather: some View {
        let st = prefs.style(.clima)
        if let w = feeds.weather, prefs.city != nil, st == "agora" {
            button(weatherMenu) {
                WidgetTile(theme: theme, size: size) {
                    VStack(spacing: 0) {
                        Image(systemName: weatherSymbol(w.code, day: w.day)).symbolRenderingMode(.multicolor).shadow(color: .black.opacity(0.28), radius: 0.8, y: 0.5).font(.system(size: size * 0.34))
                        Text("\(w.temp)°").font(.system(size: size * 0.22, weight: .bold)).monospacedDigit()
                    }
                }
            }
        } else if let w = feeds.weather, prefs.city != nil, st == "previsao", !w.days.isEmpty {
            button(weatherMenu) {
                WidgetTile(theme: theme, size: size, wide: true) {
                    HStack(spacing: 0) {
                        ForEach(Array(w.days.prefix(5).enumerated()), id: \.offset) { i, d in
                            VStack(spacing: 1) {
                                Text(i == 0 ? tr("hoje") : d.date.formatted(.dateTime.weekday(.abbreviated)))
                                    .font(.system(size: max(6, size * 0.1), weight: .bold)).textCase(.uppercase).opacity(0.6).lineLimit(1)
                                Image(systemName: weatherSymbol(d.code)).symbolRenderingMode(.multicolor).shadow(color: .black.opacity(0.28), radius: 0.8, y: 0.5).font(.system(size: size * 0.22))
                                Text("\(d.max)°").font(.system(size: max(7, size * 0.14), weight: .bold)).monospacedDigit()
                            }
                            .frame(maxWidth: .infinity)
                        }
                    }
                    .padding(.horizontal, size * 0.06)
                }
            }
        } else {
            weatherConditions
        }
    }

    private var weatherConditions: some View {
        button(weatherMenu) {
            WidgetTile(theme: theme, size: size, wide: true) {
                if let w = feeds.weather, let city = prefs.city {
                    HStack(spacing: 6) {
                        Image(systemName: weatherSymbol(w.code, day: w.day))
                            .symbolRenderingMode(.multicolor).shadow(color: .black.opacity(0.28), radius: 0.8, y: 0.5)
                            .font(.system(size: size * 0.42))
                        VStack(alignment: .leading, spacing: 0) {
                            Text("\(w.temp)°").font(.system(size: size * (roomy ? 0.32 : 0.48), weight: .semibold)).monospacedDigit()
                            if roomy { Text(city.name).font(.system(size: max(9, size * 0.17))).opacity(0.65).lineLimit(1) }
                        }
                    }
                    .padding(.horizontal, 6)
                } else {
                    VStack(spacing: 2) {
                        Image(systemName: "cloud.sun.fill").symbolRenderingMode(.multicolor).shadow(color: .black.opacity(0.28), radius: 0.8, y: 0.5).font(.system(size: size * 0.36))
                        if roomy { Text(prefs.city == nil ? tr("Escolha a cidade") : "--°").font(.system(size: max(9, size * 0.17))).opacity(0.7) }
                    }
                }
            }
        }
    }

    private var todayLeft: [DockEvent] {
        feeds.events.filter { !$0.allDay && Calendar.current.isDateInToday($0.start) && $0.start > Date() }
    }

    @ViewBuilder private var agenda: some View {
        let st = prefs.style(.agenda, vertical: vertical)
        if st == "icone" { agendaIcon } else {
            let next = feeds.events.filter { $0.start > Date() || ($0.allDay && Calendar.current.isDateInToday($0.start)) }
            button(agendaMenu) {
                WidgetTile(theme: theme, size: size, wide: true) {
                    HStack(spacing: size * 0.1) {
                        if st != "proximo" { DockDateBox(date: Date(), size: size) }
                        if st == "data-agenda", !next.isEmpty {
                            VStack(alignment: .leading, spacing: 2) {
                                ForEach(Array(next.prefix(2).enumerated()), id: \.offset) { _, e in
                                    (Text(e.allDay ? tr("dia todo") : e.start.formatted(date: .omitted, time: .shortened)).bold() + Text(" " + e.title))
                                        .font(.system(size: max(6, size * 0.12))).lineLimit(1)
                                }
                            }
                            .frame(maxWidth: .infinity, alignment: .leading)
                        } else if let e = next.first {
                            DockEventText(when: e.allDay ? tr("hoje") : dockWhen(e.start), title: e.title, accent: theme.accent, size: size)
                        } else {
                            DockEventText(when: tr("Agenda"), title: feeds.calendarAllowed ? tr("Nada nos próximos dias") : tr("Clique para ligar"), accent: theme.accent, size: size)
                        }
                    }
                    .padding(.horizontal, size * 0.14)
                }
            }
        }
    }

    private var agendaIcon: some View {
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
        let cpu = feeds.cpu ?? 0, mem = feeds.memory ?? 0
        return button({ open(app: "com.apple.ActivityMonitor") }) {
            WidgetTile(theme: theme, size: size) {
                switch prefs.style(.sistema) {
                case "barras": DockBarsFace(cpu: cpu, mem: mem, accent: theme.accent, size: size)
                case "numeros":
                    VStack(alignment: .leading, spacing: 2) {
                        HStack(spacing: 3) { Text("CPU").foregroundStyle(.green); Text("\(Int(cpu.rounded()))%") }
                        HStack(spacing: 3) { Text("MEM").foregroundStyle(.blue); Text("\(Int(mem.rounded()))%") }
                    }
                    .font(.system(size: max(7, size * 0.16), weight: .semibold))
                    .monospacedDigit()
                    .lineLimit(1)
                    .minimumScaleFactor(0.7)
                default:
                    DockRing(value: cpu / 100, color: cpu > 80 ? .red : theme.accent, track: track, label: "\(Int(cpu.rounded()))%", caption: "CPU")
                }
            }
        }
    }

    private var battery: some View {
        let b = feeds.battery
        return button({ openSettings("x-apple.systempreferences:com.apple.Battery-Settings.extension") }) {
            WidgetTile(theme: theme, size: size) {
                if let b {
                    switch prefs.style(.bateria) {
                    case "estado":
                        VStack(spacing: size * 0.04) {
                            DockBatteryShape(percent: b.percent, charging: b.charging, ink: theme.ink).frame(width: size * 0.7, height: size * 0.4)
                            Text("\(b.percent)%").font(.system(size: size * 0.19, weight: .bold)).monospacedDigit()
                        }
                    case "icone":
                        DockBatteryShape(percent: b.percent, charging: b.charging, ink: theme.ink).frame(width: size * 0.8, height: size * 0.46)
                    default:
                        DockRing(value: Double(b.percent) / 100, color: b.percent <= 20 && !b.charging ? .red : .green, track: track,
                                 label: "\(b.percent)%", caption: b.charging ? "⚡︎" : nil)
                    }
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
                        DockRing(value: left / Double(prefs.focusMinutes * 60), color: prefs.focusPause ? .green : theme.accent, track: track, label: "\(Int((left / 60).rounded(.up)))",
                                 caption: prefs.focusPause ? tr("PAUSA") : prefs.pomodoro.map { "\($0 % 4 + 1)/4" } ?? "MIN")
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
                let st = prefs.style(.agua), f = Double(prefs.water) / Double(prefs.waterGoal)
                if st == "anel" {
                    DockRing(value: f, color: Color(red: 0.2, green: 0.6, blue: 1), track: track,
                             label: "\(prefs.water)/\(prefs.waterGoal)", caption: "💧")
                } else {
                    VStack(spacing: 0) {
                        DockWaterFace(fraction: f, aquarium: st == "aquario", ink: theme.ink)
                        if roomy { Text("\(prefs.water)/\(prefs.waterGoal)").font(.system(size: size * 0.13, weight: .bold)).monospacedDigit() }
                    }
                    .padding(.vertical, size * 0.06)
                }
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
        // Soltar na Lixeira: um ícone da Dock sai da estação; arquivos vão para a Lixeira.
        .onDrop(of: [.plainText, .fileURL], isTargeted: nil) { items in
            for item in items {
                if item.hasItemConformingToTypeIdentifier(UTType.fileURL.identifier) {
                    _ = item.loadObject(ofClass: URL.self) { url, _ in
                        guard let url else { return }
                        DispatchQueue.main.async {
                            NSWorkspace.shared.recycle([url]) { _, _ in self.feeds.loadTrash() }
                        }
                    }
                } else {
                    _ = item.loadObject(ofClass: NSString.self) { text, _ in
                        guard let s = text as? String, s.hasPrefix("oficina-app:") else { return }
                        DispatchQueue.main.async { self.store.unpin(String(s.dropFirst("oficina-app:".count))) }
                    }
                }
            }
            return !items.isEmpty
        }
    }

    // MARK: Ações

    func open(app id: String) {
        guard let url = NSWorkspace.shared.urlForApplication(withBundleIdentifier: id) else { return }
        NSWorkspace.shared.openApplication(at: url, configuration: NSWorkspace.OpenConfiguration())
    }

    func openSettings(_ link: String) {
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
            popMenu([BlockMenuItem(prefs.pomodoro == nil ? tr("Parar o foco") : tr("Parar o Pomodoro"), symbol: "stop.fill") {
                prefs.pomodoro = nil
                prefs.focusPause = false
                prefs.focusEnd = nil
            }])
        } else {
            popMenu([15, 25, 45, 60].map { m in
                BlockMenuItem(tr("Focar por %@ min", "\(m)"), symbol: "timer") {
                    prefs.pomodoro = nil
                    prefs.focusPause = false
                    prefs.focusMinutes = m
                    prefs.focusEnd = Date().addingTimeInterval(TimeInterval(m * 60))
                    store.say(tr("Foco de %@ minutos. Eu aviso quando acabar.", "\(m)"))
                }
            } + [BlockMenuItem(tr("Outro tempo…"), symbol: "slider.horizontal.3") {
                // De 1 a 600 minutos, como pedir um tempo qualquer.
                guard let text = promptText(tr("Focar por quantos minutos? (1 a 600)"), "\(prefs.focusMinutes)"),
                      let m = Int(text.trimmingCharacters(in: .whitespaces)), (1...600).contains(m) else { return }
                prefs.pomodoro = nil
                prefs.focusPause = false
                prefs.focusMinutes = m
                prefs.focusEnd = Date().addingTimeInterval(TimeInterval(m * 60))
                store.say(tr("Foco de %@ minutos. Eu aviso quando acabar.", "\(m)"))
            }] + [BlockMenuItem(tr("Pomodoro (25 + 5, pausa longa a cada 4)"), symbol: "repeat") {
                prefs.pomodoro = 0
                prefs.focusPause = false
                prefs.focusMinutes = 25
                prefs.focusEnd = Date().addingTimeInterval(25 * 60)
                store.say(tr("Pomodoro começando: 25 minutos de foco."))
            }])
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

    private func remindersMenu() {
        let time = DateFormatter()
        time.setLocalizedDateFormatFromTemplate("HH:mm")
        var items: [NSMenuItem] = pendingReminders.map { r in
            BlockMenuItem("\(time.string(from: r.at))   \(r.text)", symbol: "xmark.circle") { prefs.reminders.removeAll { $0.id == r.id } }
        }
        if !items.isEmpty { items.append(.separator()) }
        for (title, minutes) in [(tr("Em 10 minutos…"), 10), (tr("Em 30 minutos…"), 30), (tr("Em 1 hora…"), 60)] {
            items.append(BlockMenuItem(title, symbol: "bell.badge") { addReminder(at: Date().addingTimeInterval(TimeInterval(minutes * 60))) })
        }
        items.append(BlockMenuItem(tr("Num horário…"), symbol: "clock") { addReminderAtTime() })
        popMenu(items)
    }

    private func addReminder(at date: Date) {
        guard let text = promptText(tr("Lembrar de quê?"), "") else { return }
        prefs.reminders.append(DockReminder(text: text, at: date))
        let f = DateFormatter()
        f.setLocalizedDateFormatFromTemplate("HH:mm")
        store.say(tr("Combinado: às %@ eu te lembro.", f.string(from: date)))
    }

    private func addReminderAtTime() {
        guard let hhmm = promptText(tr("Que horas? (ex.: 15:30)"), ""), let date = Self.nextTime(hhmm) else { return }
        addReminder(at: date)
    }

    /// "15:30" ou "9h" → a próxima vez que esse horário chega (hoje ou amanhã).
    static func nextTime(_ text: String) -> Date? {
        let parts = text.lowercased().replacingOccurrences(of: "h", with: ":").split(separator: ":").map { Int($0.trimmingCharacters(in: .whitespaces)) }
        guard let h = parts.first ?? nil, (0...23).contains(h) else { return nil }
        let m = (parts.count > 1 ? parts[1] : 0) ?? 0
        guard (0...59).contains(m) else { return nil }
        let cal = Calendar.current
        guard let today = cal.date(bySettingHour: h, minute: m, second: 0, of: Date()) else { return nil }
        return today > Date() ? today : cal.date(byAdding: .day, value: 1, to: today)
    }

    private func tasksMenu() {
        var items: [NSMenuItem] = prefs.tasks.map { t in
            let item = BlockMenuItem(t.text, symbol: t.done ? "checkmark.circle.fill" : "circle") {
                if let i = prefs.tasks.firstIndex(where: { $0.id == t.id }) { prefs.tasks[i].done.toggle() }
            }
            return item
        }
        if !items.isEmpty { items.append(.separator()) }
        items.append(BlockMenuItem(tr("Nova tarefa…"), symbol: "plus") {
            if let text = promptText(tr("Nova tarefa"), "") { prefs.tasks.append(DockTask(text: text)) }
        })
        if prefs.tasks.contains(where: \.done) {
            items.append(BlockMenuItem(tr("Tirar as feitas"), symbol: "trash") { prefs.tasks.removeAll(where: \.done) })
        }
        popMenu(items)
    }

    private func editNote() {
        if let text = promptText(tr("Nota"), prefs.note, multiline: true) { prefs.note = text }
    }

    private func githubMenu() {
        if let problem = feeds.githubProblem {
            popMenu([BlockMenuItem(problem, enabled: false) {}, BlockMenuItem(tr("Tentar de novo"), symbol: "arrow.clockwise") { feeds.loadGithub() }])
            return
        }
        var items: [NSMenuItem] = []
        let review = feeds.prs.filter(\.review), mine = feeds.prs.filter { !$0.review }
        for (title, list) in [(tr("Esperando sua revisão"), review), (tr("Seus PRs abertos"), mine)] where !list.isEmpty {
            if !items.isEmpty { items.append(.separator()) }
            items.append(BlockMenuItem(title, enabled: false) {})
            for pr in list.prefix(8) { items.append(BlockMenuItem("\(pr.repo)  ·  \(pr.title)") { NSWorkspace.shared.open(pr.url) }) }
        }
        if items.isEmpty { items.append(BlockMenuItem(tr("Nenhum PR aberto"), enabled: false) {}) }
        items.append(.separator())
        items.append(BlockMenuItem(tr("Atualizar"), symbol: "arrow.clockwise") { feeds.loadGithub() })
        popMenu(items)
    }

    /// Pega uma cor da tela com o conta-gotas do próprio macOS e copia em hex.
    private func pickColor() {
        NSColorSampler().show { color in
            guard let c = color?.usingColorSpace(.sRGB) else { return }
            let hex = String(format: "#%02X%02X%02X", Int((c.redComponent * 255).rounded()), Int((c.greenComponent * 255).rounded()), Int((c.blueComponent * 255).rounded()))
            NSPasteboard.general.clearContents()
            NSPasteboard.general.setString(hex, forType: .string)
            Task { @MainActor in
                prefs.colors = Array(([hex] + prefs.colors.filter { $0 != hex }).prefix(8))
                store.say(tr("Copiei %@.", hex))
            }
        }
    }

    private func help(_ w: DockWidget) -> String {
        switch w {
        case .claude:
            if prefs.style(.claude) == "tokens" {
                let t = store.usage?.today ?? 0, goal = prefs.claudeBudget
                return tr("Claude hoje: %@ tokens", dockTokens(t)) + (goal > 0 ? " · " + tr("meta %@", dockTokens(UInt64(goal))) : "")
            }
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
        case .foco:
            if prefs.focusEnd == nil { return tr("Foco: clique para começar") }
            guard let n = prefs.pomodoro else { return tr("Foco") }
            return prefs.focusPause ? tr("Pomodoro: pausa") : tr("Pomodoro: foco %@ de 4", "\(n % 4 + 1)")
        case .agua: return "\(tr("Água")): \(prefs.water)/\(prefs.waterGoal) · " + tr("clique a cada copo")
        case .downloads: return feeds.newDownloads > 0 ? tr("Downloads: %@ novos", "\(feeds.newDownloads)") : tr("Downloads")
        case .lixeira: return feeds.trashFull == true ? tr("Lixeira com itens") : tr("Lixeira")
        case .lembretes:
            guard let next = pendingReminders.first else { return tr("Lembretes: clique para criar") }
            let f = DateFormatter()
            f.setLocalizedDateFormatFromTemplate("HH:mm")
            return "\(f.string(from: next.at)) · \(next.text)"
        case .tarefas: return tr("Tarefas: %@ por fazer", "\(prefs.tasks.filter { !$0.done }.count)")
        case .nota: return prefs.note.isEmpty ? tr("Nota: clique para escrever") : String(prefs.note.prefix(80))
        case .github: return feeds.githubProblem ?? tr("GitHub: %@ PRs", "\(feeds.prs.count)")
        case .contagotas: return prefs.colors.first.map { tr("Conta-gotas · última: %@", $0) } ?? tr("Conta-gotas: pega uma cor da tela")
        case .midia:
            guard let n = feeds.nowPlaying else { return tr("Música: tocar, pausar e pular") }
            return (n.playing ? tr("Tocando") : tr("Pausado")) + ": " + n.title + (n.artist.isEmpty ? "" : " — " + n.artist)
        case .conversor: return tr("Conversor: medidas, peso, temperatura, dados e fusos")
        case .temporizador, .contagem, .rede, .captura, .favoritos, .colecao, .airdrop, .prateleira, .teclado, .ventoinhas: return moreHelp(w)
        case .codex, .opencode, .cronometro, .mundial, .progresso, .layout, .contribuicoes, .atalhos: return agentsHelp(w)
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
            Divider()
            Button { prefs.seasonal.toggle() } label: {
                if prefs.seasonal { Label(tr("Tema da época (Natal, Halloween)"), systemImage: "checkmark") } else { Text(tr("Tema da época (Natal, Halloween)")) }
            }
        }
        Menu(tr("Ajustar o tema")) {
            Picker(tr("Cantos"), selection: $prefs.corners) {
                Text(tr("Do tema")).tag("")
                Text(tr("Retos")).tag("retos")
                Text(tr("Suaves")).tag("suaves")
                Text(tr("Redondos")).tag("redondos")
            }
            Picker(tr("Cor da barra"), selection: $prefs.barTint) {
                Text(tr("Do tema")).tag("")
                ForEach(dockBarTints, id: \.hex) { c in Text(c.name).tag(c.hex) }
            }
            Picker(tr("Contorno"), selection: $prefs.outline) {
                Text(tr("Do tema")).tag("")
                Text(tr("Fino")).tag("fino")
                Text(tr("Na cor de destaque")).tag("cor")
            }
            Picker(tr("Opacidade"), selection: $prefs.barOpacity) {
                ForEach([1.0, 0.85, 0.7, 0.55, 0.4], id: \.self) { v in Text(v == 1 ? tr("Do tema") : "\(Int(v * 100))%").tag(v) }
            }
            Picker(tr("Brilho"), selection: $prefs.glow) {
                Text(tr("Do tema")).tag("")
                Text(tr("Sem")).tag("sem")
                Text(tr("Forte")).tag("forte")
            }
            Picker(tr("Reflexos"), selection: $prefs.reflect) {
                Text(tr("Do tema")).tag("")
                Text(tr("Sim")).tag("sim")
                Text(tr("Não")).tag("nao")
            }
            Divider()
            Button(tr("Restaurar o tema")) {
                prefs.corners = ""; prefs.barTint = ""; prefs.outline = ""
                prefs.barOpacity = 1; prefs.glow = ""; prefs.reflect = ""
            }
        }
        if store.envs.count > 1 {
            Button { prefs.followFocus.toggle() } label: {
                if prefs.followFocus { Label(tr("Estação segue o Foco do macOS"), systemImage: "checkmark") } else { Text(tr("Estação segue o Foco do macOS")) }
            }
            Menu(tr("Tema de %@", store.current.title)) {
                Button { store.setStationTheme(nil) } label: {
                    if store.current.theme == nil { Label(tr("O mesmo da Dock"), systemImage: "checkmark") } else { Text(tr("O mesmo da Dock")) }
                }
                Divider()
                ForEach(DockTheme.allCases) { t in
                    Button { store.setStationTheme(t) } label: {
                        if store.current.theme == t.rawValue { Label(t.title, systemImage: "checkmark") } else { Text(t.title) }
                    }
                }
            }
            let mesas = max(DockSpaces.count(), store.current.space ?? 0)
            if mesas > 0 {
                Menu(tr("Mesa de %@", store.current.title)) {
                    Button { store.setStationSpace(nil) } label: {
                        if store.current.space == nil { Label(tr("Nenhuma"), systemImage: "checkmark") } else { Text(tr("Nenhuma")) }
                    }
                    Divider()
                    ForEach(1...mesas, id: \.self) { n in
                        Button { store.setStationSpace(n) } label: {
                            let name = tr("Mesa %@", String(n)) + (n == DockSpaces.current() ? " · " + tr("agora") : "")
                            if store.current.space == n { Label(name, systemImage: "checkmark") } else { Text(name) }
                        }
                    }
                }
            }
        }
        Button {
            prefs.previews.toggle()
            if prefs.previews { DockPeek.ask() }
        } label: {
            if prefs.previews { Label(tr("Prévia das janelas"), systemImage: "checkmark") } else { Text(tr("Prévia das janelas")) }
        }
        Menu(tr("Cópias dos ambientes")) {
            let copies = DockBackup.all()
            if copies.isEmpty { Text(tr("Nenhuma cópia ainda")) }
            ForEach(copies.prefix(12), id: \.self) { url in
                Button(DockBackup.title(url)) { DockBackup.restore(url) }
            }
            Divider()
            Button(tr("Exportar…")) { DockBackup.export() }
            Button(tr("Importar…")) { DockBackup.importFile() }
        }
        Picker(tr("Ao abrir um app"), selection: $prefs.launch) {
            Text(tr("Pular")).tag("pular")
            Text(tr("Pulsar")).tag("pulsar")
            Text(tr("Tremer")).tag("tremer")
            Text(tr("Nada")).tag("nada")
        }
        Picker(tr("App aberto"), selection: $prefs.indicator) {
            Text(tr("Ponto")).tag("ponto")
            Text(tr("Linha")).tag("linha")
        }
        Picker(tr("Ao passar o mouse"), selection: $prefs.hover) {
            Text(tr("Igual à Dock do macOS")).tag("")
            Text(tr("Ampliar")).tag("ampliar")
            Text(tr("Crescer")).tag("crescer")
            Text(tr("Nada")).tag("nada")
        }
        if NSScreen.screens.count > 1 {
            Toggle(tr("Em todos os monitores"), isOn: $prefs.allScreens)
            if prefs.allScreens {
                Picker(tr("Ocultar em"), selection: $prefs.hideOn) {
                    Text(tr("Todos os monitores")).tag("")
                    Text(tr("Só no principal")).tag("principal")
                    Text(tr("Só nos outros")).tag("outros")
                }
            }
        }
        Picker(tr("Ocultar"), selection: $prefs.smartHide) {
            Text(tr("Quando o mouse sai")).tag(false)
            Text(tr("Quando uma janela encosta")).tag(true)
        }
        Picker(tr("Estilo dos ícones"), selection: $prefs.iconStyle) {
            Text(tr("Original")).tag("")
            Text(tr("Placas")).tag("placas")
            Text(tr("Mono")).tag("mono")
            Text(tr("Na cor dela")).tag("faisca")
        }
        Picker(tr("Ocultar depois de"), selection: $prefs.hideDelay) {
            Text(tr("Na hora")).tag(0.0)
            Text(tr("Rápido")).tag(0.4)
            Text(tr("Normal")).tag(0.8)
            Text(tr("Devagar")).tag(2.0)
        }
        Toggle(tr("Economia de bateria"), isOn: $prefs.batterySaver)
        Toggle(tr("Só os apps desta Mesa"), isOn: Binding(get: { prefs.spaceApps }, set: { store.setSpaceApps($0) }))
        Picker(tr("Cor do ponto"), selection: $prefs.indColor) {
            Text(tr("Do tema")).tag("")
            Text(tr("Da estação")).tag("estacao")
        }
        Menu(tr("Idioma")) {
            // Vale ao abrir a Oficina de novo (o macOS lê AppleLanguages na partida).
            let current = (UserDefaults.standard.array(forKey: "AppleLanguages") as? [String])?.first
            let own = UserDefaults.standard.persistentDomain(forName: Bundle.main.bundleIdentifier ?? "")?["AppleLanguages"] != nil
            ForEach([("", tr("Igual ao do Mac")), ("pt-BR", "Português"), ("en", "English"), ("es", "Español"), ("fr", "Français"), ("de", "Deutsch"), ("it", "Italiano"), ("ja", "日本語"), ("ko", "한국어"), ("zh-Hans", "中文")], id: \.0) { code, name in
                Button {
                    if code.isEmpty { UserDefaults.standard.removeObject(forKey: "AppleLanguages") } else { UserDefaults.standard.set([code], forKey: "AppleLanguages") }
                    store.say(tr("O idioma muda quando a Oficina abrir de novo."))
                } label: {
                    if (code.isEmpty && !own) || (own && current == code) { Label(name, systemImage: "checkmark") } else { Text(name) }
                }
            }
        }
        Picker(tr("Tamanho dos ícones"), selection: $prefs.size) {
            Text(tr("Igual à Dock do macOS")).tag(0.0)
            ForEach([32.0, 40, 48, 56, 64, 72, 80, 96], id: \.self) { v in Text("\(Int(v)) pt").tag(v) }
        }
        if theme.family == .natal {
            Menu(tr("Neve")) {
                Picker(tr("Neve"), selection: Binding(get: { DockSnowPile.shared.intensity }, set: { UserDefaults.standard.set($0, forKey: "dockSnowIntensity"); prefs.objectWillChange.send() })) {
                    Text(tr("Leve")).tag(0)
                    Text(tr("Normal")).tag(1)
                    Text(tr("Nevasca")).tag(2)
                }
                .pickerStyle(.inline)
                Toggle(tr("Neve na tela toda"), isOn: Binding(get: { ScreenSnow.wanted }, set: { UserDefaults.standard.set($0, forKey: ScreenSnow.key); ScreenSnow.shared.update(on: $0); prefs.objectWillChange.send() }))
                if DockSnowPile.shared.average >= 0.5 { Button(tr("Limpar a neve")) { DockSnowPile.shared.plow() } }
                if !DockSnowPile.shared.men.isEmpty {
                    Button(tr("Trocar a roupa dos bonecos")) { DockSnowPile.shared.dressMen() }
                    Button(tr("Desmanchar os bonecos de neve")) { DockSnowPile.shared.meltMen() }
                }
            }
        }
        Menu(tr("Mascote")) {
            Button { prefs.pet = nil } label: {
                if prefs.pet == nil { Label(tr("Nenhum"), systemImage: "checkmark") } else { Text(tr("Nenhum")) }
            }
            ForEach(dockPetTable, id: \.id) { sp in
                Button { prefs.pet = sp.id; prefs.petCoat = 0 } label: {
                    if prefs.pet == sp.id { Label(sp.name, systemImage: "checkmark") } else { Text(sp.name) }
                }
            }
            if prefs.pet != nil {
                Divider()
                Picker(tr("Pelagem"), selection: $prefs.petCoat) {
                    ForEach(0..<4, id: \.self) { i in Text(tr("Pelagem %@", "\(i + 1)")).tag(i) }
                }
                Picker(tr("Tamanho"), selection: $prefs.petSize) {
                    Text(tr("Pequeno")).tag(1.0)
                    Text(tr("Médio")).tag(1.35)
                    Text(tr("Grande")).tag(1.7)
                }
                Toggle(tr("Num cantinho"), isOn: $prefs.petNear)
                Toggle(tr("Mostrar a medida"), isOn: $prefs.petReading)
                Toggle(tr("Segue a memória"), isOn: $prefs.petMemory)
                Toggle(tr("Fica na tela com a Dock escondida"), isOn: $prefs.petStays)
                Button(tr("Colocar comida")) { DockPetModel.shared.feed() }
            }
        }
        Button { prefs.dropZone.toggle() } label: {
            if prefs.dropZone { Label(tr("Bandeja ao arrastar arquivos"), systemImage: "checkmark") } else { Text(tr("Bandeja ao arrastar arquivos")) }
        }
        Menu(tr("Pacote de ícones")) {
            Button { setPack(nil) } label: {
                if prefs.iconPack == nil { Label(tr("Nenhum"), systemImage: "checkmark") } else { Text(tr("Nenhum")) }
            }
            ForEach(DockIconPacks.list(), id: \.self) { name in
                Button { setPack(name) } label: {
                    if prefs.iconPack == name { Label(name, systemImage: "checkmark") } else { Text(name) }
                }
            }
            Divider()
            Menu(tr("Galeria de ícones")) {
                ForEach(DockIconPacks.gallery, id: \.self) { name in
                    Button(name) {
                        Task { if await DockIconPacks.install(name) > 0 { setPack(name) } }
                    }
                }
            }
            Button(tr("Abrir a pasta dos pacotes")) { DockIconPacks.openFolder() }
        }
        Menu(tr("Widgets")) {
            ForEach(DockWidget.allCases) { w in
                Button { prefs.toggle(w) } label: {
                    if prefs.shownWidgets.contains(w) { Label(w.title, systemImage: "checkmark") } else { Text(w.title) }
                }
            }
            Divider()
            Button {
                prefs.stationWidgets = prefs.stationWidgets == nil ? prefs.widgets : nil
            } label: {
                let title = tr("Só nesta estação (%@)", store.current.title)
                if prefs.stationWidgets != nil { Label(title, systemImage: "checkmark") } else { Text(title) }
            }
        }
        if prefs.shownWidgets.contains(.clima) { Button(tr("Cidade do clima…")) { chooseCity() } }
        if prefs.shownWidgets.contains(.agua) { Button(tr("Zerar a água de hoje")) { prefs.drink(-prefs.water) } }
        if prefs.shownWidgets.contains(.lixeira), feeds.trashFull == true {
            Divider()
            Button(tr("Esvaziar a Lixeira…")) { emptyTrash() }
        }
    }

    private func setPack(_ name: String?) {
        prefs.iconPack = name
        DockIconPacks.shared.select(name)
        store.reloadIcons()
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

// MARK: Pacotes de ícones

/// Uma pasta por pacote em Application Support/Oficina/icones, com uma imagem
/// por app (PNG, JPG, ICNS, PDF ou SVG) e o nome do app como nome do arquivo.
@MainActor
final class DockIconPacks {
    static let shared = DockIconPacks()
    static let dir = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("Library/Application Support/Oficina/icones")
    private var files: [String: URL] = [:]

    static func key(_ name: String) -> String {
        String(name.lowercased().unicodeScalars.filter { CharacterSet.alphanumerics.contains($0) }.map(Character.init))
    }

    static func list() -> [String] {
        let items = (try? FileManager.default.contentsOfDirectory(at: dir, includingPropertiesForKeys: [.isDirectoryKey], options: [.skipsHiddenFiles])) ?? []
        return items.filter { (try? $0.resourceValues(forKeys: [.isDirectoryKey]).isDirectory) == true }.map(\.lastPathComponent).sorted()
    }

    static func openFolder() {
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        NSWorkspace.shared.open(dir)
    }

    func select(_ name: String?) {
        files = [:]
        guard let name, !name.contains("/"), !name.hasPrefix(".") else { return }
        let folder = Self.dir.appendingPathComponent(name)
        let ok: Set<String> = ["png", "jpg", "jpeg", "icns", "pdf", "svg", "tiff", "heic"]
        for url in ((try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil, options: [.skipsHiddenFiles])) ?? []).prefix(800)
        where ok.contains(url.pathExtension.lowercased()) {
            files[Self.key(url.deletingPathExtension().lastPathComponent)] = url
        }
    }

    /// Pelo nome do app ou pelo fim do identificador (com.spotify.client → client).
    func icon(id: String, name: String) -> NSImage? {
        guard !files.isEmpty else { return nil }
        let keys = [Self.key(name), Self.key(id), Self.key(String(id.split(separator: ".").last ?? ""))]
        for k in keys where !k.isEmpty {
            if let url = files[k], let image = NSImage(contentsOf: url) { return image }
        }
        return nil
    }
}

extension DockIconPacks {
    /// Os pacotes da galeria que vem com a Oficina (core/ui/galeria.json, de scripts/galeria.py).
    static let gallery = ["Pastel", "Noite", "Contorno", "Vivo"]

    /// Lê a galeria do núcleo local (sem internet) e grava o pacote na pasta dos
    /// pacotes: um SVG por app conhecido. Devolve quantos ícones gravou.
    static func install(_ name: String) async -> Int {
        guard gallery.contains(name), let url = URL(string: "http://127.0.0.1:7878/ui/galeria.json"),
              let res = try? await URLSession.shared.data(from: url),
              let g = try? JSONSerialization.jsonObject(with: res.0) as? [String: Any],
              let apps = g["apps"] as? [String: String],
              let packs = g["packs"] as? [[String: Any]],
              let pack = packs.first(where: { $0["name"] as? String == name }),
              let icons = pack["icons"] as? [String: String] else { return 0 }
        let folder = dir.appendingPathComponent(name)
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        var n = 0
        // Só letras e números no nome: o arquivo não sai da pasta.
        for (app, glyph) in apps where !app.isEmpty && key(app) == app {
            guard let svg = icons[glyph], svg.hasPrefix("<svg") else { continue }
            if (try? svg.write(to: folder.appendingPathComponent(app + ".svg"), atomically: true, encoding: .utf8)) != nil { n += 1 }
        }
        return n
    }
}

/// Pergunta um texto numa janelinha (uma linha, ou várias para a nota).
@MainActor
func promptText(_ title: String, _ initial: String, multiline: Bool = false) -> String? {
    NSApp.activate(ignoringOtherApps: true)
    let alert = NSAlert()
    alert.messageText = title
    alert.addButton(withTitle: tr("Salvar"))
    alert.addButton(withTitle: tr("Cancelar"))
    let read: () -> String
    if multiline {
        let scroll = NSScrollView(frame: NSRect(x: 0, y: 0, width: 320, height: 160))
        scroll.hasVerticalScroller = true
        scroll.borderType = .bezelBorder
        let text = NSTextView(frame: scroll.bounds)
        text.string = initial
        text.font = .systemFont(ofSize: 13)
        text.isRichText = false
        text.autoresizingMask = [.width]
        scroll.documentView = text
        alert.accessoryView = scroll
        alert.window.initialFirstResponder = text
        read = { text.string }
    } else {
        let field = NSTextField(string: initial)
        field.frame = NSRect(x: 0, y: 0, width: 280, height: 24)
        alert.accessoryView = field
        alert.window.initialFirstResponder = field
        read = { field.stringValue }
    }
    guard alert.runModal() == .alertFirstButtonReturn else { return nil }
    let value = read().trimmingCharacters(in: .whitespacesAndNewlines)
    return multiline ? String(value.prefix(4000)) : (value.isEmpty ? nil : String(value.prefix(200)))
}
