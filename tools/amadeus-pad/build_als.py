#!/usr/bin/env python3
"""Build a single Ableton Live (.als) practice set from a passes.json manifest."""

from __future__ import annotations

import argparse
import copy
import gzip
import json
import os
import pathlib
import re
import subprocess
import wave
import xml.etree.ElementTree as ET
from collections import defaultdict

DEFAULT_TEMPLATE_CANDIDATES = (
    "/Applications/Ableton Live 12 Suite.app/Contents/App-Resources/Builtin/Templates/DefaultLiveSet.als",
    "/Applications/Ableton Live 12 Standard.app/Contents/App-Resources/Builtin/Templates/DefaultLiveSet.als",
    "/Applications/Ableton Live 11 Suite.app/Contents/App-Resources/Builtin/Templates/DefaultLiveSet.als",
)
DEFAULT_SESSION_DIR = (
    pathlib.Path(__file__).resolve().parent / "practice_sessions" / "white_christmas"
)


class IdAlloc:
    def __init__(self, start: int):
        self.next_id = start

    def take(self) -> str:
        val = self.next_id
        self.next_id += 1
        return str(val)


def resolve_template_als(explicit: pathlib.Path | None) -> pathlib.Path:
    if explicit is not None:
        return explicit
    env_path = os.environ.get("ABLETON_TEMPLATE_ALS")
    if env_path:
        return pathlib.Path(env_path)
    for candidate in DEFAULT_TEMPLATE_CANDIDATES:
        p = pathlib.Path(candidate)
        if p.exists():
            return p
    raise FileNotFoundError(
        "Could not locate Ableton DefaultLiveSet.als; pass --template-als or set ABLETON_TEMPLATE_ALS."
    )


def inspect_wav_metadata(wav_path: pathlib.Path) -> tuple[int, int]:
    """Return (sample_rate, frame_count) using stdlib wave first, with afinfo fallback."""
    try:
        with wave.open(str(wav_path), "rb") as wf:
            sr = wf.getframerate()
            frames = wf.getnframes()
            if sr > 0 and frames > 0:
                return sr, frames
    except wave.Error:
        pass

    info = subprocess.check_output(["afinfo", str(wav_path)], text=True)
    m_sr = re.search(r"(\d+)\s+Hz", info)
    m_fr = re.search(r"audio packets:\s+(\d+)", info)
    if not m_sr or not m_fr:
        raise ValueError(f"Unable to parse sample rate and frame count from {wav_path}")
    return int(m_sr.group(1)), int(m_fr.group(1))


def reassign_ids(elem: ET.Element, alloc: IdAlloc) -> None:
    for node in elem.iter():
        if "Id" in node.attrib and node.tag in {
            "MidiTrack",
            "AudioTrack",
            "AutomationTarget",
            "ModulationTarget",
            "Pointee",
            "MidiClip",
            "AudioClip",
            "KeyTrack",
            "MidiController",
        }:
            node.attrib["Id"] = alloc.take()


def build_audio_clip(
    alloc: IdAlloc, wav_path: pathlib.Path, session_dir: pathlib.Path, bpm: float
) -> ET.Element:
    sr, frames = inspect_wav_metadata(wav_path)
    dur_sec = frames / float(sr)
    dur_beats = dur_sec * bpm / 60.0

    try:
        rel_path = wav_path.resolve().relative_to(session_dir.resolve()).as_posix()
    except ValueError:
        rel_path = f"Samples/{wav_path.name}"

    clip = ET.Element("AudioClip", {"Id": alloc.take(), "Time": "0"})
    ET.SubElement(clip, "LomId", {"Value": "0"})
    ET.SubElement(clip, "LomIdView", {"Value": "0"})
    ET.SubElement(clip, "CurrentStart", {"Value": "0"})
    ET.SubElement(clip, "CurrentEnd", {"Value": f"{dur_beats:.6f}"})

    loop = ET.SubElement(clip, "Loop")
    ET.SubElement(loop, "LoopStart", {"Value": "0"})
    ET.SubElement(loop, "LoopEnd", {"Value": f"{dur_sec:.6f}"})
    ET.SubElement(loop, "StartRelative", {"Value": "0"})
    ET.SubElement(loop, "LoopOn", {"Value": "false"})
    ET.SubElement(loop, "OutMarker", {"Value": f"{dur_sec:.6f}"})
    ET.SubElement(loop, "HiddenLoopStart", {"Value": "0"})
    ET.SubElement(loop, "HiddenLoopEnd", {"Value": f"{dur_sec:.6f}"})

    ET.SubElement(clip, "Name", {"Value": f"{wav_path.stem} (Reference Audio)"})
    ET.SubElement(clip, "Annotation", {"Value": "Reference audio track"})
    ET.SubElement(clip, "Color", {"Value": "60"})
    ET.SubElement(clip, "LaunchMode", {"Value": "0"})
    ET.SubElement(clip, "LaunchQuantisation", {"Value": "0"})
    ET.SubElement(clip, "Disabled", {"Value": "false"})
    ET.SubElement(clip, "IsWarped", {"Value": "false"})
    ET.SubElement(clip, "SampleVolume", {"Value": "1"})

    sref = ET.SubElement(clip, "SampleRef")
    fref = ET.SubElement(sref, "FileRef")
    ET.SubElement(fref, "RelativePathType", {"Value": "1"})
    ET.SubElement(fref, "RelativePath", {"Value": rel_path})
    # Leave absolute Path blank so generated sets stay portable and free of local user paths.
    ET.SubElement(fref, "Path", {"Value": ""})
    ET.SubElement(fref, "Type", {"Value": "1"})
    ET.SubElement(fref, "LivePackName", {"Value": ""})
    ET.SubElement(fref, "LivePackId", {"Value": ""})
    ET.SubElement(fref, "OriginalFileSize", {"Value": str(wav_path.stat().st_size)})
    ET.SubElement(fref, "OriginalCrc", {"Value": "0"})
    ET.SubElement(sref, "LastModDate", {"Value": "0"})
    ET.SubElement(sref, "SourceContext")
    ET.SubElement(sref, "SampleUsageHint", {"Value": "0"})
    ET.SubElement(sref, "DefaultDuration", {"Value": str(frames)})
    ET.SubElement(sref, "DefaultSampleRate", {"Value": str(sr)})

    wm = ET.SubElement(clip, "WarpMarkers")
    ET.SubElement(wm, "WarpMarker", {"Id": "0", "SecTime": "0", "BeatTime": "0"})
    ET.SubElement(
        wm,
        "WarpMarker",
        {"Id": "1", "SecTime": f"{dur_sec:.8f}", "BeatTime": f"{dur_beats:.8f}"},
    )
    return clip


def build_midi_clip(
    alloc: IdAlloc,
    name: str,
    annotation: str,
    total_beats: float,
    notes: list[dict],
    color: int,
) -> ET.Element:
    clip = ET.Element("MidiClip", {"Id": alloc.take(), "Time": "0"})
    ET.SubElement(clip, "LomId", {"Value": "0"})
    ET.SubElement(clip, "LomIdView", {"Value": "0"})
    ET.SubElement(clip, "CurrentStart", {"Value": "0"})
    ET.SubElement(clip, "CurrentEnd", {"Value": str(total_beats)})

    loop = ET.SubElement(clip, "Loop")
    ET.SubElement(loop, "LoopStart", {"Value": "0"})
    ET.SubElement(loop, "LoopEnd", {"Value": str(total_beats)})
    ET.SubElement(loop, "StartRelative", {"Value": "0"})
    ET.SubElement(loop, "LoopOn", {"Value": "false"})
    ET.SubElement(loop, "OutMarker", {"Value": str(total_beats)})
    ET.SubElement(loop, "HiddenLoopStart", {"Value": "0"})
    ET.SubElement(loop, "HiddenLoopEnd", {"Value": str(total_beats)})

    ET.SubElement(clip, "Name", {"Value": name})
    ET.SubElement(clip, "Annotation", {"Value": annotation})
    ET.SubElement(clip, "Color", {"Value": str(color)})
    ET.SubElement(clip, "LaunchMode", {"Value": "0"})
    ET.SubElement(clip, "LaunchQuantisation", {"Value": "0"})
    ET.SubElement(clip, "Disabled", {"Value": "false"})
    ET.SubElement(clip, "IsWarped", {"Value": "true"})

    envelopes = ET.SubElement(clip, "Envelopes")
    ET.SubElement(envelopes, "Envelopes")

    notes_el = ET.SubElement(clip, "Notes")
    key_tracks = ET.SubElement(notes_el, "KeyTracks")
    by_midi: dict[int, list[dict]] = defaultdict(list)
    for n in notes:
        by_midi[int(n["midi"])].append(n)

    note_id = 1
    for midi_key in sorted(by_midi.keys()):
        kt = ET.SubElement(key_tracks, "KeyTrack", {"Id": alloc.take()})
        kt_notes = ET.SubElement(kt, "Notes")
        for ev in sorted(by_midi[midi_key], key=lambda x: x["time"]):
            ET.SubElement(
                kt_notes,
                "MidiNoteEvent",
                {
                    "Time": f"{ev['time']:.4f}",
                    "Duration": f"{ev['duration']:.4f}",
                    "Velocity": str(ev["velocity"]),
                    "OffVelocity": "64",
                    "NoteId": str(note_id),
                },
            )
            note_id += 1
        ET.SubElement(kt, "MidiKey", {"Value": str(midi_key)})

    ET.SubElement(notes_el, "PerNoteEventStore")
    return clip


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--session-dir",
        type=pathlib.Path,
        default=DEFAULT_SESSION_DIR,
        help="Practice session directory containing passes.json (default: %(default)s)",
    )
    parser.add_argument(
        "--template-als",
        type=pathlib.Path,
        default=None,
        help="Path to Ableton DefaultLiveSet.als template (or set ABLETON_TEMPLATE_ALS)",
    )
    parser.add_argument(
        "--manifest",
        type=pathlib.Path,
        default=None,
        help="Override path to passes.json manifest",
    )
    parser.add_argument(
        "--audio-wav",
        type=pathlib.Path,
        default=None,
        help="Optional reference WAV to place on track 0 (defaults to <session-dir>/Samples/White_Christmas_Original.wav if present)",
    )
    parser.add_argument(
        "--out-als",
        type=pathlib.Path,
        default=None,
        help="Output .als path (defaults to <session-dir>/White_Christmas_10_Solos.als)",
    )
    return parser.parse_args()


def main() -> None:
    args = parse_args()
    session_dir: pathlib.Path = args.session_dir
    manifest_path: pathlib.Path = args.manifest or (session_dir / "passes.json")
    audio_wav: pathlib.Path = args.audio_wav or (
        session_dir / "Samples" / "White_Christmas_Original.wav"
    )
    out_als: pathlib.Path = args.out_als or (session_dir / "White_Christmas_10_Solos.als")
    template_als = resolve_template_als(args.template_als)

    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    with gzip.open(template_als, "rb") as f:
        root = ET.fromstring(f.read())

    tempo_manual = root.find(".//Tempo/Manual")
    if tempo_manual is not None:
        tempo_manual.attrib["Value"] = str(manifest["bpm"])

    next_pt = root.find("LiveSet/NextPointeeId")
    start_id = int(next_pt.attrib["Value"]) + 100 if next_pt is not None else 30000
    alloc = IdAlloc(start_id)

    tracks_el = root.find("LiveSet/Tracks")
    if tracks_el is None:
        raise ValueError("Template .als is missing LiveSet/Tracks")
    template_midi_track = tracks_el.find("MidiTrack")
    template_audio_track = tracks_el.find("AudioTrack")
    if template_midi_track is None or template_audio_track is None:
        raise ValueError("Template .als must contain both MidiTrack and AudioTrack")
    template_copy = copy.deepcopy(template_midi_track)
    audio_copy = copy.deepcopy(template_audio_track)

    # Remove existing MidiTracks/AudioTracks from template, keep ReturnTracks
    for child in list(tracks_el):
        if child.tag in {"MidiTrack", "AudioTrack"}:
            tracks_el.remove(child)

    insert_idx = 0
    if audio_wav.exists():
        atr = copy.deepcopy(audio_copy)
        reassign_ids(atr, alloc)
        name_el = atr.find("Name")
        if name_el is not None:
            for sub_tag in ("EffectiveName", "UserName"):
                sub = name_el.find(sub_tag)
                if sub is not None:
                    sub.attrib["Value"] = f"00 Reference Audio - {audio_wav.stem}"
            ann = name_el.find("Annotation")
            if ann is not None:
                ann.attrib["Value"] = "Reference audio recording"
        color_el = atr.find("Color")
        if color_el is not None:
            color_el.attrib["Value"] = "60"
        events_el = atr.find("DeviceChain/MainSequencer/Sample/ArrangerAutomation/Events")
        if events_el is not None:
            for old in list(events_el):
                events_el.remove(old)
            events_el.append(build_audio_clip(alloc, audio_wav, session_dir, manifest["bpm"]))
        tracks_el.insert(insert_idx, atr)
        insert_idx += 1

    colors = [69, 14, 17, 20, 23, 26, 29, 32, 35, 38, 41]
    for idx, tr_data in enumerate(manifest["tracks"]):
        tr = copy.deepcopy(template_copy)
        reassign_ids(tr, alloc)
        color = colors[idx % len(colors)]

        name_el = tr.find("Name")
        if name_el is not None:
            for sub_tag in ("EffectiveName", "UserName"):
                sub = name_el.find(sub_tag)
                if sub is not None:
                    sub.attrib["Value"] = tr_data["name"]
            ann = name_el.find("Annotation")
            if ann is not None:
                ann.attrib["Value"] = tr_data["description"]
        color_el = tr.find("Color")
        if color_el is not None:
            color_el.attrib["Value"] = str(color)

        events_el = tr.find("DeviceChain/MainSequencer/ClipTimeable/ArrangerAutomation/Events")
        if events_el is not None:
            for old in list(events_el):
                events_el.remove(old)
            clip = build_midi_clip(
                alloc,
                tr_data["name"],
                tr_data["description"],
                manifest["total_beats"],
                tr_data["notes"],
                color,
            )
            events_el.append(clip)

        tracks_el.insert(insert_idx + idx, tr)

    if next_pt is not None:
        next_pt.attrib["Value"] = str(alloc.next_id + 100)

    out_als.parent.mkdir(parents=True, exist_ok=True)
    xml_bytes = ET.tostring(root, encoding="utf-8", xml_declaration=True)
    out_als.write_bytes(gzip.compress(xml_bytes))
    print(f"Wrote single Ableton Live set: {out_als} ({len(manifest['tracks'])} MIDI tracks)")


if __name__ == "__main__":
    main()
