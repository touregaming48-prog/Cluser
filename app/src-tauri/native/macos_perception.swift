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
    var repeatedLabelCounts: [String: Int] = [:]
    var sidebarTextCount = 0
    var mainTextCount = 0
    let maxNodes = filterLower.isEmpty ? 60 : 30
    let maxVisited = filterLower.isEmpty ? 450 : 600
    let deadline = Date().addingTimeInterval(0.45)

    func tryAddNode(_ el: AXUIElement, menuOnly: Bool) {
        if nodes.count >= maxNodes { return }
        let role = attrString(el, kAXRoleAttribute)
        let subrole = attrString(el, kAXSubroleAttribute)
        let isPassword = (subrole == "AXSecureTextField")

        guard let sRole = shortRole(role) else { return }
        if menuOnly && sRole != "menu" { return }

        let title = cleanText(attrString(el, kAXTitleAttribute))
        let desc = cleanText(attrString(el, kAXDescriptionAttribute))
        let placeholder = cleanText(attrString(el, "AXPlaceholderValue"))
        let help = cleanText(attrString(el, kAXHelpAttribute))
        let rawVal = isPassword ? "" : cleanText(attrString(el, kAXValueAttribute), maxLen: 100)

        let label = !title.isEmpty ? title : (!desc.isEmpty ? desc : (!placeholder.isEmpty ? placeholder : (!help.isEmpty ? help : rawVal)))
        var extraVal: String? = nil
        if !isPassword && !rawVal.isEmpty && rawVal != label {
            extraVal = rawVal
        }

        let matchesFilter = filterLower.isEmpty
            || label.lowercased().contains(filterLower)
            || (extraVal?.lowercased().contains(filterLower) ?? false)
            || sRole.contains(filterLower)

        guard matchesFilter && (!label.isEmpty || sRole == "input" || sRole == "edit") else { return }
        guard let rect = attrRect(el) else { return }

        // Éviter que la barre latérale ou les boutons répétitifs d'une table (ex: Apple Music / Mail)
        // ne saturent tout le budget de 60 nœuds avant le contenu principal et la barre de recherche.
        if filterLower.isEmpty {
            if sRole == "text" {
                let isSidebar = rect.origin.x < 210
                if isSidebar {
                    if sidebarTextCount >= 10 { return }
                    sidebarTextCount += 1
                } else {
                    if mainTextCount >= 22 { return }
                    mainTextCount += 1
                }
            } else if sRole == "btn" && !label.isEmpty {
                let rk = "\(sRole)|\(label.lowercased())"
                let count = (repeatedLabelCounts[rk] ?? 0) + 1
                repeatedLabelCounts[rk] = count
                if count > 4 { return }
            }
        }

        let key = "\(sRole)|\(label.lowercased())|\(Int(rect.origin.x / 6))|\(Int(rect.origin.y / 6))"
        if !seen.contains(key) {
            seen.insert(key)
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

    func walkBFS(roots: [AXUIElement], menuOnly: Bool) {
        var queue: [(AXUIElement, Int)] = roots.map { ($0, 0) }
        var head = 0
        var visited = 0

        while head < queue.count && nodes.count < maxNodes && visited < maxVisited {
            if visited % 32 == 0 && Date() > deadline { break }
            let (el, depth) = queue[head]
            head += 1
            visited += 1

            tryAddNode(el, menuOnly: menuOnly)
            if nodes.count >= maxNodes || depth >= 16 { continue }

            let children = attrChildren(el)
            // Limiter les très grosses listes/tables pour rester < 100 ms et visiter toute la fenêtre
            let limit = children.count > 40 ? 40 : children.count
            for idx in 0..<limit {
                queue.append((children[idx], depth + 1))
            }
        }
    }

    // 1) Vérifier si un menu contextuel (clic droit) est ouvert au niveau app
    for child in attrChildren(appEl) {
        if attrString(child, kAXRoleAttribute) == "AXMenu" {
            walkBFS(roots: [child], menuOnly: true)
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
                walkBFS(roots: [child], menuOnly: true)
                if !nodes.isEmpty {
                    return (winTitle.isEmpty ? "Menu contextuel" : winTitle, nodes, true)
                }
            }
        }

        // Prioriser l'élément actuellement focus (ex: champ de recherche actif) et la barre d'outils
        var priorityRoots: [AXUIElement] = []
        var focusedElRef: CFTypeRef?
        if AXUIElementCopyAttributeValue(appEl, kAXFocusedUIElementAttribute as CFString, &focusedElRef) == .success,
           let fEl = focusedElRef {
            priorityRoots.append(fEl as! AXUIElement)
        }
        var toolbarRef: CFTypeRef?
        if AXUIElementCopyAttributeValue(win, "AXToolbar" as CFString, &toolbarRef) == .success,
           let tb = toolbarRef {
            priorityRoots.append(tb as! AXUIElement)
        }
        priorityRoots.append(win)
        walkBFS(roots: priorityRoots, menuOnly: false)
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
