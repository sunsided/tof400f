//! Live viewer for the TOF400F readings that the MKR firmware streams over USB serial.
//!
//! Connect the MKR running `examples/arduino-mkr1010`, start the viewer, and press
//! Connect. The viewer starts the firmware's check, shows its report, then plots the
//! streamed distance.
//!
//! ```mermaid
//! flowchart LR
//!     mkr["MKR firmware"] -- "USB CDC: report, then frames" --> link["link thread"]
//!     link -- Event --> app["App: History"]
//!     app --> ui["readout, plot, report"]
//! ```

mod history;
mod link;
mod theme;
mod ui;

use std::sync::mpsc::{self, Receiver, Sender};

use eframe::egui;

use crate::history::History;
use crate::link::{Event, Link};

/// The most report lines kept.
const MAX_REPORT_LINES: usize = 500;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("TOF400F viewer")
            .with_inner_size([1180.0, 720.0])
            .with_min_inner_size([820.0, 520.0]),
        ..Default::default()
    };

    eframe::run_native(
        "TOF400F viewer",
        options,
        Box::new(|cc| {
            theme::apply(&cc.egui_ctx);
            Ok(Box::new(App::new(cc.egui_ctx.clone())))
        }),
    )
}

/// The state of the serial connection, as the UI shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Connection {
    /// No port is open. Holds the reason of the last disconnect, if any.
    Idle(Option<String>),
    /// The port is open; no frame yet.
    Connected,
    /// Frames arrive.
    Streaming,
}

/// The viewer application.
pub struct App {
    /// The egui context, for repaints from the link thread.
    ctx: egui::Context,
    /// The serial ports, the firmware's first. Refreshed on demand.
    ports: Vec<String>,
    /// The port to connect to; empty if none.
    selected_port: String,
    /// The running link; `None` when idle.
    link: Option<Link>,
    /// The sender the next link gets.
    sender: Sender<Event>,
    /// Events from the link thread.
    events: Receiver<Event>,
    /// The connection state.
    connection: Connection,
    /// Readings and counters.
    history: History,
    /// The check report lines, oldest first.
    report: Vec<String>,
    /// The plotted time span, in seconds.
    window_seconds: f64,
    /// The time the plot froze at, in history seconds; `None` while live.
    paused_at: Option<f64>,
}

impl App {
    /// Creates the app and selects the firmware's port if one is present.
    fn new(ctx: egui::Context) -> Self {
        let (sender, events) = mpsc::channel();
        let ports = link::ports();
        let selected_port = ports.first().cloned().unwrap_or_default();

        Self {
            ctx,
            ports,
            selected_port,
            link: None,
            sender,
            events,
            connection: Connection::Idle(None),
            history: History::default(),
            report: Vec::new(),
            window_seconds: 30.0,
            paused_at: None,
        }
    }

    /// Opens the selected port.
    fn connect(&mut self) {
        if self.selected_port.is_empty() {
            return;
        }

        let ctx = self.ctx.clone();
        self.report.clear();
        self.history.clear();
        self.link = Some(Link::start(
            self.selected_port.clone(),
            self.sender.clone(),
            move || ctx.request_repaint(),
        ));
    }

    /// Closes the port.
    fn disconnect(&mut self) {
        if let Some(mut link) = self.link.take() {
            link.stop();
        }
    }

    /// Re-reads the port list, and keeps the selection if it still exists.
    fn refresh_ports(&mut self) {
        self.ports = link::ports();

        if !self.ports.contains(&self.selected_port) {
            self.selected_port = self.ports.first().cloned().unwrap_or_default();
        }
    }

    /// Applies the events the link thread sent since the last frame.
    fn drain_events(&mut self) {
        while let Ok(event) = self.events.try_recv() {
            match event {
                Event::Connected => self.connection = Connection::Connected,
                Event::Line(line) => self.push_report(line),
                Event::Frame(frame, at) => {
                    self.connection = Connection::Streaming;
                    self.history.push(frame, at);
                }
                Event::BadFrame => self.history.corrupt += 1,
                Event::Disconnected(reason) => {
                    self.link = None;
                    self.connection = Connection::Idle(reason);
                }
            }
        }
    }

    /// Appends a report line, and drops the oldest past [`MAX_REPORT_LINES`].
    fn push_report(&mut self, line: String) {
        self.report.push(line);

        if self.report.len() > MAX_REPORT_LINES {
            self.report.remove(0);
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.drain_events();
        ui::show(self, ui);

        // Keep the plot scrolling while frames arrive.
        if self.connection == Connection::Streaming && self.paused_at.is_none() {
            ui.ctx().request_repaint();
        }
    }
}
