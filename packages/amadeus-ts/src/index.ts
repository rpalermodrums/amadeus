import init, {
  analyzeChordInKey,
  analyzeBuiltinCorpusJson,
  analyzeEdoSet,
  analyzePcSet,
  analyzeProgressionInKey,
  analyzeScoreKern,
  analyzeScoreMidi,
  analyzeScoreMusicXml,
  analyzeSpiralTensionChords,
  analyzeSpiralTensionNotes,
  analyzeVoiceLeading,
  applyNeoRiemannian,
  callAmadeusMcpJson,
  cantusFirmi,
  checkCommaVanishes,
  chordToMusicXml,
  chordToWav,
  compareTunings,
  counterpointToMusicXml,
  decodeAbc,
  decodeJamPacketBinary,
  decodeKern,
  decodeMei,
  decodeMidi2Clip,
  decodeRomanText,
  detectChords,
  encodeAbc,
  encodeJamPacketBinary,
  encodeMei,
  encodeMpeMidi,
  encodeOscTension,
  estimateJamClockOffset,
  exportMidi2ClipHz,
  exportMidi2Progression,
  exportMtsSysex,
  exportMtsTable,
  exportRomanText,
  findKey,
  findKeyWithProfile,
  generateCpsSet,
  generateMosScale,
  guitarFingerings,
  kernToScoreJson,
  listAmadeusMcpToolsJson,
  mosPresets,
  musicXmlToScoreJson,
  neoRiemannianPath,
  parseChord,
  parseRomanWithDialect,
  parseScale,
  pcSetFromForte,
  progressionToMidi,
  realizeFiguredBass,
  reduceTimelineGttm,
  regularTemperaments,
  renderAmadeusPlugGuiSvg,
  renderChordPcm,
  renderFiguredBassPcm,
  renderProgressionPcm,
  renderProgressionSf2Pcm,
  renderScalePcm,
  renderTunedPitchesPcm,
  renderVoiceLedPcm,
  renderVoicingPcm,
  scaleToLilypond,
  scoreJsonToMusicXml,
  separateVoicesVosa,
  solveCounterpoint,
  spellMidiNotes,
  synthesizeProgressionWav,
  trackLocalKeys,
  transcribePcmToScoreJson,
  transcribeWavToScoreJson,
  twelveToneMatrix,
  unrollScoreRepeats,
  voiceLeadProgression,
  voiceLeadSummary,
} from "../pkg/amadeus_wasm.js";

export interface ChordInfo {
  symbol: string;
  unicode: string;
  notes: string[];
  intervals: string[];
  guide_tones: string[];
  tensions: string[];
  pcset: number[];
  forte: string | null;
  default_voicing: string[];
  default_midis: number[];
}

export interface ScaleInfo {
  name: string;
  notes: string[];
  intervals: string[];
  pcset: number[];
}

export interface PlayOptions {
  octave?: number;
  bpm?: number;
  swing?: number;
  beatsPerChord?: number;
  piano?: boolean;
  audioContext?: AudioContext;
}

let initialized = false;

export async function initAmadeus(wasmInput?: RequestInfo | URL | BufferSource): Promise<void> {
  if (!initialized) {
    await init(wasmInput);
    initialized = true;
  }
}

export function playInterleavedStereoPcm(
  pcm: Float32Array,
  sampleRate = 44100,
  ctx?: AudioContext,
): Promise<void> {
  const frames = Math.floor(pcm.length / 2);
  if (frames === 0) {
    return Promise.resolve();
  }
  const ownedCtx = !ctx;
  const audioCtx = ctx ?? new AudioContext({ sampleRate });
  const buffer = audioCtx.createBuffer(2, frames, sampleRate);
  const left = buffer.getChannelData(0);
  const right = buffer.getChannelData(1);
  for (let i = 0; i < frames; i++) {
    left[i] = pcm[i * 2];
    right[i] = pcm[i * 2 + 1];
  }
  const source = audioCtx.createBufferSource();
  source.buffer = buffer;
  source.connect(audioCtx.destination);
  return new Promise((resolve) => {
    source.onended = () => {
      if (ownedCtx) {
        audioCtx.close().catch(() => {});
      }
      resolve();
    };
    source.start();
  });
}

export async function playChord(symbol: string, opts: PlayOptions = {}): Promise<void> {
  await initAmadeus();
  const pcm = renderChordPcm(symbol, opts.octave ?? 3, opts.bpm ?? 120, opts.piano ?? false);
  await playInterleavedStereoPcm(pcm, 44100, opts.audioContext);
}

export async function playProgression(symbols: string[], opts: PlayOptions = {}): Promise<void> {
  await initAmadeus();
  const pcm = renderProgressionPcm(
    symbols,
    opts.octave ?? 3,
    opts.beatsPerChord ?? 2,
    opts.bpm ?? 140,
    opts.swing ?? 0.62,
    opts.piano ?? false,
  );
  await playInterleavedStereoPcm(pcm, 44100, opts.audioContext);
}

export async function playScale(spec: string, opts: PlayOptions = {}): Promise<void> {
  await initAmadeus();
  const pcm = renderScalePcm(spec, opts.octave ?? 4, opts.bpm ?? 160, opts.swing ?? 0.58);
  await playInterleavedStereoPcm(pcm, 44100, opts.audioContext);
}

export {
  analyzeChordInKey,
  analyzeBuiltinCorpusJson,
  analyzeEdoSet,
  analyzePcSet,
  analyzeProgressionInKey,
  analyzeScoreKern,
  analyzeScoreMidi,
  analyzeScoreMusicXml,
  analyzeSpiralTensionChords,
  analyzeSpiralTensionNotes,
  analyzeVoiceLeading,
  applyNeoRiemannian,
  callAmadeusMcpJson,
  cantusFirmi,
  checkCommaVanishes,
  chordToMusicXml,
  chordToWav,
  compareTunings,
  counterpointToMusicXml,
  decodeAbc,
  decodeJamPacketBinary,
  decodeKern,
  decodeMei,
  decodeMidi2Clip,
  decodeRomanText,
  detectChords,
  encodeAbc,
  encodeJamPacketBinary,
  encodeMei,
  encodeMpeMidi,
  encodeOscTension,
  estimateJamClockOffset,
  exportMidi2ClipHz,
  exportMidi2Progression,
  exportMtsSysex,
  exportMtsTable,
  exportRomanText,
  findKey,
  findKeyWithProfile,
  generateCpsSet,
  generateMosScale,
  guitarFingerings,
  kernToScoreJson,
  listAmadeusMcpToolsJson,
  mosPresets,
  musicXmlToScoreJson,
  neoRiemannianPath,
  parseChord,
  parseRomanWithDialect,
  parseScale,
  pcSetFromForte,
  progressionToMidi,
  realizeFiguredBass,
  reduceTimelineGttm,
  regularTemperaments,
  renderAmadeusPlugGuiSvg,
  renderChordPcm,
  renderFiguredBassPcm,
  renderProgressionPcm,
  renderProgressionSf2Pcm,
  renderScalePcm,
  renderTunedPitchesPcm,
  renderVoiceLedPcm,
  renderVoicingPcm,
  scaleToLilypond,
  scoreJsonToMusicXml,
  separateVoicesVosa,
  solveCounterpoint,
  spellMidiNotes,
  synthesizeProgressionWav,
  trackLocalKeys,
  transcribePcmToScoreJson,
  transcribeWavToScoreJson,
  twelveToneMatrix,
  unrollScoreRepeats,
  voiceLeadProgression,
  voiceLeadSummary,
};
