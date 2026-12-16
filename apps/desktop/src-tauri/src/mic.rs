//! The real microphone, and the sound the computer plays, through cpal. The
//! audio stream lives on a thread of its own (some platforms do not let it
//! move between threads); dropping the [`Capture`] tells that thread to stop,
//! which closes the stream and the belt.
//!
//! The computer's sound (phase 20, deliverable 5) is recorded from the
//! default output as it plays: WASAPI's loopback on Windows, CoreAudio's
//! process tap on macOS 14.6 or later, and the output's "monitor" source of
//! PulseAudio (or of PipeWire through pipewire-pulse) on Linux. Think of a
//! second microphone held up to the speakers, except that it hears the
//! sound before it reaches them, so the room's echo and noise stay out.

use std::sync::mpsc::{Sender, SyncSender, sync_channel};
use std::thread::JoinHandle;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, StreamConfig};

use crate::msg::Msg;
use crate::voice::{Capture, Microphone};

/// The computer's default input device.
pub struct DefaultMicrophone;

/// The sound the computer's default output plays.
pub struct SystemSound;

struct CpalCapture {
    rate: u32,
    stop: Option<SyncSender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Capture for CpalCapture {
    fn rate(&self) -> u32 {
        self.rate
    }
}

impl Drop for CpalCapture {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Microphone for DefaultMicrophone {
    fn open(&self, belt: Sender<Vec<f32>>) -> Result<Box<dyn Capture>, Msg> {
        open_on_thread("microfone", belt, start_microphone)
    }
}

impl Microphone for SystemSound {
    fn open(&self, belt: Sender<Vec<f32>>) -> Result<Box<dyn Capture>, Msg> {
        open_on_thread("som-do-sistema", belt, start_system_sound)
    }
}

/// Opens a device's stream on the belt: the stream and its sample rate.
type Start = fn(Sender<Vec<f32>>) -> Result<(cpal::Stream, u32), Msg>;

/// Starts a stream with `start` on a thread named `name`, where it stays
/// until the returned capture is dropped.
fn open_on_thread(
    name: &str,
    belt: Sender<Vec<f32>>,
    start: Start,
) -> Result<Box<dyn Capture>, Msg> {
    let (ready_tx, ready_rx) = sync_channel::<Result<u32, Msg>>(1);
    let (stop_tx, stop_rx) = sync_channel::<()>(0);
    let thread = std::thread::Builder::new()
        .name(name.into())
        .spawn(move || match start(belt) {
            Ok((stream, rate)) => {
                let _ = ready_tx.send(Ok(rate));
                // Blocks until the capture is dropped.
                let _ = stop_rx.recv();
                drop(stream);
            }
            Err(e) => {
                let _ = ready_tx.send(Err(e));
            }
        })
        .map_err(Msg::internal)?;
    let rate = ready_rx.recv().map_err(|_| Msg::new("mic_no_reply"))??;
    Ok(Box::new(CpalCapture {
        rate,
        stop: Some(stop_tx),
        thread: Some(thread),
    }))
}

/// Opens the default input device in its own sample format and starts the stream.
/// Returns the stream, which must stay on this thread, and its sample rate.
fn start_microphone(belt: Sender<Vec<f32>>) -> Result<(cpal::Stream, u32), Msg> {
    let device = cpal::default_host()
        .default_input_device()
        .ok_or_else(|| Msg::new("mic_none"))?;
    let supported = device.default_input_config().map_err(Msg::internal)?;
    start_on(&device, &supported, belt, "mic")
}

/// Opens the default output for recording and starts the stream: on
/// Windows and macOS the output device itself takes an input stream.
#[cfg(not(target_os = "linux"))]
fn start_system_sound(belt: Sender<Vec<f32>>) -> Result<(cpal::Stream, u32), Msg> {
    let device = cpal::default_host()
        .default_output_device()
        .ok_or_else(|| Msg::new("system_sound_none"))?;
    let supported = device.default_output_config().map_err(Msg::internal)?;
    start_on(&device, &supported, belt, "system_sound")
}

/// Opens the monitor source of PulseAudio's default output (the same
/// under PipeWire, through pipewire-pulse) and starts the stream.
#[cfg(target_os = "linux")]
fn start_system_sound(belt: Sender<Vec<f32>>) -> Result<(cpal::Stream, u32), Msg> {
    let host = cpal::host_from_id(cpal::HostId::PulseAudio)
        .map_err(|e| Msg::new("system_sound_needs_pulseaudio").with("detail", e))?;
    let sink = host
        .default_output_device()
        .ok_or_else(|| Msg::new("system_sound_none"))?;
    let sink = sink.id().map_err(Msg::internal)?;
    // PulseAudio names the monitor of each output after it.
    let monitor = format!("{}.monitor", sink.id());
    let device = host
        .input_devices()
        .map_err(Msg::internal)?
        .find(|d| d.id().is_ok_and(|id| id.id() == monitor))
        .ok_or_else(|| Msg::new("system_sound_none"))?;
    let supported = device.default_input_config().map_err(Msg::internal)?;
    start_on(&device, &supported, belt, "system_sound")
}

/// Starts an input stream on `device` in its own sample format; `what`
/// names the source in the log of the stream's errors.
fn start_on(
    device: &cpal::Device,
    supported: &cpal::SupportedStreamConfig,
    belt: Sender<Vec<f32>>,
    what: &str,
) -> Result<(cpal::Stream, u32), Msg> {
    let config = supported.config();
    let rate = config.sample_rate;
    let stream = match supported.sample_format() {
        SampleFormat::F32 => build::<f32>(device, &config, belt, what),
        SampleFormat::I16 => build::<i16>(device, &config, belt, what),
        SampleFormat::I32 => build::<i32>(device, &config, belt, what),
        SampleFormat::U16 => build::<u16>(device, &config, belt, what),
        SampleFormat::I8 => build::<i8>(device, &config, belt, what),
        SampleFormat::U8 => build::<u8>(device, &config, belt, what),
        other => Err(Msg::new("mic_format_unsupported").with("format", other)),
    }?;
    stream.play().map_err(Msg::internal)?;
    Ok((stream, rate))
}

/// An input stream that mixes each frame down to one channel of `f32` samples and sends
/// it down `belt`; errors are logged under `what`.
fn build<T>(
    device: &cpal::Device,
    config: &StreamConfig,
    belt: Sender<Vec<f32>>,
    what: &str,
) -> Result<cpal::Stream, Msg>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = usize::from(config.channels.max(1));
    device
        .build_input_stream(
            *config,
            move |data: &[T], _: &cpal::InputCallbackInfo| {
                let mono: Vec<f32> = data
                    .chunks(channels)
                    .map(|frame| {
                        frame.iter().map(|s| s.to_sample::<f32>()).sum::<f32>() / frame.len() as f32
                    })
                    .collect();
                // The worker may already be gone; nothing to do then.
                let _ = belt.send(mono);
            },
            {
                let what = what.to_owned();
                move |e| eprintln!("{what}: {e}")
            },
            None,
        )
        .map_err(Msg::internal)
}
