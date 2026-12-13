//! Native audio speaker playback via `rodio` (disabled on `wasm32`).

use rodio::buffer::SamplesBuffer;
use rodio::{OutputStream, Sink};

use crate::{AudioError, StereoBuffer};

/// Play a rendered `StereoBuffer` synchronously on the system's default audio output device.
pub fn play_buffer(buf: &StereoBuffer) -> Result<(), AudioError> {
    let (_stream, handle) =
        OutputStream::try_default().map_err(|e| AudioError::Device(e.to_string()))?;
    let sink = Sink::try_new(&handle).map_err(|e| AudioError::Device(e.to_string()))?;
    let source = SamplesBuffer::new(2, buf.sample_rate, buf.samples.clone());
    sink.append(source);
    sink.sleep_until_end();
    Ok(())
}
