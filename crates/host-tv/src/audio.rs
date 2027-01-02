//! Multi-channel procedural desktop audio engine for Bevy 3D TV Host.
//!
//! Uses a custom in-memory `PcmClip` asset implementing `bevy::audio::Decodable`
//! (backed by `rodio`'s `Source` trait via `bevy::audio::Source`) so synthesized
//! studio SFX, looping ambience, and narrator chimes work cleanly on Windows,
//! Linux, and macOS without external audio files or codec unwrap panics.

#[cfg(feature = "desktop-audio")]
use bevy::audio::{AudioPlayer, AudioSink, AudioSinkPlayback, PlaybackSettings, Volume};
use bevy::prelude::*;
#[cfg(feature = "desktop-audio")]
use platform_core::SfxCue;

/// Tag distinguishing live `AudioSink` channels so Settings updates apply immediately.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioChannel {
    Sfx,
    Ambience,
    Narrator,
}

#[cfg(feature = "desktop-audio")]
mod imp {
    use super::*;
    use crate::bridge::SfxCueMessage;
    use crate::settings::HostSettings;
    use bevy::audio::{AddAudioSource, Decodable};
    use bevy::reflect::TypePath;
    use std::f32::consts::TAU;
    use std::num::NonZero;
    use std::sync::Arc;
    use std::time::Duration;

    const SAMPLE_RATE: u32 = 44_100;

    /// In-memory mono `f32` PCM clip asset.
    #[derive(Asset, TypePath, Clone)]
    pub struct PcmClip {
        samples: Arc<Vec<f32>>,
        sample_rate: u32,
        looping: bool,
    }

    pub struct PcmDecoder {
        samples: Arc<Vec<f32>>,
        index: usize,
        sample_rate: u32,
        looping: bool,
    }

    impl Iterator for PcmDecoder {
        type Item = f32;

        fn next(&mut self) -> Option<Self::Item> {
            if self.samples.is_empty() {
                return None;
            }
            if self.index >= self.samples.len() {
                if self.looping {
                    self.index = 0;
                } else {
                    return None;
                }
            }
            let sample = self.samples[self.index];
            self.index += 1;
            Some(sample)
        }
    }

    impl bevy::audio::Source for PcmDecoder {
        fn current_span_len(&self) -> Option<usize> {
            Some(self.samples.len().saturating_sub(self.index))
        }

        fn channels(&self) -> NonZero<u16> {
            NonZero::new(1).expect("1 is non-zero")
        }

        fn sample_rate(&self) -> NonZero<u32> {
            NonZero::new(self.sample_rate).expect("sample rate is non-zero")
        }

        fn total_duration(&self) -> Option<Duration> {
            if self.looping {
                None
            } else {
                Some(Duration::from_secs_f32(
                    self.samples.len() as f32 / self.sample_rate as f32,
                ))
            }
        }
    }

    impl Decodable for PcmClip {
        type Decoder = PcmDecoder;

        fn decoder(&self) -> Self::Decoder {
            PcmDecoder {
                samples: Arc::clone(&self.samples),
                index: 0,
                sample_rate: self.sample_rate,
                looping: self.looping,
            }
        }
    }

    #[derive(Resource)]
    #[allow(dead_code)]
    pub struct StudioAudioAssets {
        pub ambience: Handle<PcmClip>,
        pub narrator_chime: Handle<PcmClip>,
        pub sfx_click: Handle<PcmClip>,
        pub sfx_card: Handle<PcmClip>,
        pub sfx_swap: Handle<PcmClip>,
        pub sfx_alert: Handle<PcmClip>,
        pub sfx_victory: Handle<PcmClip>,
        pub sfx_penalty: Handle<PcmClip>,
    }

    fn synth_tone_sequence(notes: &[(f32, f32, f32, f32)], duration_s: f32) -> Vec<f32> {
        let total = (duration_s * SAMPLE_RATE as f32).max(1.0) as usize;
        let mut buf = vec![0.0_f32; total];
        for &(start_s, dur_s, f_start, f_end) in notes {
            let start_i = (start_s * SAMPLE_RATE as f32) as usize;
            let len_i = (dur_s * SAMPLE_RATE as f32).max(1.0) as usize;
            let mut phase = 0.0_f32;
            for offset in 0..len_i {
                let idx = start_i + offset;
                if idx >= total {
                    break;
                }
                let t = offset as f32 / len_i as f32;
                let freq = f_start + (f_end - f_start) * t;
                phase += TAU * freq / SAMPLE_RATE as f32;
                let attack = (t / 0.08).min(1.0);
                let release = ((1.0 - t) / 0.25).min(1.0);
                let env = attack * release;
                buf[idx] += phase.sin() * env * 0.26;
            }
        }
        buf
    }

    fn synth_ambience_loop() -> Vec<f32> {
        let duration_s = 6.0_f32;
        let total = (duration_s * SAMPLE_RATE as f32) as usize;
        let mut buf = vec![0.0_f32; total];
        for (i, out) in buf.iter_mut().enumerate() {
            let t = i as f32 / SAMPLE_RATE as f32;
            let pad = (TAU * 110.0 * t).sin() * 0.35
                + (TAU * 164.81 * t).sin() * 0.25
                + (TAU * 220.0 * t).sin() * 0.18;
            let lfo = 0.65 + 0.35 * (TAU * t / duration_s).sin();
            *out = pad * lfo * 0.11;
        }
        buf
    }

    pub fn register_audio(app: &mut App) {
        app.add_audio_source::<PcmClip>();
        app.add_systems(Startup, setup_studio_audio);
        app.add_systems(Update, (sync_audio_channel_volumes, play_sfx_messages));
    }

    fn setup_studio_audio(
        mut commands: Commands,
        mut clips: ResMut<Assets<PcmClip>>,
        settings: Res<HostSettings>,
    ) {
        let ambience = clips.add(PcmClip {
            samples: Arc::new(synth_ambience_loop()),
            sample_rate: SAMPLE_RATE,
            looping: true,
        });
        let narrator_chime = clips.add(PcmClip {
            samples: Arc::new(synth_tone_sequence(
                &[(0.0, 0.14, 523.25, 659.25), (0.12, 0.20, 659.25, 783.99)],
                0.36,
            )),
            sample_rate: SAMPLE_RATE,
            looping: false,
        });
        let sfx_click = clips.add(PcmClip {
            samples: Arc::new(synth_tone_sequence(&[(0.0, 0.06, 640.0, 420.0)], 0.07)),
            sample_rate: SAMPLE_RATE,
            looping: false,
        });
        let sfx_card = clips.add(PcmClip {
            samples: Arc::new(synth_tone_sequence(&[(0.0, 0.09, 380.0, 740.0)], 0.11)),
            sample_rate: SAMPLE_RATE,
            looping: false,
        });
        let sfx_swap = clips.add(PcmClip {
            samples: Arc::new(synth_tone_sequence(
                &[(0.0, 0.10, 330.0, 520.0), (0.09, 0.12, 520.0, 310.0)],
                0.24,
            )),
            sample_rate: SAMPLE_RATE,
            looping: false,
        });
        let sfx_alert = clips.add(PcmClip {
            samples: Arc::new(synth_tone_sequence(
                &[
                    (0.0, 0.14, 293.66, 293.66),
                    (0.12, 0.18, 440.0, 440.0),
                    (0.24, 0.28, 587.33, 587.33),
                ],
                0.56,
            )),
            sample_rate: SAMPLE_RATE,
            looping: false,
        });
        let sfx_victory = clips.add(PcmClip {
            samples: Arc::new(synth_tone_sequence(
                &[
                    (0.0, 0.14, 523.25, 523.25),
                    (0.11, 0.14, 659.25, 659.25),
                    (0.22, 0.14, 783.99, 783.99),
                    (0.33, 0.36, 1046.5, 1046.5),
                ],
                0.72,
            )),
            sample_rate: SAMPLE_RATE,
            looping: false,
        });
        let sfx_penalty = clips.add(PcmClip {
            samples: Arc::new(synth_tone_sequence(
                &[(0.0, 0.20, 260.0, 140.0), (0.12, 0.24, 195.0, 110.0)],
                0.38,
            )),
            sample_rate: SAMPLE_RATE,
            looping: false,
        });

        commands.spawn((
            AudioPlayer(ambience.clone()),
            PlaybackSettings::LOOP
                .with_volume(Volume::Linear(settings.effective_ambience_volume())),
            AudioChannel::Ambience,
        ));

        commands.insert_resource(StudioAudioAssets {
            ambience,
            narrator_chime,
            sfx_click,
            sfx_card,
            sfx_swap,
            sfx_alert,
            sfx_victory,
            sfx_penalty,
        });
    }

    pub fn sync_audio_channel_volumes(
        settings: Res<HostSettings>,
        mut sinks: Query<(&AudioChannel, &mut AudioSink)>,
    ) {
        if !settings.is_changed() {
            return;
        }
        for (channel, mut sink) in &mut sinks {
            let vol = match channel {
                AudioChannel::Sfx => settings.effective_sfx_volume(),
                AudioChannel::Ambience => settings.effective_ambience_volume(),
                AudioChannel::Narrator => settings.effective_narrator_volume(),
            };
            sink.set_volume(Volume::Linear(vol));
            if vol <= 0.001 {
                sink.mute();
            } else {
                sink.unmute();
            }
        }
    }

    pub fn play_sfx_messages(
        mut commands: Commands,
        mut reader: MessageReader<SfxCueMessage>,
        settings: Res<HostSettings>,
        assets: Option<Res<StudioAudioAssets>>,
    ) {
        let Some(assets) = assets else {
            reader.clear();
            return;
        };
        for SfxCueMessage(cue) in reader.read() {
            let vol = settings.effective_sfx_volume();
            if vol <= 0.001 {
                continue;
            }
            let (clip, channel) = match cue {
                SfxCue::ButtonTap | SfxCue::BidLocked => {
                    (assets.sfx_click.clone(), AudioChannel::Sfx)
                }
                SfxCue::CardDeal | SfxCue::CardFlip | SfxCue::Join => {
                    (assets.sfx_card.clone(), AudioChannel::Sfx)
                }
                SfxCue::CardSwap | SfxCue::SkipReverse => {
                    (assets.sfx_swap.clone(), AudioChannel::Sfx)
                }
                SfxCue::CaboCalled
                | SfxCue::UnoCalled
                | SfxCue::AbilityTrigger
                | SfxCue::NopeInterrupt => (assets.sfx_alert.clone(), AudioChannel::Narrator),
                SfxCue::Victory | SfxCue::RoundEnd | SfxCue::FlipSeven | SfxCue::ColumnClear => {
                    (assets.sfx_victory.clone(), AudioChannel::Narrator)
                }
                SfxCue::Penalty
                | SfxCue::DrawPenalty
                | SfxCue::Bust
                | SfxCue::Explosion
                | SfxCue::Kamikaze => (assets.sfx_penalty.clone(), AudioChannel::Sfx),
                SfxCue::Defuse | SfxCue::TrickWon => (assets.sfx_card.clone(), AudioChannel::Sfx),
            };
            let final_vol = if channel == AudioChannel::Narrator {
                settings.effective_narrator_volume()
            } else {
                vol
            };
            if final_vol <= 0.001 {
                continue;
            }
            commands.spawn((
                AudioPlayer(clip),
                PlaybackSettings::DESPAWN.with_volume(Volume::Linear(final_vol)),
                channel,
            ));
        }
    }
}

#[cfg(feature = "desktop-audio")]
pub use imp::register_audio;

#[cfg(not(feature = "desktop-audio"))]
pub fn register_audio(_app: &mut App) {}
