//! Microphone capture: the default input device, downmixed to mono and resampled to 16 kHz
//! in the audio callback, so the recogniser sees exactly what file mode sees.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::mpsc;

/// mono downmix + linear resample to 16 kHz, in whole packets
macro_rules! input_stream {
    ($device:expr, $cfg:expr, $tx:expr, $rate:expr, $ch:expr, $ty:ty, $conv:expr) => {{
        let mut pack = Packer::new($rate, $ch);
        let conv: fn($ty) -> f32 = $conv;
        $device
            .build_input_stream(
                $cfg,
                move |data: &[$ty], _| {
                    let f: Vec<f32> = data.iter().map(|s| conv(*s)).collect();
                    let out = pack.push(&f);
                    if !out.is_empty() {
                        let _ = $tx.try_send(out);
                    }
                },
                |e: cpal::StreamError| eprintln!("\nmic error: {e}"),
                None,
            )
            .map_err(|e| format!("{e}"))
    }};
}

/// Open the default input device; the callback downmixes to mono and resamples to 16 kHz.
/// The stream keeps capturing until it is dropped.
pub fn open(tx: mpsc::SyncSender<Vec<f32>>) -> Result<cpal::Stream, String> {
    let host = cpal::default_host();
    let device = host.default_input_device().ok_or("no input device found")?;
    let config = device.default_input_config().map_err(|e| format!("{e}"))?;
    let (rate, ch) = (config.sample_rate().0, config.channels() as usize);
    let format = config.sample_format();
    eprintln!("mic: {} @ {} Hz, {} ch, {format:?}", device.name().unwrap_or_else(|_| "default".into()), rate, ch);
    let cfg = config.config().clone();
    let stream = match format {
        cpal::SampleFormat::F32 => input_stream!(&device, &cfg, tx, rate, ch, f32, |s: f32| s),
        cpal::SampleFormat::I16 => input_stream!(&device, &cfg, tx, rate, ch, i16, |s: i16| s as f32 / 32768.0),
        cpal::SampleFormat::I32 => input_stream!(&device, &cfg, tx, rate, ch, i32, |s: i32| s as f32 / 2_147_483_648.0),
        other => Err(format!("unsupported sample format {other:?}")),
    }?;
    // cpal builds the stream paused - without play() the callback never runs
    stream.play().map_err(|e| format!("start: {e}"))?;
    Ok(stream)
}

/// Mono downmix + linear resample to 16 kHz, in whole packets.
struct Packer {
    ratio: f64,
    ch: usize,
    mono: Vec<f32>,
    pos: f64,
}

impl Packer {
    fn new(src_rate: u32, ch: usize) -> Packer {
        Packer { ratio: src_rate as f64 / super::SR as f64, ch, mono: Vec::with_capacity(8192), pos: 0.0 }
    }
    fn push(&mut self, data: &[f32]) -> Vec<f32> {
        if self.ch == 1 {
            self.mono.extend_from_slice(data);
        } else {
            for frame in data.chunks_exact(self.ch) {
                self.mono.push(frame.iter().sum::<f32>() / self.ch as f32);
            }
        }
        let mut out = Vec::new();
        while self.pos + self.ratio < (self.mono.len() - 1) as f64 {
            let i = self.pos as usize;
            let f = (self.pos - i as f64) as f32;
            out.push(self.mono[i] + (self.mono[i + 1] - self.mono[i]) * f);
            self.pos += self.ratio;
        }
        let used = self.pos as usize;
        if used > 0 {
            self.mono.drain(..used);
            self.pos -= used as f64;
        }
        out
    }
}
