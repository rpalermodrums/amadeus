// Zero-COOP/COEP AudioWorkletProcessor hosting the pure-Rust C-ABI `amadeus_worklet.wasm` v2 6-bus synth.
class AmadeusSynthProcessor extends AudioWorkletProcessor {
  constructor() {
    super();
    this.wasm = null;
    this.leftView = null;
    this.rightView = null;
    this.ready = false;
    this.peakTick = 0;

    this.port.onmessage = async (ev) => {
      const msg = ev.data;
      if (!msg || typeof msg !== "object") return;
      if (msg.type === "wasm" && msg.bytes) {
        try {
          const { instance } = await WebAssembly.instantiate(msg.bytes, {});
          const e = instance.exports;
          e.init(sampleRate);
          this.wasm = e;
          this.leftView = new Float32Array(e.memory.buffer, e.out_left_ptr(), 128);
          this.rightView = new Float32Array(e.memory.buffer, e.out_right_ptr(), 128);
          this.ready = true;
          this.port.postMessage({ type: "ready", sampleRate });
        } catch (err) {
          this.port.postMessage({ type: "error", message: String(err) });
        }
        return;
      }
      if (!this.ready || !this.wasm) return;
      const e = this.wasm;
      switch (msg.type) {
        // v1 commands (both snake_case & camelCase for seamless compatibility)
        case "note_on":
        case "noteOn":
          e.note_on((msg.midi ?? 60) >>> 0, Number(msg.velocity ?? 0.8));
          break;
        case "note_on_hz":
        case "noteOnHz":
          e.note_on_hz(
            (msg.tag ?? 0) >>> 0,
            Number(msg.freq_hz ?? msg.hz ?? 440),
            Number(msg.velocity ?? 0.8),
          );
          break;
        case "note_off":
        case "noteOff":
          e.note_off((msg.tag ?? msg.midi ?? 0) >>> 0);
          break;
        case "sustain":
          e.set_sustain(msg.down ? 1 : 0);
          break;
        case "patch":
          e.set_patch((msg.patch_id ?? msg.patch ?? 0) >>> 0);
          break;
        case "panic":
          e.panic();
          break;

        // v2 6-bus commands
        case "busNoteOn":
          if (typeof e.bus_note_on === "function") {
            e.bus_note_on((msg.bus ?? 0) >>> 0, (msg.midi ?? 60) >>> 0, Number(msg.velocity ?? 0.8));
          }
          break;
        case "busNoteOnHz":
          if (typeof e.bus_note_on_hz === "function") {
            e.bus_note_on_hz(
              (msg.bus ?? 0) >>> 0,
              (msg.tag ?? 0) >>> 0,
              Number(msg.hz ?? msg.freq_hz ?? 440),
              Number(msg.velocity ?? 0.8),
            );
          }
          break;
        case "busNoteOff":
          if (typeof e.bus_note_off === "function") {
            e.bus_note_off((msg.bus ?? 0) >>> 0, (msg.tag ?? msg.midi ?? 0) >>> 0);
          }
          break;
        case "setBusMix":
          if (typeof e.set_bus_mix === "function") {
            e.set_bus_mix(
              (msg.bus ?? 0) >>> 0,
              Number(msg.gain ?? 1.0),
              Number(msg.pan ?? 0.0),
              msg.muted ? 1 : 0,
            );
          }
          break;
        case "scheduleEvents":
          if (typeof e.schedule_bus_note_hz === "function" && Array.isArray(msg.events)) {
            for (let i = 0; i < msg.events.length; i++) {
              const item = msg.events[i];
              e.schedule_bus_note_hz(
                (item.bus ?? 0) >>> 0,
                (item.tag ?? 0) >>> 0,
                Number(item.hz ?? item.freq_hz ?? 440),
                Number(item.velocity ?? 0.8),
                Math.max(0, Math.round(Number(item.delayFrames ?? 0))) >>> 0,
                Math.max(0, Math.round(Number(item.durationFrames ?? 0))) >>> 0,
              );
            }
          }
          break;
        case "clearSchedule":
          if (typeof e.clear_schedule === "function") {
            e.clear_schedule();
          }
          break;
        default:
          break;
      }
    };
  }

  process(_inputs, outputs) {
    const out = outputs[0];
    if (!out || out.length === 0) return true;
    const chL = out[0];
    const chR = out.length > 1 ? out[1] : null;
    const frames = chL.length;

    if (!this.ready || !this.wasm) {
      chL.fill(0);
      if (chR) chR.fill(0);
      return true;
    }

    const n = frames <= 128 ? frames : 128;
    this.wasm.process(n);

    // Refresh cached views only if WASM memory buffer ever changed
    if (this.leftView.buffer !== this.wasm.memory.buffer) {
      this.leftView = new Float32Array(this.wasm.memory.buffer, this.wasm.out_left_ptr(), 128);
      this.rightView = new Float32Array(this.wasm.memory.buffer, this.wasm.out_right_ptr(), 128);
    }

    for (let i = 0; i < n; i++) {
      chL[i] = this.leftView[i];
      if (chR) chR[i] = this.rightView[i];
    }

    // Emit throttled per-bus VU peaks (~18-20 Hz) whenever any bus is active
    this.peakTick += 1;
    if (this.peakTick >= 18 && typeof this.wasm.bus_peak === "function") {
      this.peakTick = 0;
      const p0 = this.wasm.bus_peak(0);
      const p1 = this.wasm.bus_peak(1);
      const p2 = this.wasm.bus_peak(2);
      const p3 = this.wasm.bus_peak(3);
      const p4 = this.wasm.bus_peak(4);
      const p5 = this.wasm.bus_peak(5);
      if (p0 > 0.0005 || p1 > 0.0005 || p2 > 0.0005 || p3 > 0.0005 || p4 > 0.0005 || p5 > 0.0005) {
        this.port.postMessage({ type: "busPeaks", peaks: [p0, p1, p2, p3, p4, p5] });
      }
    }

    return true;
  }
}

registerProcessor("amadeus-synth-processor", AmadeusSynthProcessor);
