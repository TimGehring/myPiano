// Standard-App für MIDI-Dateien (public.midi-audio, Endungen .mid und .midi) abfragen oder setzen.
//   swift default-app.swift                 → druckt die aktuelle Standard-App
//   swift default-app.swift /pfad/App.app   → setzt sie (wie Finder „Informationen → Öffnen mit
//                                             → Alle ändern…“)
import AppKit
import UniformTypeIdentifiers

let types = ["mid", "midi"].compactMap { UTType(filenameExtension: $0) }
let unique = Array(Set(types.map(\.identifier))).sorted().compactMap { UTType($0) }
let ws = NSWorkspace.shared
let args = CommandLine.arguments

if args.count > 1 {
    let app = URL(fileURLWithPath: args[1])
    var failed = false
    for type in unique {
        var done = false
        ws.setDefaultApplication(at: app, toOpen: type, completion: { error in
            if let error {
                FileHandle.standardError.write("\(type.identifier): \(error.localizedDescription)\n".data(using: .utf8)!)
                failed = true
            }
            done = true
        })
        // Der Handler kann auf dem Main-Thread ankommen: Run-Loop laufen lassen, bis er da ist.
        while !done { RunLoop.main.run(until: Date().addingTimeInterval(0.05)) }
    }
    if failed { exit(1) }
}
for type in unique {
    print("\(type.identifier): \(ws.urlForApplication(toOpen: type)?.path ?? "keine")")
}
