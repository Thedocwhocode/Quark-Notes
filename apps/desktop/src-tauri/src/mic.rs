//! The real microphone, through cpal. The audio stream lives on a thread of
//! its own (some platforms do not let it move between threads); dropping the
//! [`Capture`] tells that thread to stop, which closes the stream and the belt.

use std::sync::mpsc::{Sender, SyncSender, sync_channel};
use std::thread::JoinHandle;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, StreamConfig};

use crate::msg::Msg;
use crate::voice::{Capture, Microphone};

/// The computer's default input device.
pub struct DefaultMicrophone;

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
        let (ready_tx, ready_rx) = sync_channel::<Result<u32, Msg>>(1);
        let (stop_tx, stop_rx) = sync_channel::<()>(0);
        let thread = std::thread::Builder::new()
            .name("microfone".into())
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
}

/// Opens the default input device in its own sample format and starts the stream.
/// Returns the stream, which must stay on this thread, and its sample rate.
fn start(belt: Sender<Vec<f32>>) -> Result<(cpal::Stream, u32), Msg> {
    let device = cpal::default_host()
        .default_input_device()
        .ok_or_else(|| Msg::new("mic_none"))?;
    let supported = device.default_input_config().map_err(Msg::internal)?;
    let config = supported.config();
    let rate = config.sample_rate;
    let stream = match supported.sample_format() {
        SampleFormat::F32 => build::<f32>(&device, &config, belt),
        SampleFormat::I16 => build::<i16>(&device, &config, belt),
        SampleFormat::I32 => build::<i32>(&device, &config, belt),
        SampleFormat::U16 => build::<u16>(&device, &config, belt),
        SampleFormat::I8 => build::<i8>(&device, &config, belt),
        SampleFormat::U8 => build::<u8>(&device, &config, belt),
        other => Err(Msg::new("mic_format_unsupported").with("format", other)),
    }?;
    stream.play().map_err(Msg::internal)?;
    Ok((stream, rate))
}

/// An input stream that mixes each frame down to one channel of `f32` samples and sends
/// it down `belt`.
fn build<T>(
    device: &cpal::Device,
    config: &StreamConfig,
    belt: Sender<Vec<f32>>,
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
            |e| eprintln!("microfone: {e}"),
            None,
        )
        .map_err(Msg::internal)
}
