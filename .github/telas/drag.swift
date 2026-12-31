// Arrasta com o botão esquerdo de x1 y1 até x2 y2 (pontos da tela principal,
// origem no alto). Uso: drag x1 y1 x2 y2
import CoreGraphics
import Foundation
let a = CommandLine.arguments.dropFirst().compactMap(Double.init)
guard a.count == 4 else { exit(1) }
let from = CGPoint(x: a[0], y: a[1]), to = CGPoint(x: a[2], y: a[3])
func post(_ type: CGEventType, _ p: CGPoint) {
    CGEvent(mouseEventSource: nil, mouseType: type, mouseCursorPosition: p, mouseButton: .left)?.post(tap: .cghidEventTap)
}
CGWarpMouseCursorPosition(from)
post(.mouseMoved, from)
usleep(400_000)
post(.leftMouseDown, from)
usleep(300_000)
for i in 1...40 {
    let t = Double(i) / 40
    post(.leftMouseDragged, CGPoint(x: from.x + (to.x - from.x) * t, y: from.y + (to.y - from.y) * t))
    usleep(25_000)
}
usleep(400_000)
post(.leftMouseUp, to)
