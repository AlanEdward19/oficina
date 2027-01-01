import AppKit
import SwiftUI

// MARK: Tour da primeira vez

/// Três passos sobre a Dock, numa instalação nova: estações, como deixar do seu
/// jeito e os widgets. Aparece uma vez; fechar ou pular conta como visto.
@MainActor
final class DockTour {
    private var panel: NSPanel?
    private let model = DockTourModel()

    /// Abre em cima da Dock (o retângulo é a janela dela, em coordenadas da tela).
    func start(above dock: NSRect) {
        guard panel == nil else { return }
        model.step = 0
        let p = NSPanel(contentRect: .zero, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
        p.isOpaque = false
        p.backgroundColor = .clear
        p.hasShadow = true
        p.level = .floating
        p.collectionBehavior = [.canJoinAllSpaces, .stationary, .ignoresCycle, .fullScreenAuxiliary]
        p.contentView = NSHostingView(rootView: DockTourCard(model: model) { [weak self] in self?.close() })
        let size = NSSize(width: 340, height: 180)
        p.setFrame(NSRect(x: dock.midX - size.width / 2, y: dock.maxY + 10, width: size.width, height: size.height), display: true)
        p.orderFrontRegardless()
        panel = p
    }

    func close() {
        panel?.orderOut(nil)
        panel = nil
    }
}

@MainActor
final class DockTourModel: ObservableObject {
    @Published var step = 0
}

private struct DockTourCard: View {
    @ObservedObject var model: DockTourModel
    let done: () -> Void

    private var steps: [(String, String, String)] {
        [
            ("square.stack.3d.up.fill", tr("Suas estações"), tr("Cada estação guarda os apps de um momento, como Trabalho e Pessoal. Troque com um clique ou com dois dedos no trackpad.")),
            ("hand.draw.fill", tr("Do seu jeito"), tr("Arraste apps para a Dock e para fora dela. Com o botão direito você troca o tema, os widgets e os ajustes.")),
            ("square.grid.2x2.fill", tr("Widgets"), tr("Clique num widget para abrir o painel dele. A Faísca fica de olho nos seus agentes e avisa quando eles precisam de você.")),
        ]
    }

    var body: some View {
        let step = steps[min(model.step, steps.count - 1)]
        let last = model.step >= steps.count - 1
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 8) {
                Image(systemName: step.0).font(.system(size: 18, weight: .semibold)).foregroundStyle(FaiscaAvatar.bodyColor)
                Text(step.1).font(.system(size: 15, weight: .bold))
                Spacer()
                Text("\(model.step + 1)/\(steps.count)").font(.system(size: 11)).foregroundStyle(.secondary).monospacedDigit()
            }
            Text(step.2).font(.system(size: 13)).fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
            HStack {
                if !last { Button(tr("Agora não"), action: done).buttonStyle(.plain).foregroundStyle(.secondary) }
                Spacer()
                Button(last ? tr("Pronto") : tr("Próximo")) {
                    if last { done() } else { withAnimation(.easeOut(duration: 0.18)) { model.step += 1 } }
                }
                .buttonStyle(.borderedProminent)
                .keyboardShortcut(.defaultAction)
            }
        }
        .padding(16)
        .frame(width: 340, height: 180)
        .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 18, style: .continuous))
    }
}
