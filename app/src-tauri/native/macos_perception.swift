import Cocoa
import ApplicationServices
import Vision
import CoreGraphics

struct UiRect: Encodable {
    let x: Double
    let y: Double
    let w: Double
    let h: Double
}

struct UiNode: Encodable {
    let id: Int
    let role: String
    let name: String
    let value: String?
    let bounds: UiRect
}

struct SnapshotOutput: Encodable {
    let app: String
    let title: String
    let source: String
    let nodes: [UiNode]
}

func cleanText(_ raw: String, maxLen: Int = 80) -> String {
    let collapsed = raw
        .components(separatedBy: .whitespacesAndNewlines)
        .filter { !$0.isEmpty }
        .joined(separator: " ")
    if collapsed.count <= maxLen { return collapsed }
    return String(collapsed.prefix(maxLen))
}

func attrString(_ el: AXUIElement, _ key: String) -> String {
    var val: CFTypeRef?
    let err = AXUIElementCopyAttributeValue(el, key as CFString, &val)
    guard err == .success, let v = val else { return "" }
    if let s = v as? String { return s }
    if let n = v as? NSNumber { return n.stringValue }
    return ""
}

func attrRect(_ el: AXUIElement) -> CGRect? {
    var posRef: CFTypeRef?
    var szRef: CFTypeRef?
    guard AXUIElementCopyAttributeValue(el, kAXPositionAttribute as CFString, &posRef) == .success,
          AXUIElementCopyAttributeValue(el, kAXSizeAttribute as CFString, &szRef) == .success,
          let pVal = posRef, let sVal = szRef else {
        return nil
    }
    var pt = CGPoint.zero
    var sz = CGSize.zero
    guard AXValueGetValue(pVal as! AXValue, .cgPoint, &pt),
          AXValueGetValue(sVal as! AXValue, .cgSize, &sz) else {
        return nil
    }
    if sz.width < 4 || sz.height < 4 { return nil }
    return CGRect(origin: pt, size: sz)
}

func attrChildren(_ el: AXUIElement) -> [AXUIElement] {
    var ref: CFTypeRef?
    if AXUIElementCopyAttributeValue(el, kAXVisibleChildrenAttribute as CFString, &ref) == .success,
       let arr = ref as? [AXUIElement], !arr.isEmpty {
        return arr
    }
    if AXUIElementCopyAttributeValue(el, kAXChildrenAttribute as CFString, &ref) == .success,
       let arr = ref as? [AXUIElement] {
        return arr
    }
    return []
}

func shortRole(_ role: String) -> String? {
    switch role {
    case "AXButton", "AXMenuButton", "AXPopUpButton": return "btn"
    case "AXMenuItem": return "menu"
    case "AXTextField", "AXSearchField", "AXComboBox": return "input"
    case "AXTextArea": return "edit"
    case "AXCheckBox": return "chk"
    case "AXRadioButton": return "radio"
    case "AXTabButton": return "tab"
    case "AXLink", "AXHeading": return "link"
    case "AXStaticText": return "text"
    default: return nil
    }
}

func readAXNodes(appEl: AXUIElement, filterLower: String) -> (title: String, nodes: [UiNode], isContextMenu: Bool) {
    // Active l'accessibilité étendue pour Electron / Chromium si supporté
    AXUIElementSetAttributeValue(appEl, "AXManualAccessibility" as CFString, kCFBooleanTrue)
    AXUIElementSetAttributeValue(appEl, "AXEnhancedUserInterface" as CFString, kCFBooleanTrue)

    var winTitle = ""
    var nodes: [UiNode] = []
    var seen = Set<String>()
    var staticTextCount = 0
    let maxNodes = filterLower.isEmpty ? 60 : 30

    func walk(_ el: AXUIElement, depth: Int, menuOnly: Bool) {
        if depth > 18 || nodes.count >= maxNodes { return }
        let role = attrString(el, kAXRoleAttribute)
        let subrole = attrString(el, kAXSubroleAttribute)

        // Sécurité : masquer les champs mot de passe
        let isPassword = (subrole == "AXSecureTextField")

        if let sRole = shortRole(role) {
            if !menuOnly || sRole == "menu" {
                let title = cleanText(attrString(el, kAXTitleAttribute))
                let desc = cleanText(attrString(el, kAXDescriptionAttribute))
                let help = cleanText(attrString(el, kAXHelpAttribute))
                let rawVal = isPassword ? "" : cleanText(attrString(el, kAXValueAttribute), maxLen: 100)

                let label = !title.isEmpty ? title : (!desc.isEmpty ? desc : (!help.isEmpty ? help : rawVal))
                var extraVal: String? = nil
                if !isPassword && !rawVal.isEmpty && rawVal != label {
                    extraVal = rawVal
                }

                let matchesFilter = filterLower.isEmpty
                    || label.lowercased().contains(filterLower)
                    || (extraVal?.lowercased().contains(filterLower) ?? false)
                    || sRole.contains(filterLower)

                let textOk = (sRole != "text") || !filterLower.isEmpty || staticTextCount < 16

                if matchesFilter && textOk && (!label.isEmpty || sRole == "input" || sRole == "edit") {
                    if let rect = attrRect(el) {
                        let key = "\(sRole)|\(label.lowercased())|\(Int(rect.origin.x / 6))|\(Int(rect.origin.y / 6))"
                        if !seen.contains(key) {
                            seen.insert(key)
                            if sRole == "text" { staticTextCount += 1 }
                            nodes.append(UiNode(
                                id: nodes.count + 1,
                                role: sRole,
                                name: label,
                                value: extraVal,
                                bounds: UiRect(
                                    x: Double(rect.origin.x),
                                    y: Double(rect.origin.y),
                                    w: Double(rect.size.width),
                                    h: Double(rect.size.height)
                                )
                            ))
                        }
                    }
                }
            }
        }

        for child in attrChildren(el) {
            if nodes.count >= maxNodes { break }
            walk(child, depth: depth + 1, menuOnly: menuOnly)
        }
    }

    // 1) Vérifier si un menu contextuel (clic droit) est ouvert au niveau app
    for child in attrChildren(appEl) {
        if attrString(child, kAXRoleAttribute) == "AXMenu" {
            walk(child, depth: 0, menuOnly: true)
            if !nodes.isEmpty {
                return ("Menu contextuel", nodes, true)
            }
        }
    }

    // 2) Fenêtre active / première fenêtre visible
    var focusedWinRef: CFTypeRef?
    var targetWin: AXUIElement? = nil
    if AXUIElementCopyAttributeValue(appEl, kAXFocusedWindowAttribute as CFString, &focusedWinRef) == .success,
       let w = focusedWinRef {
        targetWin = (w as! AXUIElement)
    } else {
        var winsRef: CFTypeRef?
        if AXUIElementCopyAttributeValue(appEl, kAXWindowsAttribute as CFString, &winsRef) == .success,
           let wins = winsRef as? [AXUIElement], let first = wins.first {
            targetWin = first
        }
    }

    if let win = targetWin {
        winTitle = cleanText(attrString(win, kAXTitleAttribute))
        // Vérifier d'abord si la fenêtre contient un AXMenu contextuel ouvert
        for child in attrChildren(win) {
            if attrString(child, kAXRoleAttribute) == "AXMenu" {
                walk(child, depth: 0, menuOnly: true)
                if !nodes.isEmpty {
                    return (winTitle.isEmpty ? "Menu contextuel" : winTitle, nodes, true)
                }
            }
        }
        walk(win, depth: 0, menuOnly: false)
    }

    return (winTitle, nodes, false)
}

func runLocalOcr(pid: pid_t, filterLower: String) -> (title: String, nodes: [UiNode])? {
    guard let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] else {
        return nil
    }

    guard let win = list.first(where: {
        ($0[kCGWindowOwnerPID as String] as? Int32) == pid
        && (($0[kCGWindowBounds as String] as? [String: Any])?["Height"] as? Double ?? 0) > 80
        && (($0[kCGWindowBounds as String] as? [String: Any])?["Width"] as? Double ?? 0) > 80
    }),
    let wid = win[kCGWindowNumber as String] as? CGWindowID,
    let boundsDict = win[kCGWindowBounds as String] as? [String: Any],
    let wx = boundsDict["X"] as? Double,
    let wy = boundsDict["Y"] as? Double,
    let ww = boundsDict["Width"] as? Double,
    let wh = boundsDict["Height"] as? Double else {
        return nil
    }

    let winName = cleanText((win[kCGWindowName as String] as? String) ?? "")
    let tmpUrl = URL(fileURLWithPath: NSTemporaryDirectory())
        .appendingPathComponent("noname_ocr_\(ProcessInfo.processInfo.processIdentifier).png")
    defer { try? FileManager.default.removeItem(at: tmpUrl) }

    let proc = Process()
    proc.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
    proc.arguments = ["-x", "-o", "-l", String(wid), tmpUrl.path]
    do {
        try proc.run()
        proc.waitUntilExit()
    } catch {
        return nil
    }

    guard proc.terminationStatus == 0,
          let nsImg = NSImage(contentsOf: tmpUrl),
          let cgImg = nsImg.cgImage(forProposedRect: nil, context: nil, hints: nil) else {
        return nil
    }

    let req = VNRecognizeTextRequest()
    req.recognitionLevel = .accurate
    req.recognitionLanguages = ["fr-FR", "en-US"]
    req.usesLanguageCorrection = true

    let handler = VNImageRequestHandler(cgImage: cgImg, options: [:])
    do {
        try handler.perform([req])
    } catch {
        return nil
    }

    let observations = req.results ?? []
    var nodes: [UiNode] = []
    let maxNodes = filterLower.isEmpty ? 55 : 28

    for obs in observations {
        if nodes.count >= maxNodes { break }
        guard let top = obs.topCandidates(1).first else { continue }
        let txt = cleanText(top.string, maxLen: 75)
        if txt.isEmpty { continue }
        if !filterLower.isEmpty && !txt.lowercased().contains(filterLower) {
            continue
        }

        let bb = obs.boundingBox
        let sx = wx + bb.origin.x * ww
        let sy = wy + (1.0 - bb.origin.y - bb.size.height) * wh
        let sw = max(12.0, bb.size.width * ww)
        let sh = max(10.0, bb.size.height * wh)

        nodes.append(UiNode(
            id: nodes.count + 1,
            role: "ocr",
            name: txt,
            value: nil,
            bounds: UiRect(x: sx.rounded(), y: sy.rounded(), w: sw.rounded(), h: sh.rounded())
        ))
    }

    return (winName, nodes)
}

// --- Point d'entrée ---
let envFilter = ProcessInfo.processInfo.environment["NONAME_UI_FILTER"] ?? ""
var filterRaw = envFilter
var forceOcr = false

var i = 1
let args = CommandLine.arguments
while i < args.count {
    if args[i] == "--filter", i + 1 < args.count {
        filterRaw = args[i + 1]
        i += 2
    } else if args[i] == "--force-ocr" {
        forceOcr = true
        i += 1
    } else {
        i += 1
    }
}
let filterLower = filterRaw.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()

guard let frontApp = NSWorkspace.shared.frontmostApplication else {
    let empty = SnapshotOutput(app: "", title: "", source: "none", nodes: [])
    if let data = try? JSONEncoder().encode(empty), let str = String(data: data, encoding: .utf8) {
        print(str)
    }
    exit(0)
}

let appName = frontApp.localizedName ?? "macOS"
let pid = frontApp.processIdentifier
let appEl = AXUIElementCreateApplication(pid)

var outTitle = ""
var outSource = "ax"
var outNodes: [UiNode] = []

if !forceOcr {
    let ax = readAXNodes(appEl: appEl, filterLower: filterLower)
    outTitle = ax.title
    outNodes = ax.nodes
    if ax.isContextMenu {
        outSource = "ax-menu"
    }
}

// Étage 3 : Fallback OCR local Apple Vision (0 token image envoyé au LLM !)
// Déclenché automatiquement si l'app (ex: Discord, Electron, Spotify) ne renvoie pas d'arbre AX exploitable.
if forceOcr || (outSource != "ax-menu" && (outNodes.count < 3 || (!filterLower.isEmpty && outNodes.isEmpty))) {
    if let ocr = runLocalOcr(pid: pid, filterLower: filterLower), !ocr.nodes.isEmpty {
        if outTitle.isEmpty { outTitle = ocr.title }
        outNodes = ocr.nodes
        outSource = "ocr"
    }
}

let result = SnapshotOutput(app: appName, title: outTitle, source: outSource, nodes: outNodes)
if let data = try? JSONEncoder().encode(result), let str = String(data: data, encoding: .utf8) {
    print(str)
}
