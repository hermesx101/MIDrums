use drums_core::{
    mapping::MidiInputResolver, ActualHit, DrumComponent, DrumKitConfiguration, DrumMapping,
    MappingEventKind, MatchingConfig, MidiFile, MidiParser, MusicalTransport, PracticeResultKind,
    PracticeSession,
};

/// Four GM cymbal targets one quarter note apart. Hardware notes are deliberately different.
fn lesson() -> MidiFile {
    let track = [
        0, 0x99, 49, 90, 0x83, 0x60, 0x99, 57, 90, 0x83, 0x60, 0x99, 51, 90, 0x83, 0x60, 0x99, 53,
        90, 0x83, 0x60, 0xff, 0x2f, 0,
    ];
    let mut bytes = b"MThd\0\0\0\x06\0\0\0\x01\x01\xe0MTrk".to_vec();
    bytes.extend_from_slice(&(track.len() as u32).to_be_bytes());
    bytes.extend_from_slice(&track);
    MidiFile::parse("cymbals.mid", &bytes).unwrap()
}

#[test]
fn saved_kit_scores_the_same_exercise_with_or_without_extra_cymbals() {
    use DrumComponent::{Crash, Crash2, Ride, RideBell};
    let file = lesson();
    let transport = MusicalTransport::from_midi_file(&file);
    for (split_crash, split_ride) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut config = DrumKitConfiguration::new("Test kit");
        for (component, midi_note) in [(Crash, 25), (Ride, 26), (Crash2, 27), (RideBell, 28)] {
            if (component == Crash2 && !split_crash) || (component == RideBell && !split_ride) {
                continue;
            }
            config
                .add_input(DrumMapping {
                    component,
                    event_kind: MappingEventKind::Note,
                    midi_note,
                    channel: 10,
                    articulation: None,
                    cc_range: None,
                })
                .unwrap();
        }
        let saved = toml::to_string(&config).unwrap();
        let restored: DrumKitConfiguration = toml::from_str(&saved).unwrap();
        restored.validate().unwrap();
        let notes = file.expected_notes_for_track(0, Some(&restored));
        let inputs = [
            25,
            if split_crash { 27 } else { 25 },
            26,
            if split_ride { 28 } else { 26 },
        ];
        // Replay each layout once correctly and once with the primary zones only.
        for primary_only in [false, true] {
            let mut session = PracticeSession::new(notes.clone(), MatchingConfig::default());
            let mut resolver = MidiInputResolver::default();
            for (beat, target) in inputs.into_iter().enumerate() {
                let note = if primary_only {
                    [25, 25, 26, 26][beat]
                } else {
                    target
                };
                let event = MidiParser::new()
                    .push_bytes(0, &[0x99, note, 100])
                    .remove(0);
                let component = resolver.observe(&event, &restored);
                let mut hit = ActualHit::from_resolved_midi_event_observed_at(
                    &event, component, &transport, 0,
                )
                .unwrap();
                hit.transport_tick = beat as u64 * 480;
                assert_eq!(
                    session.record_hit(hit, &transport).kind,
                    if note == target {
                        PracticeResultKind::CorrectHit
                    } else {
                        PracticeResultKind::WrongDrum
                    }
                );
            }
        }
    }
}
