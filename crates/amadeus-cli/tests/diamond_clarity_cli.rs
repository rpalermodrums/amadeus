use std::process::Command;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_amadeus"))
}

#[test]
fn diamond_pluck_renders_wav_that_soundstage_clarity_can_analyze() {
    let dir = std::env::temp_dir().join(format!("amadeus-diamond-cli-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let wav = dir.join("pluck.wav");

    let out = bin()
        .args(["diamond-pluck", "Am7", "Dm7", "--bpm", "240", "--beats", "1"])
        .args(["--sample-rate", "22050", "--report", "--wav"])
        .arg(&wav)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("mono_phase_correlation"), "{stdout}");
    assert!(std::fs::metadata(&wav).unwrap().len() > 44);

    let out = bin()
        .args(["soundstage-clarity", "--json", "--vocal-mask", "0.1:0.4"])
        .arg(&wav)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["sample_rate"], 22050);
    assert_eq!(json["vocal_reference"], "TimeMask");

    let human = bin().arg("soundstage-clarity").arg(&wav).output().unwrap();
    assert!(String::from_utf8_lossy(&human.stdout).contains("mono phase correlation"));

    let bad = bin()
        .args(["soundstage-clarity", "--vocal-mask", "nope"])
        .arg(&wav)
        .output()
        .unwrap();
    assert!(!bad.status.success());

    let bad_chord = bin().args(["diamond-pluck", "NotAChord", "--wav"]).arg(dir.join("x.wav")).output().unwrap();
    assert!(!bad_chord.status.success());

    std::fs::remove_dir_all(&dir).ok();
}
