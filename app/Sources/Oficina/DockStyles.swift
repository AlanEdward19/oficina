import SwiftUI

// MARK: Estilos dos widgets

/// Cada widget com mais de um jeito de aparecer (como no PrimoDock): o botão
/// direito › Estilo troca. O primeiro de cada lista é o de sempre.
extension DockWidget {
    var styles: [(id: String, name: String)] {
        switch self {
        case .bateria: return [("anel", tr("Anel de porcentagem")), ("estado", tr("Estado")), ("icone", tr("Só o ícone"))]
        case .sistema: return [("aneis", tr("Anel")), ("barras", tr("Barras")), ("numeros", tr("Números"))]
        case .rede: return [("numeros", tr("Só os números")), ("grafico", tr("Com gráfico"))]
        case .clima: return [("condicoes", tr("Condições")), ("agora", tr("Agora")), ("previsao", tr("Previsão de 5 dias"))]
        case .agua: return [("anel", tr("Anel")), ("copo", tr("Copo")), ("aquario", tr("Aquário"))]
        case .agenda: return [("icone", tr("Ícone")), ("proximo", tr("Próximo evento")), ("data-proximo", tr("Data + próximo evento")), ("data-agenda", tr("Data + agenda"))]
        case .lembretes: return [("sino", tr("Sino")), ("proximo", tr("Próximo lembrete")), ("contagem", tr("Contagem"))]
        case .claude: return [("limites", tr("Limites do plano")), ("tokens", tr("Tokens do dia"))]
        case .nota: return [("amarelo", tr("Amarela")), ("rosa", tr("Rosa")), ("azul", tr("Azul")), ("verde", tr("Verde")), ("roxo", tr("Roxa")), ("vermelho", tr("Vermelha"))]
        default: return []
        }
    }

    /// Estilos que ocupam duas placas.
    static let wideStyles: Set<String> = ["rede:grafico", "clima:previsao", "agenda:proximo", "agenda:data-proximo", "agenda:data-agenda", "lembretes:proximo"]
}

extension DockPrefs {
    /// O estilo escolhido (ou o de sempre). De lado, os largos voltam ao de sempre.
    func style(_ w: DockWidget, vertical: Bool = false) -> String {
        let all = w.styles
        guard let first = all.first else { return "" }
        let s = styles[w.rawValue].flatMap { s in all.contains { $0.id == s } ? s : nil } ?? first.id
        if vertical && DockWidget.wideStyles.contains("\(w.rawValue):\(s)") { return first.id }
        return s
    }
}

/// Cores da barra por cima de qualquer tema (no vidro, ele fica tingido). As mesmas da Dock web.
/// Uma cor por estação, para a marca de app aberto "Da estação" (as mesmas da Dock do Windows).
let dockEnvColors: [Color] = [Color(red: 0.04, green: 0.52, blue: 1), Color(red: 1, green: 0.22, blue: 0.37), Color(red: 1, green: 0.62, blue: 0.04),
                              Color(red: 0.19, green: 0.82, blue: 0.35), Color(red: 0.75, green: 0.35, blue: 0.95), Color(red: 0.56, green: 0.56, blue: 0.58)]

let dockBarTints: [(hex: String, name: String)] = [("#0a84ff", tr("Azul")), ("#30d158", tr("Verde")), ("#ff9f0a", tr("Laranja")),
                                                   ("#ff375f", tr("Rosa")), ("#bf5af2", tr("Roxo")), ("#5e5ce6", tr("Anil")), ("#8e8e93", tr("Cinza"))]

/// Cores do post-it: fundo e o texto.
func dockNoteColors(_ id: String) -> (Color, Color) {
    switch id {
    case "rosa": return (Color(red: 1, green: 0.78, blue: 0.86), Color(red: 0.29, green: 0.06, blue: 0.15))
    case "azul": return (Color(red: 0.76, green: 0.88, blue: 1), Color(red: 0.04, green: 0.17, blue: 0.29))
    case "verde": return (Color(red: 0.8, green: 0.95, blue: 0.74), Color(red: 0.09, green: 0.24, blue: 0.05))
    case "roxo": return (Color(red: 0.87, green: 0.8, blue: 1), Color(red: 0.16, green: 0.08, blue: 0.31))
    case "vermelho": return (Color(red: 1, green: 0.73, blue: 0.68), Color(red: 0.29, green: 0.05, blue: 0.02))
    default: return (Color(red: 1, green: 0.88, blue: 0.4), Color(red: 0.23, green: 0.19, blue: 0))
    }
}

/// A bateria desenhada, cheia até a porcentagem, com raio carregando.
struct DockBatteryShape: View {
    let percent: Int
    let charging: Bool
    let ink: Color

    var body: some View {
        Canvas { ctx, size in
            let w = size.width, h = w * 20 / 36, y0 = (size.height - h) / 2
            let s = w / 36
            let body = CGRect(x: 1 * s, y: y0 + 2 * s, width: 30 * s, height: 16 * s)
            ctx.stroke(Path(roundedRect: body, cornerRadius: 4 * s), with: .color(ink.opacity(0.55)), lineWidth: 1.6 * s)
            ctx.fill(Path(roundedRect: CGRect(x: 32.2 * s, y: y0 + 7 * s, width: 2.6 * s, height: 6 * s), cornerRadius: 1.2 * s), with: .color(ink.opacity(0.55)))
            let f = CGFloat(min(max(percent, 0), 100)) / 100
            let color: Color = percent <= 20 && !charging ? .red : .green
            ctx.fill(Path(roundedRect: CGRect(x: 3.4 * s, y: y0 + 4.4 * s, width: 25.2 * s * f, height: 11.2 * s), cornerRadius: 2.2 * s), with: .color(color))
            if charging {
                var bolt = Path()
                for (i, p) in [(17.6, 3.2), (12.4, 10.8), (16.6, 10.8), (15, 16.8), (20.8, 8.6), (16.6, 8.6)].enumerated() {
                    let pt = CGPoint(x: p.0 * s, y: y0 + p.1 * s)
                    if i == 0 { bolt.move(to: pt) } else { bolt.addLine(to: pt) }
                }
                bolt.closeSubpath()
                ctx.fill(bolt, with: .color(.white))
                ctx.stroke(bolt, with: .color(.black.opacity(0.35)), lineWidth: 0.5 * s)
            }
        }
    }
}

/// Processador e memória em duas barras.
struct DockBarsFace: View {
    let cpu: Double
    let mem: Double
    let accent: Color
    let size: CGFloat

    var body: some View {
        VStack(spacing: size * 0.09) {
            row("CPU", cpu, cpu > 80 ? .red : accent)
            row("MEM", mem, mem > 85 ? .red : .blue)
        }
        .padding(.horizontal, size * 0.13)
    }

    private func row(_ name: String, _ v: Double, _ color: Color) -> some View {
        VStack(spacing: 2) {
            HStack(spacing: 0) {
                Text(name).font(.system(size: max(6, size * 0.12), weight: .bold))
                Spacer(minLength: 2)
                Text("\(Int(v.rounded()))%").font(.system(size: max(6, size * 0.12), weight: .bold)).monospacedDigit().opacity(0.6)
            }
            GeometryReader { g in
                ZStack(alignment: .leading) {
                    Capsule().fill(Color.primary.opacity(0.14))
                    Capsule().fill(color).frame(width: g.size.width * min(max(v / 100, 0), 1))
                }
            }
            .frame(height: max(3, size * 0.09))
        }
    }
}

/// Linhas de baixando (verde) e enviando (azul) nas últimas medidas.
struct DockNetChart: View {
    let history: [DockNet]

    var body: some View {
        Canvas { ctx, size in
            guard history.count > 1 else { return }
            let top = max(1, history.map { max($0.down, $0.up) }.max() ?? 1)
            let lines: [(KeyPath<DockNet, Double>, Color)] = [(\DockNet.down, .green), (\DockNet.up, .blue)]
            for (key, color) in lines {
                var p = Path()
                for (i, n) in history.enumerated() {
                    let pt = CGPoint(x: CGFloat(i) / CGFloat(history.count - 1) * size.width, y: size.height - 1 - CGFloat(n[keyPath: key] / top) * (size.height - 2))
                    if i == 0 { p.move(to: pt) } else { p.addLine(to: pt) }
                }
                ctx.stroke(p, with: .color(color), style: StrokeStyle(lineWidth: 1.4, lineCap: .round, lineJoin: .round))
            }
        }
    }
}

/// Copo ou aquário enchendo até a meta do dia.
struct DockWaterFace: View {
    let fraction: Double
    let aquarium: Bool
    let ink: Color

    var body: some View {
        Canvas { ctx, size in
            let s = min(size.width, size.height) / 36
            let ox = (size.width - 36 * s) / 2, oy = (size.height - 36 * s) / 2
            func pt(_ x: Double, _ y: Double) -> CGPoint { CGPoint(x: ox + x * s, y: oy + y * s) }
            let f = min(max(fraction, 0), 1)
            let blue = Color(red: 0.2, green: 0.68, blue: 0.9)
            if aquarium {
                let bowl = Path(ellipseIn: CGRect(origin: pt(4.8, 6.8), size: CGSize(width: 26.4 * s, height: 26.4 * s)))
                let level = 32 - 22 * f
                ctx.drawLayer { l in
                    l.clip(to: bowl)
                    l.fill(Path(CGRect(origin: pt(0, level), size: CGSize(width: 36 * s, height: 40 * s))), with: .color(blue.opacity(0.85)))
                    if f > 0.2 {
                        let fx = 12 + 7 * f, fy = min(29, level + 7)
                        var fish = Path()
                        fish.move(to: pt(fx, fy))
                        fish.addQuadCurve(to: pt(fx + 8.5, fy), control: pt(fx + 4.2, fy - 3.4))
                        fish.addQuadCurve(to: pt(fx, fy), control: pt(fx + 4.2, fy + 3.4))
                        fish.move(to: pt(fx + 8.3, fy))
                        fish.addLine(to: pt(fx + 11.5, fy - 2.4))
                        fish.addLine(to: pt(fx + 11.5, fy + 2.4))
                        fish.closeSubpath()
                        l.fill(fish, with: .color(.orange))
                        l.fill(Path(ellipseIn: CGRect(origin: pt(fx + 1.5, fy - 1.2), size: CGSize(width: 1.4 * s, height: 1.4 * s))), with: .color(.black))
                    }
                }
                ctx.stroke(bowl, with: .color(ink.opacity(0.5)), lineWidth: 1.4 * s)
                var rim = Path()
                rim.move(to: pt(11, 7.2))
                rim.addLine(to: pt(25, 7.2))
                ctx.stroke(rim, with: .color(ink.opacity(0.5)), style: StrokeStyle(lineWidth: 1.4 * s, lineCap: .round))
            } else {
                var cup = Path()
                cup.move(to: pt(9, 5))
                cup.addLine(to: pt(27, 5))
                cup.addLine(to: pt(24.6, 31))
                cup.addQuadCurve(to: pt(22.6, 32.8), control: pt(24.4, 32.8))
                cup.addLine(to: pt(13.4, 32.8))
                cup.addQuadCurve(to: pt(11.4, 31), control: pt(11.6, 32.8))
                cup.closeSubpath()
                let level = 6 + 26 * (1 - f)
                ctx.drawLayer { l in
                    l.clip(to: cup)
                    l.fill(Path(CGRect(origin: pt(0, level), size: CGSize(width: 36 * s, height: 40 * s))), with: .color(blue))
                    l.fill(Path(CGRect(origin: pt(0, level), size: CGSize(width: 36 * s, height: 1.6 * s))), with: .color(Color(red: 0.5, green: 0.82, blue: 0.96)))
                }
                ctx.stroke(cup, with: .color(ink.opacity(0.55)), style: StrokeStyle(lineWidth: 1.4 * s, lineJoin: .round))
            }
        }
    }
}

/// Folhinha com o mês em cima e o dia embaixo.
struct DockDateBox: View {
    let date: Date
    let size: CGFloat

    var body: some View {
        VStack(spacing: 0) {
            Text(date, format: .dateTime.month(.abbreviated))
                .font(.system(size: max(6, size * 0.11), weight: .bold))
                .textCase(.uppercase)
                .foregroundStyle(.white)
                .frame(maxWidth: .infinity)
                .padding(.vertical, 1)
                .background(Color(red: 1, green: 0.23, blue: 0.19))
            Text(date, format: .dateTime.day())
                .font(.system(size: size * 0.3, weight: .medium))
                .monospacedDigit()
                .foregroundStyle(.black)
                .frame(maxHeight: .infinity)
        }
        .frame(width: size * 0.62, height: size * 0.7)
        .background(.white)
        .clipShape(RoundedRectangle(cornerRadius: size * 0.12, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: size * 0.12, style: .continuous).stroke(.black.opacity(0.15), lineWidth: 0.5))
    }
}

/// Um evento ou lembrete: quando (em destaque) e o quê.
struct DockEventText: View {
    let when: String
    let title: String
    var extra: String?
    let accent: Color
    let size: CGFloat

    var body: some View {
        VStack(alignment: .leading, spacing: 1) {
            Text(when).font(.system(size: max(6, size * 0.11), weight: .bold)).textCase(.uppercase).foregroundStyle(accent).lineLimit(1)
            Text(title).font(.system(size: max(7, size * 0.14), weight: .semibold)).lineLimit(2).fixedSize(horizontal: false, vertical: true)
            if let extra { Text(extra).font(.system(size: max(6, size * 0.11))).opacity(0.7).lineLimit(1) }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// "em 25 min", "às 14:30", "amanhã 9:00".
func dockWhen(_ date: Date, now: Date = Date()) -> String {
    let mins = Int((date.timeIntervalSince(now) / 60).rounded(.up))
    if mins <= 0 { return tr("agora") }
    if mins < 60 { return tr("em %@ min", "\(mins)") }
    let time = date.formatted(date: .omitted, time: .shortened)
    if Calendar.current.isDateInToday(date) { return tr("às %@", time) }
    if Calendar.current.isDateInTomorrow(date) { return tr("amanhã %@", time) }
    return date.formatted(.dateTime.weekday(.abbreviated)) + " " + time
}
