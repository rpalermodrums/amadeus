import AppKit
import AVFoundation
import CoreMIDI
import Foundation

// MARK: - MIDI & Local Synth Output

final class MidiAndAudioOut {
    private var midiClient = MIDIClientRef()
    private var midiSource = MIDIEndpointRef()
    private let audioEngine = AVAudioEngine()
    private let sampler = AVAudioUnitSampler()
    private var synthReady = false
    var localSynthEnabled = true

    init() {
        let clientStatus = MIDIClientCreate("AmadeusPushPadClient" as CFString, nil, nil, &midiClient)
        if clientStatus == noErr {
            MIDISourceCreate(midiClient, "Amadeus Push Pad" as CFString, &midiSource)
        }
        setupAudio()
    }

    private func setupAudio() {
        audioEngine.attach(sampler)
        audioEngine.connect(sampler, to: audioEngine.mainMixerNode, format: nil)
        let dlsPath = "/System/Library/Components/CoreAudio.component/Contents/Resources/gs_instruments.dls"
        if FileManager.default.fileExists(atPath: dlsPath) {
            let url = URL(fileURLWithPath: dlsPath)
            try? sampler.loadSoundBankInstrument(
                at: url,
                program: 0, // Acoustic Grand Piano
                bankMSB: UInt8(kAUSampler_DefaultMelodicBankMSB),
                bankLSB: UInt8(kAUSampler_DefaultBankLSB)
            )
        }
        do {
            try audioEngine.start()
            synthReady = true
        } catch {
            synthReady = false
        }
    }

    func noteOn(_ note: UInt8, velocity: UInt8) {
        sendMidi3(status: 0x90, data1: note, data2: velocity)
        if localSynthEnabled && synthReady {
            sampler.startNote(note, withVelocity: velocity, onChannel: 0)
        }
    }

    func noteOff(_ note: UInt8) {
        sendMidi3(status: 0x80, data1: note, data2: 0)
        if synthReady {
            sampler.stopNote(note, onChannel: 0)
        }
    }

    private func sendMidi3(status: UInt8, data1: UInt8, data2: UInt8) {
        guard midiSource != 0 else { return }
        var packetList = MIDIPacketList()
        let bytes: [UInt8] = [status, data1, data2]
        let packet = MIDIPacketListInit(&packetList)
        MIDIPacketListAdd(&packetList, MemoryLayout<MIDIPacketList>.size, packet, 0, bytes.count, bytes)
        MIDIReceived(midiSource, &packetList)
    }
}

// MARK: - Key Mapping

struct KeyCoord {
    let row: Int
    let col: Int
    let keyLabel: String
}

let pushKeyMap: [UInt16: KeyCoord] = [
    // Bottom row (row 0): Z X C V B N M , . /
    6:  KeyCoord(row: 0, col: 0, keyLabel: "Z"),
    7:  KeyCoord(row: 0, col: 1, keyLabel: "X"),
    8:  KeyCoord(row: 0, col: 2, keyLabel: "C"),
    9:  KeyCoord(row: 0, col: 3, keyLabel: "V"),
    11: KeyCoord(row: 0, col: 4, keyLabel: "B"),
    45: KeyCoord(row: 0, col: 5, keyLabel: "N"),
    46: KeyCoord(row: 0, col: 6, keyLabel: "M"),
    43: KeyCoord(row: 0, col: 7, keyLabel: ","),
    47: KeyCoord(row: 0, col: 8, keyLabel: "."),
    44: KeyCoord(row: 0, col: 9, keyLabel: "/"),
    // Home row (row 1): A S D F G H J K L ;
    0:  KeyCoord(row: 1, col: 0, keyLabel: "A"),
    1:  KeyCoord(row: 1, col: 1, keyLabel: "S"),
    2:  KeyCoord(row: 1, col: 2, keyLabel: "D"),
    3:  KeyCoord(row: 1, col: 3, keyLabel: "F"),
    5:  KeyCoord(row: 1, col: 4, keyLabel: "G"),
    4:  KeyCoord(row: 1, col: 5, keyLabel: "H"),
    38: KeyCoord(row: 1, col: 6, keyLabel: "J"),
    40: KeyCoord(row: 1, col: 7, keyLabel: "K"),
    37: KeyCoord(row: 1, col: 8, keyLabel: "L"),
    41: KeyCoord(row: 1, col: 9, keyLabel: ";"),
    // Top row (row 2): Q W E R T Y U I O P
    12: KeyCoord(row: 2, col: 0, keyLabel: "Q"),
    13: KeyCoord(row: 2, col: 1, keyLabel: "W"),
    14: KeyCoord(row: 2, col: 2, keyLabel: "E"),
    15: KeyCoord(row: 2, col: 3, keyLabel: "R"),
    17: KeyCoord(row: 2, col: 4, keyLabel: "T"),
    16: KeyCoord(row: 2, col: 5, keyLabel: "Y"),
    32: KeyCoord(row: 2, col: 6, keyLabel: "U"),
    34: KeyCoord(row: 2, col: 7, keyLabel: "I"),
    31: KeyCoord(row: 2, col: 8, keyLabel: "O"),
    35: KeyCoord(row: 2, col: 9, keyLabel: "P"),
]

let rowKeyLabels: [[String]] = [
    ["Z", "X", "C", "V", "B", "N", "M", ",", ".", "/"],
    ["A", "S", "D", "F", "G", "H", "J", "K", "L", ";"],
    ["Q", "W", "E", "R", "T", "Y", "U", "I", "O", "P"],
]

// MARK: - C String Helper

func readCString(_ body: (UnsafeMutablePointer<CChar>, Int) -> Void) -> String {
    var buf = [CChar](repeating: 0, count: 64)
    body(&buf, buf.count)
    return String(cString: buf)
}

// MARK: - Trackpad 3x3 Voicing Grid View

final class TrackpadGridView: NSView {
    var engine: OpaquePointer?
    var activeCell: (Int, Int)?
    var onCellChange: ((Int, Int)?) -> Void = { _ in }

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        allowedTouchTypes = [.indirect]
        wantsRestingTouches = false
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override var acceptsFirstResponder: Bool { true }

    private func cellFromNormalized(x: CGFloat, y: CGFloat) -> (Int, Int) {
        let col = min(2, max(0, Int(x * 3.0)))
        let row = min(2, max(0, 2 - Int(y * 3.0)))
        return (row, col)
    }

    private func handleIndirectTouches(_ event: NSEvent) {
        let touches = event.touches(matching: [.began, .moved, .stationary], in: self)
        if let first = touches.first {
            let pos = first.normalizedPosition
            let cell = cellFromNormalized(x: pos.x, y: pos.y)
            if activeCell?.0 != cell.0 || activeCell?.1 != cell.1 {
                activeCell = cell
                onCellChange(cell)
                needsDisplay = true
            }
        } else {
            if activeCell != nil {
                activeCell = nil
                onCellChange(nil)
                needsDisplay = true
            }
        }
    }

    override func touchesBegan(with event: NSEvent) { handleIndirectTouches(event) }
    override func touchesMoved(with event: NSEvent) { handleIndirectTouches(event) }
    override func touchesEnded(with event: NSEvent) { handleIndirectTouches(event) }
    override func touchesCancelled(with event: NSEvent) { handleIndirectTouches(event) }

    private func handleMouse(_ event: NSEvent) {
        let pt = convert(event.locationInWindow, from: nil)
        guard bounds.contains(pt) else { return }
        let nx = pt.x / max(1, bounds.width)
        let ny = pt.y / max(1, bounds.height)
        let cell = cellFromNormalized(x: nx, y: ny)
        if activeCell?.0 != cell.0 || activeCell?.1 != cell.1 {
            activeCell = cell
            onCellChange(cell)
            needsDisplay = true
        }
    }

    override func mouseDown(with event: NSEvent) { handleMouse(event) }
    override func mouseDragged(with event: NSEvent) { handleMouse(event) }
    override func mouseUp(with event: NSEvent) {
        activeCell = nil
        onCellChange(nil)
        needsDisplay = true
    }

    override func draw(_ dirtyRect: NSRect) {
        super.draw(dirtyRect)
        let gap: CGFloat = 8
        let cellW = (bounds.width - gap * 2) / 3.0
        let cellH = (bounds.height - gap * 2) / 3.0

        for r in 0..<3 {
            for c in 0..<3 {
                let drawY = CGFloat(2 - r) * (cellH + gap)
                let drawX = CGFloat(c) * (cellW + gap)
                let rect = NSRect(x: drawX, y: drawY, width: cellW, height: cellH)
                let isActive = activeCell?.0 == r && activeCell?.1 == c

                let bg: NSColor = isActive
                    ? NSColor(calibratedRed: 0.96, green: 0.56, blue: 0.18, alpha: 0.95)
                    : NSColor(calibratedWhite: 0.16, alpha: 1.0)
                bg.setFill()
                let path = NSBezierPath(roundedRect: rect, xRadius: 8, yRadius: 8)
                path.fill()

                let borderColor: NSColor = isActive ? .white : NSColor(calibratedWhite: 0.30, alpha: 1.0)
                borderColor.setStroke()
                path.lineWidth = isActive ? 2.0 : 1.0
                path.stroke()

                let label = readCString { buf, cap in
                    amadeus_pad_voicing_label(r, c, buf, cap)
                }
                let coords = "r\(r + 1)c\(c + 1)"

                let titleAttrs: [NSAttributedString.Key: Any] = [
                    .font: NSFont.systemFont(ofSize: 13, weight: .semibold),
                    .foregroundColor: isActive ? NSColor.black : NSColor.white,
                ]
                let subAttrs: [NSAttributedString.Key: Any] = [
                    .font: NSFont.monospacedSystemFont(ofSize: 10, weight: .regular),
                    .foregroundColor: isActive ? NSColor.black.withAlphaComponent(0.75) : NSColor(calibratedWhite: 0.65, alpha: 1.0),
                ]
                (label as NSString).draw(at: NSPoint(x: rect.minX + 10, y: rect.midY - 2), withAttributes: titleAttrs)
                (coords as NSString).draw(at: NSPoint(x: rect.minX + 10, y: rect.minY + 8), withAttributes: subAttrs)
            }
        }
    }
}

// MARK: - Push QWERTY Grid View

final class PushGridView: NSView {
    var engine: OpaquePointer?
    var activeCoords: Set<String> = []

    override func draw(_ dirtyRect: NSRect) {
        super.draw(dirtyRect)
        guard let engine = engine else { return }

        let gap: CGFloat = 6
        let cellW = (bounds.width - gap * 9) / 10.0
        let cellH = (bounds.height - gap * 2) / 3.0

        for r in 0..<3 {
            for c in 0..<10 {
                let x = CGFloat(c) * (cellW + gap) + CGFloat(r) * 6.0
                let y = CGFloat(r) * (cellH + gap)
                let rect = NSRect(x: x, y: y, width: cellW - 4, height: cellH)

                var degree: Int32 = 1
                let noteLabel = readCString { buf, cap in
                    _ = amadeus_pad_key_info(engine, r, c, buf, cap, &degree)
                }
                let isTonic = (degree == 1)
                let isPressed = activeCoords.contains("\(r):\(c)")

                let bg: NSColor
                if isPressed {
                    bg = NSColor(calibratedRed: 0.25, green: 0.85, blue: 0.55, alpha: 1.0)
                } else if isTonic {
                    bg = NSColor(calibratedRed: 0.20, green: 0.42, blue: 0.78, alpha: 0.9)
                } else {
                    bg = NSColor(calibratedWhite: 0.18, alpha: 1.0)
                }
                bg.setFill()
                let path = NSBezierPath(roundedRect: rect, xRadius: 6, yRadius: 6)
                path.fill()

                let keyChar = rowKeyLabels[r][c]
                let keyAttrs: [NSAttributedString.Key: Any] = [
                    .font: NSFont.monospacedSystemFont(ofSize: 10, weight: .bold),
                    .foregroundColor: isPressed ? NSColor.black : NSColor(calibratedWhite: 0.72, alpha: 1.0),
                ]
                let noteAttrs: [NSAttributedString.Key: Any] = [
                    .font: NSFont.systemFont(ofSize: 13, weight: .bold),
                    .foregroundColor: isPressed ? NSColor.black : NSColor.white,
                ]
                (keyChar as NSString).draw(at: NSPoint(x: rect.minX + 6, y: rect.maxY - 16), withAttributes: keyAttrs)
                (noteLabel as NSString).draw(at: NSPoint(x: rect.minX + 6, y: rect.minY + 8), withAttributes: noteAttrs)
            }
        }
    }
}

// MARK: - App Delegate

final class AppDelegate: NSObject, NSApplicationDelegate {
    private var window: NSWindow!
    private var engine: OpaquePointer!
    private let midiOut = MidiAndAudioOut()

    private var statusLabel: NSTextField!
    private var helpLabel: NSTextField!
    private var synthButton: NSButton!
    private var soloButton: NSButton!
    private var pushGridView: PushGridView!
    private var trackpadGridView: TrackpadGridView!

    private var activeKeyNotes: [UInt16: UInt8] = [:]
    private var activeVoicingNotes: [UInt8] = []
    private var soloPlaying = false
    private var soloGeneration = 0
    private var activeSoloNotes: [UInt8] = []
    private var leftShiftDown = false
    private var rightShiftDown = false

    func applicationDidFinishLaunching(_ notification: Notification) {
        engine = amadeus_pad_new()

        let args = CommandLine.arguments
        if let idx = args.firstIndex(of: "--key"), idx + 1 < args.count {
            let keyMap: [String: Int32] = [
                "C": 0, "C#": 1, "DB": 1, "D": 2, "D#": 3, "EB": 3,
                "E": 4, "F": 5, "F#": 6, "GB": 6, "G": 7, "G#": 8,
                "AB": 8, "A": 9, "A#": 10, "BB": 10, "B": 11,
            ]
            let scaleNames = [
                "major", "bebop_major", "bebop_dominant", "bebop_minor", "minor",
                "dorian", "mixolydian", "lydian", "phrygian", "locrian",
                "melodic_minor", "harmonic_minor", "major_pentatonic", "minor_pentatonic", "blues",
            ]
            let keyStr = args[idx + 1].uppercased()
            let scaleIdx: Int = {
                if let sIdx = args.firstIndex(of: "--scale"), sIdx + 1 < args.count {
                    let raw = args[sIdx + 1]
                    if let v = Int(raw) {
                        return max(0, v)
                    }
                    if let named = scaleNames.firstIndex(of: raw.lowercased()) {
                        return named
                    }
                }
                return 0
            }()
            if let semi = keyMap[keyStr] {
                amadeus_pad_set_key_and_scale(engine, semi, scaleIdx)
            }
        }

        let contentRect = NSRect(x: 0, y: 0, width: 780, height: 560)
        window = NSWindow(
            contentRect: contentRect,
            styleMask: [.titled, .closable, .miniaturizable],
            backing: .buffered,
            defer: false
        )
        window.title = "Amadeus Push Pad — Scale Grid & Trackpad Voicings"
        window.backgroundColor = NSColor(calibratedWhite: 0.10, alpha: 1.0)
        window.center()

        let root = NSView(frame: contentRect)
        window.contentView = root

        statusLabel = NSTextField(labelWithString: "")
        statusLabel.frame = NSRect(x: 20, y: 506, width: 450, height: 34)
        statusLabel.font = NSFont.monospacedSystemFont(ofSize: 15, weight: .bold)
        statusLabel.textColor = .white
        root.addSubview(statusLabel)

        soloButton = NSButton(title: "Play Bebop Solo (Space)", target: self, action: #selector(toggleSolo))
        soloButton.frame = NSRect(x: 472, y: 510, width: 158, height: 28)
        soloButton.bezelStyle = .rounded
        root.addSubview(soloButton)

        synthButton = NSButton(title: "Local Synth: ON", target: self, action: #selector(toggleSynth))
        synthButton.frame = NSRect(x: 636, y: 510, width: 124, height: 28)
        synthButton.bezelStyle = .rounded
        root.addSubview(synthButton)

        helpLabel = NSTextField(labelWithString: "L-Shift / R-Shift: ±1 Semitone   |   1 / =: ±1 Octave   |   5 / 6: Velocity ±10   |   Tab: Scale   |   [ / ]: Chord   |   7: 7th/Triad")
        helpLabel.frame = NSRect(x: 20, y: 480, width: 740, height: 20)
        helpLabel.font = NSFont.systemFont(ofSize: 11, weight: .medium)
        helpLabel.textColor = NSColor(calibratedWhite: 0.68, alpha: 1.0)
        root.addSubview(helpLabel)

        pushGridView = PushGridView(frame: NSRect(x: 20, y: 248, width: 740, height: 218))
        pushGridView.engine = engine
        root.addSubview(pushGridView)

        let tpTitle = NSTextField(labelWithString: "Trackpad 3×3 Chord Voicing Grid (Touch trackpad or click/drag cells)")
        tpTitle.frame = NSRect(x: 20, y: 216, width: 740, height: 20)
        tpTitle.font = NSFont.systemFont(ofSize: 12, weight: .semibold)
        tpTitle.textColor = NSColor(calibratedWhite: 0.80, alpha: 1.0)
        root.addSubview(tpTitle)

        trackpadGridView = TrackpadGridView(frame: NSRect(x: 20, y: 20, width: 740, height: 188))
        trackpadGridView.engine = engine
        trackpadGridView.onCellChange = { [weak self] cell in
            self?.handleVoicingCellChange(cell)
        }
        root.addSubview(trackpadGridView)

        refreshUI()
        installKeyboardMonitors()

        window.makeKeyAndOrderFront(nil)
        window.makeFirstResponder(trackpadGridView)
        NSApp.activate(ignoringOtherApps: true)
    }

    func applicationDidResignActive(_ notification: Notification) {
        releaseAllNotes()
        pushGridView.activeCoords.removeAll()
        trackpadGridView.activeCell = nil
        refreshUI()
    }

    func applicationWillTerminate(_ notification: Notification) {
        releaseAllNotes()
        if let engine = engine {
            amadeus_pad_free(engine)
            self.engine = nil
        }
    }

    @objc private func toggleSynth() {
        midiOut.localSynthEnabled.toggle()
        synthButton.title = midiOut.localSynthEnabled ? "Local Synth: ON" : "Local Synth: OFF"
    }

    @objc private func toggleSolo() {
        if soloPlaying {
            stopSolo()
        } else {
            startSolo()
        }
    }

    private func stopSolo() {
        soloPlaying = false
        soloGeneration += 1
        for note in activeSoloNotes { midiOut.noteOff(note) }
        activeSoloNotes.removeAll()
        soloButton.title = "Play Bebop Solo (Space)"
    }

    private func startSolo() {
        stopSolo()
        soloPlaying = true
        let gen = soloGeneration
        soloButton.title = "Stop Solo (Space)"

        // ~89 BPM swung 12/8 G Bebop Major solo for the 00:50-01:14 vocal-hum solo break
        // (startSec, durationSec, midiNote, velocity)
        let events: [(Double, Double, UInt8, UInt8)] = [
            // Pickup into Bar 1 (Gmaj7)
            (0.00, 0.22, 62, 82), (0.24, 0.22, 64, 88), (0.48, 0.22, 66, 94),
            (0.72, 0.55, 67, 102), (1.35, 0.35, 71, 98), (1.75, 0.35, 74, 104),
            // Bar 2 (Am7 -> D7) with G Bebop #5 (D#5 = 75) passing tone
            (2.15, 0.22, 75, 100), (2.40, 0.22, 76, 106), (2.65, 0.22, 74, 96),
            (2.90, 0.22, 72, 94), (3.15, 0.35, 69, 92), (3.55, 0.35, 66, 90),
            (3.95, 0.65, 67, 100),
            // Bar 3-4 (G6 -> G7)
            (4.90, 0.22, 71, 94), (5.15, 0.22, 74, 100), (5.40, 0.45, 77, 108),
            (5.90, 0.22, 76, 98), (6.15, 0.22, 74, 94), (6.40, 0.22, 71, 90),
            (6.65, 0.65, 67, 96),
            // Bar 5-6 (Cmaj7 -> Cm6)
            (7.60, 0.22, 64, 88), (7.85, 0.22, 67, 94), (8.10, 0.22, 71, 98),
            (8.35, 0.40, 72, 104), (8.80, 0.22, 76, 106), (9.05, 0.22, 74, 98),
            (9.30, 0.22, 72, 94), (9.55, 0.35, 69, 92), (9.95, 0.45, 63, 98),
            (10.45, 0.55, 67, 96),
            // Bar 7-8 (Gmaj7 -> Em7 -> Am7 -> D7 -> G6)
            (11.30, 0.22, 71, 96), (11.55, 0.22, 74, 102), (11.80, 0.22, 76, 106),
            (12.05, 0.22, 75, 100), (12.30, 0.22, 74, 98), (12.55, 0.22, 71, 94),
            (12.80, 0.22, 69, 90), (13.05, 0.22, 66, 88), (13.30, 0.90, 67, 102),
        ]

        for (start, dur, note, vel) in events {
            DispatchQueue.main.asyncAfter(deadline: .now() + start) { [weak self] in
                guard let self = self, self.soloPlaying, self.soloGeneration == gen else { return }
                self.midiOut.noteOn(note, velocity: vel)
                self.activeSoloNotes.append(note)
            }
            DispatchQueue.main.asyncAfter(deadline: .now() + start + dur) { [weak self] in
                guard let self = self, self.soloGeneration == gen else { return }
                self.midiOut.noteOff(note)
                self.activeSoloNotes.removeAll { $0 == note }
            }
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + 14.3) { [weak self] in
            guard let self = self, self.soloGeneration == gen else { return }
            self.stopSolo()
        }
    }

    private func releaseAllNotes() {
        stopSolo()
        for note in activeKeyNotes.values { midiOut.noteOff(note) }
        activeKeyNotes.removeAll()
        for note in activeVoicingNotes { midiOut.noteOff(note) }
        activeVoicingNotes.removeAll()
    }

    private func handleVoicingCellChange(_ cell: (Int, Int)?) {
        for note in activeVoicingNotes {
            midiOut.noteOff(note)
        }
        activeVoicingNotes.removeAll()

        guard let (row, col) = cell else { return }
        var notes = [UInt8](repeating: 0, count: 16)
        let count = amadeus_pad_voicing_notes(engine, row, col, &notes, notes.count)
        let state = amadeus_pad_get_state(engine)
        let vel = UInt8(clamping: state.velocity)
        for i in 0..<count {
            let n = notes[i]
            midiOut.noteOn(n, velocity: vel)
            activeVoicingNotes.append(n)
        }
    }

    private func refreshUI() {
        if let cell = trackpadGridView.activeCell {
            handleVoicingCellChange(cell)
        }
        let state = amadeus_pad_get_state(engine)
        let tonic = readCString { buf, cap in amadeus_pad_tonic_name(engine, buf, cap) }
        let scale = readCString { buf, cap in amadeus_pad_scale_name(engine, buf, cap) }
        let chord = readCString { buf, cap in amadeus_pad_chord_name(engine, buf, cap) }
        statusLabel.stringValue = "Key: \(tonic) \(scale)   |   Chord: \(chord)   |   Oct: \(state.octave)   |   Vel: \(state.velocity)"
        pushGridView.needsDisplay = true
        trackpadGridView.needsDisplay = true
    }

    private func installKeyboardMonitors() {
        NSEvent.addLocalMonitorForEvents(matching: [.keyDown, .keyUp, .flagsChanged]) { [weak self] event in
            guard let self = self else { return event }
            switch event.type {
            case .flagsChanged:
                let shiftHeld = event.modifierFlags.contains(.shift)
                if event.keyCode == 56 { // Left Shift
                    if shiftHeld && !self.leftShiftDown {
                        self.leftShiftDown = true
                        amadeus_pad_transpose(self.engine, -1)
                        self.refreshUI()
                    } else if !shiftHeld {
                        self.leftShiftDown = false
                    }
                } else if event.keyCode == 60 { // Right Shift
                    if shiftHeld && !self.rightShiftDown {
                        self.rightShiftDown = true
                        amadeus_pad_transpose(self.engine, 1)
                        self.refreshUI()
                    } else if !shiftHeld {
                        self.rightShiftDown = false
                    }
                }
                return event

            case .keyDown:
                if event.isARepeat { return nil }
                switch event.keyCode {
                case 18: // 1 -> octave down
                    amadeus_pad_shift_octave(self.engine, -1)
                    self.refreshUI()
                    return nil
                case 24: // = -> octave up
                    amadeus_pad_shift_octave(self.engine, 1)
                    self.refreshUI()
                    return nil
                case 23: // 5 -> velocity down
                    amadeus_pad_shift_velocity(self.engine, -10)
                    self.refreshUI()
                    return nil
                case 22: // 6 -> velocity up
                    amadeus_pad_shift_velocity(self.engine, 10)
                    self.refreshUI()
                    return nil
                case 48: // Tab -> cycle scale
                    amadeus_pad_cycle_scale(self.engine, event.modifierFlags.contains(.shift) ? -1 : 1)
                    self.refreshUI()
                    return nil
                case 33: // [ -> prev chord degree
                    amadeus_pad_cycle_chord(self.engine, -1)
                    self.refreshUI()
                    return nil
                case 30: // ] -> next chord degree
                    amadeus_pad_cycle_chord(self.engine, 1)
                    self.refreshUI()
                    return nil
                case 26: // 7 -> toggle 7th / triad
                    amadeus_pad_toggle_seventh(self.engine)
                    self.refreshUI()
                    return nil
                case 49: // Space -> play/stop bebop solo
                    self.toggleSolo()
                    return nil
                default:
                    if let coord = pushKeyMap[event.keyCode] {
                        let midi = amadeus_pad_key_info(self.engine, coord.row, coord.col, nil, 0, nil)
                        if midi >= 0 {
                            if let prev = self.activeKeyNotes.removeValue(forKey: event.keyCode) {
                                self.midiOut.noteOff(prev)
                            }
                            let note = UInt8(midi)
                            let vel = UInt8(clamping: amadeus_pad_get_state(self.engine).velocity)
                            self.activeKeyNotes[event.keyCode] = note
                            self.midiOut.noteOn(note, velocity: vel)
                            self.pushGridView.activeCoords.insert("\(coord.row):\(coord.col)")
                            self.pushGridView.needsDisplay = true
                        }
                        return nil
                    }
                }
                return event

            case .keyUp:
                if let note = self.activeKeyNotes.removeValue(forKey: event.keyCode) {
                    self.midiOut.noteOff(note)
                    if let coord = pushKeyMap[event.keyCode] {
                        self.pushGridView.activeCoords.remove("\(coord.row):\(coord.col)")
                        self.pushGridView.needsDisplay = true
                    }
                    return nil
                }
                return event

            default:
                return event
            }
        }
    }
}

// MARK: - Entry Point

let app = NSApplication.shared
app.setActivationPolicy(.regular)
let delegate = AppDelegate()
app.delegate = delegate
app.run()
