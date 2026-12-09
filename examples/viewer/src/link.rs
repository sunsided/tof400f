//! The serial link to the MKR firmware, on a background thread.
//!
//! The firmware first prints its check report as text, then streams `tof400f-wire` frames.
//! The thread starts the firmware (Enter, then `s` to skip the I²C check), splits the
//! stream, and sends [`Event`]s to the UI.
//!
//! ```mermaid
//! stateDiagram-v2
//!     [*] --> Text: open port, send Enter
//!     Text --> Text: line, "skip" prompt sends 's'
//!     Text --> Frames: "Streaming" line or a valid frame
//!     Frames --> Frames: zero-terminated piece
//!     Frames --> [*]: port error or stop
//! ```

use std::io::{ErrorKind, Read, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use tof400f_wire::Frame;

/// The USB vendor ID of the firmware's CDC device.
pub const VENDOR_ID: u16 = 0x16C0;

/// The USB product ID of the firmware's CDC device.
pub const PRODUCT_ID: u16 = 0x27DD;

/// The firmware line that ends the text part of the stream.
const STREAMING_MARKER: &str = "Streaming distance frames";

/// The firmware prompt that asks whether to run the I²C check.
const SKIP_PROMPT: &str = "any other key to skip";

/// What the link thread reports to the UI.
#[derive(Debug)]
pub enum Event {
    /// The port is open.
    Connected,
    /// A line of the check report, without the line end.
    Line(String),
    /// A decoded frame and the time it arrived.
    Frame(Frame, Instant),
    /// A zero-terminated piece in frame mode that is no valid frame.
    BadFrame,
    /// The port closed: the reason, or `None` after [`Link::stop`].
    Disconnected(Option<String>),
}

/// A running link thread. Dropping it stops the thread.
pub struct Link {
    /// Set to ask the thread to stop.
    stop: Arc<AtomicBool>,
    /// The thread; `None` once joined.
    thread: Option<JoinHandle<()>>,
}

impl Link {
    /// Opens `port` on a new thread and sends its [`Event`]s to `events`. `wake` runs after
    /// each event, to repaint the UI.
    pub fn start(port: String, events: Sender<Event>, wake: impl Fn() + Send + 'static) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop);
        let thread = std::thread::spawn(move || {
            let send = |event| {
                let _ = events.send(event);
                wake();
            };
            let reason = run(&port, &thread_stop, &send).err();
            send(Event::Disconnected(reason));
        });

        Self {
            stop,
            thread: Some(thread),
        }
    }

    /// Stops the thread and waits for it.
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);

        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Lists the serial ports, the firmware's first.
pub fn ports() -> Vec<String> {
    let mut ports = serialport::available_ports().unwrap_or_default();
    ports.sort_by_key(|port| !is_firmware(port));
    ports.into_iter().map(|port| port.port_name).collect()
}

/// Returns `true` if `port` is the firmware's USB CDC device.
fn is_firmware(port: &serialport::SerialPortInfo) -> bool {
    matches!(
        &port.port_type,
        serialport::SerialPortType::UsbPort(usb) if usb.vid == VENDOR_ID && usb.pid == PRODUCT_ID
    )
}

/// Runs the link until `stop` is set or the port fails.
///
/// # Errors
///
/// The reason the port failed, as text for the UI.
fn run(port: &str, stop: &AtomicBool, send: &impl Fn(Event)) -> Result<(), String> {
    let mut port = serialport::new(port, 115_200)
        .timeout(Duration::from_millis(50))
        .open()
        .map_err(|error| error.to_string())?;

    // The firmware waits for a terminal (DTR) and then for Enter.
    port.write_data_terminal_ready(true)
        .map_err(|error| error.to_string())?;
    send(Event::Connected);
    std::thread::sleep(Duration::from_millis(200));
    port.write_all(b"\r").map_err(|error| error.to_string())?;

    let mut splitter = Splitter::default();
    let mut chunk = [0; 512];

    while !stop.load(Ordering::Relaxed) {
        let count = match port.read(&mut chunk) {
            Ok(count) => count,
            Err(error) if error.kind() == ErrorKind::TimedOut => continue,
            Err(error) => return Err(error.to_string()),
        };

        for &byte in &chunk[..count] {
            match splitter.push(byte) {
                Some(Event::Line(line)) if line.contains(SKIP_PROMPT) => {
                    port.write_all(b"s").map_err(|error| error.to_string())?;
                    send(Event::Line(line));
                }
                Some(event) => send(event),
                None => {}
            }
        }
    }

    Ok(())
}

/// Splits the byte stream into report lines and frames.
#[derive(Default)]
struct Splitter {
    /// The bytes since the last line end or zero byte.
    pending: Vec<u8>,
    /// `true` once the text part is over: then only zero bytes split the stream, since a
    /// frame may contain line-end bytes.
    frames: bool,
}

impl Splitter {
    /// The longest piece kept; a longer one is noise and gets dropped.
    const MAX_PENDING: usize = 4096;

    /// Takes one byte and returns the event it completes, if any.
    fn push(&mut self, byte: u8) -> Option<Event> {
        match byte {
            0 => Some(self.finish_piece()),
            b'\n' if !self.frames => self.finish_line(),
            _ => {
                if self.pending.len() >= Self::MAX_PENDING {
                    self.pending.clear();
                }

                self.pending.push(byte);
                None
            }
        }
    }

    /// Ends a zero-terminated piece: a frame, or noise.
    fn finish_piece(&mut self) -> Event {
        let decoded = tof400f_wire::decode(&self.pending);
        self.pending.clear();

        match decoded {
            Ok(frame) => {
                self.frames = true;
                Event::Frame(frame, Instant::now())
            }
            Err(_) => Event::BadFrame,
        }
    }

    /// Ends a text line; switches to frames after the streaming marker.
    fn finish_line(&mut self) -> Option<Event> {
        let line = String::from_utf8_lossy(&self.pending)
            .trim_end_matches('\r')
            .to_owned();
        self.pending.clear();

        if line.contains(STREAMING_MARKER) {
            self.frames = true;
        }

        (!line.is_empty()).then_some(Event::Line(line))
    }
}

#[cfg(test)]
mod tests {
    use tof400f_wire::{MAX_ENCODED_LEN, Reading};

    use super::*;

    /// Feeds `bytes` to `splitter` and collects the events.
    fn feed(splitter: &mut Splitter, bytes: &[u8]) -> Vec<Event> {
        bytes
            .iter()
            .filter_map(|&byte| splitter.push(byte))
            .collect()
    }

    /// Report lines come first, then frames, even frames with line-end bytes inside.
    #[test]
    fn splits_report_then_frames() {
        let mut splitter = Splitter::default();
        let text = feed(
            &mut splitter,
            b"PASS  ping: Ok(())\r\nStreaming distance frames (tof400f-wire).\r\n",
        );
        assert!(matches!(&text[..], [Event::Line(_), Event::Line(_)]));

        let frame = Frame {
            sequence: 10,
            reading: Reading::Distance {
                millimeters: 0x0A0A,
            },
        };
        let mut buffer = [0; MAX_ENCODED_LEN];
        let encoded = tof400f_wire::encode(&frame, &mut buffer).expect("buffer fits");
        let events = feed(&mut splitter, encoded);

        assert!(matches!(&events[..], [Event::Frame(decoded, _)] if *decoded == frame));
    }
}
