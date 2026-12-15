// Zero-COOP/COEP AudioWorkletProcessor hosting the pure-Rust C-ABI `amadeus_worklet.wasm` synth.
class AmadeusSynthProcessor extends AudioWorkletProcessor {
  constructor() {
    super();
    this.wasm = null;
    this.leftView = null;
    this.rightView = null;
    this.ready = false;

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
      switch (msg.type) {
        case "note_on":
          this.wasm.note_on(msg.midi >>> 0, Number(msg.velocity ?? 0.8));
          break;
        case "note_on_hz":
          this.wasm.note_on_hz(
            (msg.tag ?? 0) >>> 0,
            Number(msg.freq_hz ?? 440),
            Number(msg.velocity ?? 0.8),
          );
          break;
        case "note_off":
          this.wasm.note_off((msg.tag ?? msg.midi ?? 0) >>> 0);
          break;
        case "sustain":
          this.wasm.set_sustain(msg.down ? 1 : 0);
          break;
        case "patch":
          this.wasm.set_patch((msg.patch_id ?? 0) >>> 0);
          break;
        case "panic":
          this.wasm.panic();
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

    // Refresh typed views if WASM memory ever detached (static buffer never grows, fast check)
    if (this.leftView.buffer !== this.wasm.memory.buffer) {
      this.leftView = new Float32Array(this.wasm.memory.buffer, this.wasm.out_left_ptr(), 128);
      this.rightView = new Float32Array(this.wasm.memory.buffer, this.wasm.out_right_ptr(), 128);
    }

    for (let i = 0; i < n; i++) {
      chL[i] = this.leftView[i];
      if (chR) chR[i] = this.rightView[i];
    }
    return true;
  }
}

registerProcessor("amadeus-synth-processor", AmadeusSynthProcessor);
