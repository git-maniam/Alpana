import Foundation
import CoreGraphics
// usage: mouse click X Y | mouse drag X0 Y0 X1 Y1 | mouse dclick X Y   (screen coordinates)
let a = CommandLine.arguments
func post(_ type: CGEventType, _ x: Double, _ y: Double, clicks: Int64 = 1) {
    let e = CGEvent(mouseEventSource: nil, mouseType: type, mouseCursorPosition: CGPoint(x: x, y: y), mouseButton: .left)!
    e.setIntegerValueField(.mouseEventClickState, value: clicks)
    e.post(tap: .cghidEventTap)
}
func move(_ x: Double, _ y: Double) { post(.mouseMoved, x, y); usleep(60_000) }
let n = a.dropFirst(2).map { Double($0)! }
switch a[1] {
case "click":
    move(n[0], n[1]); post(.leftMouseDown, n[0], n[1]); usleep(60_000); post(.leftMouseUp, n[0], n[1])
case "dclick":
    move(n[0], n[1])
    post(.leftMouseDown, n[0], n[1]); usleep(40_000); post(.leftMouseUp, n[0], n[1]); usleep(60_000)
    post(.leftMouseDown, n[0], n[1], clicks: 2); usleep(40_000); post(.leftMouseUp, n[0], n[1], clicks: 2)
case "drag":
    move(n[0], n[1]); post(.leftMouseDown, n[0], n[1]); usleep(80_000)
    for i in 1...12 { let t = Double(i)/12; post(.leftMouseDragged, n[0]+(n[2]-n[0])*t, n[1]+(n[3]-n[1])*t); usleep(30_000) }
    post(.leftMouseUp, n[2], n[3])
default: break
}
