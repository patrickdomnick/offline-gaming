//! Zero-asset Web Audio API synthesizer for all platform `SfxCue` sounds.
//!
//! Fails silently if audio is muted or blocked by browser autoplay rules.

use platform_core::SfxCue;
use std::cell::RefCell;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{AudioContext, HtmlAudioElement, OscillatorType};

thread_local! {
    static AUDIO_CTX: RefCell<Option<AudioContext>> = const { RefCell::new(None) };
}

fn with_ctx<F: FnOnce(&AudioContext)>(f: F) {
    AUDIO_CTX.with(|cell| {
        let mut borrow = cell.borrow_mut();
        if borrow.is_none() {
            *borrow = AudioContext::new().ok();
        }
        if let Some(ctx) = borrow.as_ref() {
            let _ = ctx.resume();
            f(ctx);
        }
    });
}

fn play_tone(
    ctx: &AudioContext,
    freq_start: f32,
    freq_end: f32,
    delay_s: f64,
    duration_s: f64,
    volume: f32,
    wave: OscillatorType,
) {
    let Ok(osc) = ctx.create_oscillator() else {
        return;
    };
    let Ok(gain) = ctx.create_gain() else {
        return;
    };
    osc.set_type(wave);

    let now = ctx.current_time() + delay_s;
    let freq_param = osc.frequency();
    let _ = freq_param.set_value_at_time(freq_start, now);
    if (freq_end - freq_start).abs() > f32::EPSILON {
        let _ = freq_param.exponential_ramp_to_value_at_time(freq_end.max(20.0), now + duration_s);
    }

    let gain_param = gain.gain();
    let _ = gain_param.set_value_at_time(0.0001, now);
    let _ = gain_param.exponential_ramp_to_value_at_time(volume.max(0.0002), now + 0.015);
    let _ = gain_param.exponential_ramp_to_value_at_time(0.0001, now + duration_s);

    if osc.connect_with_audio_node(&gain).is_err() {
        return;
    }
    if gain.connect_with_audio_node(&ctx.destination()).is_err() {
        return;
    }
    let _ = osc.start_with_when(now);
    let _ = osc.stop_with_when(now + duration_s + 0.02);
}

/// Plays a pack SFX audio file if provided and valid (`/packs/...`), falling back to
/// the built-in synthesized Web Audio cue on error or when absent.
#[allow(dead_code)]
pub fn play_sfx_with_pack(cue: SfxCue, muted: bool, custom_url: Option<&str>) {
    play_sfx_with_volume(cue, muted, 0.85, custom_url);
}

/// Plays a pack SFX audio file scaled by `volume` (`0.0..=1.0`), falling back to
/// the built-in synthesized Web Audio cue on error or when absent.
pub fn play_sfx_with_volume(cue: SfxCue, muted: bool, volume: f32, custom_url: Option<&str>) {
    let vol = volume.clamp(0.0, 1.0);
    if muted || vol <= 0.001 {
        return;
    }
    if let Some(url) = custom_url.filter(|u| u.starts_with("/packs/"))
        && let Ok(audio) = HtmlAudioElement::new_with_src(url)
    {
        audio.set_volume(vol as f64);
        match audio.play() {
            Ok(promise) => {
                spawn_local(async move {
                    if JsFuture::from(promise).await.is_err() {
                        play_synth_sfx(cue, vol);
                    }
                });
                return;
            }
            Err(_) => {
                play_synth_sfx(cue, vol);
                return;
            }
        }
    }
    play_synth_sfx(cue, vol);
}

/// Plays a synthesized narrator alert chime when narrator cues are enabled.
pub fn play_narrator_chime(muted: bool, enabled: bool) {
    if muted || !enabled {
        return;
    }
    with_ctx(|ctx| {
        play_tone(ctx, 523.25, 659.25, 0.0, 0.14, 0.06, OscillatorType::Sine);
        play_tone(
            ctx,
            659.25,
            783.99,
            0.11,
            0.18,
            0.055,
            OscillatorType::Triangle,
        );
    });
}

/// Plays a gentle ambience swell chime when ambience volume is raised.
pub fn play_ambience_preview(muted: bool, volume: f32) {
    let vol = volume.clamp(0.0, 1.0);
    if muted || vol <= 0.001 {
        return;
    }
    with_ctx(|ctx| {
        play_tone(
            ctx,
            220.0,
            220.0,
            0.0,
            0.45,
            0.04 * vol,
            OscillatorType::Sine,
        );
        play_tone(
            ctx,
            329.63,
            329.63,
            0.08,
            0.42,
            0.035 * vol,
            OscillatorType::Triangle,
        );
    });
}

/// Plays a synthesized studio cue if `muted` is false.
#[allow(dead_code)]
pub fn play_sfx(cue: SfxCue, muted: bool) {
    if muted {
        return;
    }
    play_synth_sfx(cue, 1.0);
}

fn play_synth_sfx(cue: SfxCue, _volume: f32) {
    with_ctx(|ctx| match cue {
        SfxCue::Join => {
            play_tone(ctx, 440.0, 440.0, 0.0, 0.11, 0.08, OscillatorType::Triangle);
            play_tone(
                ctx,
                554.37,
                554.37,
                0.08,
                0.11,
                0.08,
                OscillatorType::Triangle,
            );
            play_tone(
                ctx,
                659.25,
                659.25,
                0.16,
                0.18,
                0.09,
                OscillatorType::Triangle,
            );
        }
        SfxCue::ButtonTap => {
            play_tone(ctx, 620.0, 380.0, 0.0, 0.055, 0.05, OscillatorType::Sine);
        }
        SfxCue::CardDeal => {
            play_tone(ctx, 320.0, 170.0, 0.0, 0.08, 0.06, OscillatorType::Triangle);
            play_tone(
                ctx,
                360.0,
                190.0,
                0.09,
                0.08,
                0.06,
                OscillatorType::Triangle,
            );
        }
        SfxCue::CardFlip => {
            play_tone(ctx, 420.0, 840.0, 0.0, 0.075, 0.055, OscillatorType::Sine);
        }
        SfxCue::CardSwap => {
            play_tone(ctx, 330.0, 520.0, 0.0, 0.10, 0.07, OscillatorType::Triangle);
            play_tone(
                ctx,
                520.0,
                300.0,
                0.09,
                0.12,
                0.07,
                OscillatorType::Triangle,
            );
        }
        SfxCue::AbilityTrigger => {
            play_tone(ctx, 523.25, 783.99, 0.0, 0.16, 0.08, OscillatorType::Sine);
            play_tone(
                ctx,
                659.25,
                1046.5,
                0.08,
                0.22,
                0.07,
                OscillatorType::Triangle,
            );
        }
        SfxCue::CaboCalled => {
            play_tone(
                ctx,
                293.66,
                293.66,
                0.0,
                0.16,
                0.11,
                OscillatorType::Sawtooth,
            );
            play_tone(
                ctx,
                440.0,
                440.0,
                0.12,
                0.18,
                0.10,
                OscillatorType::Triangle,
            );
            play_tone(
                ctx,
                587.33,
                587.33,
                0.26,
                0.36,
                0.11,
                OscillatorType::Triangle,
            );
        }
        SfxCue::Penalty => {
            play_tone(ctx, 260.0, 140.0, 0.0, 0.22, 0.09, OscillatorType::Sawtooth);
            play_tone(ctx, 195.0, 110.0, 0.12, 0.26, 0.09, OscillatorType::Square);
        }
        SfxCue::RoundEnd => {
            play_tone(ctx, 392.0, 392.0, 0.0, 0.14, 0.08, OscillatorType::Triangle);
            play_tone(
                ctx,
                493.88,
                493.88,
                0.11,
                0.14,
                0.08,
                OscillatorType::Triangle,
            );
            play_tone(
                ctx,
                587.33,
                587.33,
                0.22,
                0.28,
                0.09,
                OscillatorType::Triangle,
            );
        }
        SfxCue::Victory => {
            let notes = [523.25, 659.25, 783.99, 1046.5];
            for (idx, freq) in notes.iter().enumerate() {
                let delay = (idx as f64) * 0.11;
                let dur = if idx == notes.len() - 1 { 0.45 } else { 0.15 };
                play_tone(
                    ctx,
                    *freq,
                    *freq,
                    delay,
                    dur,
                    0.095,
                    OscillatorType::Triangle,
                );
            }
        }
        SfxCue::Kamikaze => {
            play_tone(ctx, 140.0, 520.0, 0.0, 0.22, 0.12, OscillatorType::Sawtooth);
            play_tone(
                ctx,
                880.0,
                220.0,
                0.18,
                0.38,
                0.11,
                OscillatorType::Sawtooth,
            );
            play_tone(
                ctx,
                1174.66,
                1174.66,
                0.24,
                0.26,
                0.08,
                OscillatorType::Triangle,
            );
        }
        SfxCue::UnoCalled => {
            play_tone(
                ctx,
                587.33,
                880.0,
                0.0,
                0.12,
                0.10,
                OscillatorType::Triangle,
            );
            play_tone(ctx, 880.0, 1174.66, 0.11, 0.24, 0.10, OscillatorType::Sine);
        }
        SfxCue::SkipReverse => {
            play_tone(ctx, 520.0, 260.0, 0.0, 0.10, 0.08, OscillatorType::Triangle);
            play_tone(
                ctx,
                260.0,
                520.0,
                0.09,
                0.10,
                0.08,
                OscillatorType::Triangle,
            );
        }
        SfxCue::DrawPenalty => {
            play_tone(ctx, 240.0, 140.0, 0.0, 0.16, 0.09, OscillatorType::Sawtooth);
        }
        SfxCue::Bust => {
            play_tone(ctx, 300.0, 90.0, 0.0, 0.30, 0.10, OscillatorType::Sawtooth);
            play_tone(ctx, 180.0, 65.0, 0.12, 0.28, 0.09, OscillatorType::Square);
        }
        SfxCue::FlipSeven => {
            for (idx, freq) in [523.25_f32, 659.25, 783.99, 1046.5, 1318.5]
                .iter()
                .enumerate()
            {
                play_tone(
                    ctx,
                    *freq,
                    *freq,
                    (idx as f64) * 0.075,
                    0.18,
                    0.09,
                    OscillatorType::Triangle,
                );
            }
        }
        SfxCue::NopeInterrupt => {
            play_tone(ctx, 480.0, 220.0, 0.0, 0.11, 0.10, OscillatorType::Square);
            play_tone(ctx, 220.0, 160.0, 0.10, 0.14, 0.09, OscillatorType::Square);
        }
        SfxCue::Explosion => {
            play_tone(ctx, 160.0, 38.0, 0.0, 0.55, 0.14, OscillatorType::Sawtooth);
            play_tone(ctx, 95.0, 32.0, 0.06, 0.50, 0.12, OscillatorType::Square);
        }
        SfxCue::Defuse => {
            play_tone(ctx, 440.0, 880.0, 0.0, 0.18, 0.08, OscillatorType::Sine);
            play_tone(
                ctx,
                659.25,
                987.77,
                0.14,
                0.24,
                0.08,
                OscillatorType::Triangle,
            );
        }
        SfxCue::TrickWon => {
            play_tone(
                ctx,
                493.88,
                739.99,
                0.0,
                0.14,
                0.08,
                OscillatorType::Triangle,
            );
        }
        SfxCue::ColumnClear => {
            play_tone(
                ctx,
                523.25,
                1046.5,
                0.0,
                0.18,
                0.09,
                OscillatorType::Triangle,
            );
            play_tone(ctx, 783.99, 1567.98, 0.10, 0.22, 0.08, OscillatorType::Sine);
        }
        SfxCue::BidLocked => {
            play_tone(ctx, 600.0, 600.0, 0.0, 0.08, 0.06, OscillatorType::Sine);
        }
    });
}
