//! The viewer's layout: a top bar, the readout on the left, the plot in the middle, and
//! the device report at the bottom.

use eframe::egui::{
    self, Align, CentralPanel, Color32, Layout, Margin, Panel, RichText, Sense, Stroke, Ui,
};
use egui_plot::{HLine, HoverPosition, Line, LineStyle, Plot, PlotPoints, VLine};

use crate::history::{KEEP_SECONDS, Stats};
use crate::theme::{self, ACCENT, BAD, BORDER, GOOD, MUTED, RAISED, SURFACE, WARN};
use crate::{App, Connection};

/// The plot spans the user can pick, in seconds.
const WINDOWS: [f64; 4] = [10.0, 30.0, 60.0, KEEP_SECONDS];

/// The longest distance the module measures (long distance mode), in millimeters.
const RANGE_MM: f64 = 4_000.0;

/// The longest distance of the high precision mode, in millimeters.
const HIGH_PRECISION_MM: f64 = 1_300.0;

/// Draws the whole window.
pub fn show(app: &mut App, ui: &mut Ui) {
    Panel::top("top_bar")
        .frame(panel_frame(Margin::symmetric(16, 10)))
        .show(ui, |ui| top_bar(app, ui));
    Panel::bottom("report")
        .resizable(true)
        .default_size(170.0)
        .frame(panel_frame(Margin::same(12)))
        .show(ui, |ui| report(app, ui));
    Panel::left("readout")
        .exact_size(300.0)
        .frame(panel_frame(Margin::same(16)))
        .show(ui, |ui| readout(app, ui));
    CentralPanel::default()
        .frame(egui::Frame::new().fill(theme::BACKGROUND).inner_margin(16))
        .show(ui, |ui| plot(app, ui));
}

/// The frame of the side panels.
fn panel_frame(margin: Margin) -> egui::Frame {
    egui::Frame::new()
        .fill(SURFACE)
        .inner_margin(margin)
        .stroke(Stroke::new(1.0, BORDER))
}

/// The title, the port picker, the connect button and the status pill.
fn top_bar(app: &mut App, ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("TOF400F").strong().size(18.0).color(ACCENT));
        ui.label(RichText::new("laser ranging · live").color(MUTED));
        ui.add_space(24.0);

        let idle = app.link.is_none();
        ui.add_enabled_ui(idle, |ui| port_picker(app, ui));

        if idle {
            let button = egui::Button::new(RichText::new("Connect").strong())
                .fill(ACCENT.gamma_multiply(0.25));
            if ui
                .add_enabled(!app.selected_port.is_empty(), button)
                .clicked()
            {
                app.connect();
            }
        } else if ui.button("Disconnect").clicked() {
            app.disconnect();
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            status_pill(app, ui);
        });
    });
}

/// The port combo box and its refresh button.
fn port_picker(app: &mut App, ui: &mut Ui) {
    let selected = if app.selected_port.is_empty() {
        "no serial port".to_owned()
    } else {
        app.selected_port.clone()
    };

    egui::ComboBox::from_id_salt("port")
        .selected_text(selected)
        .width(180.0)
        .show_ui(ui, |ui| {
            for port in &app.ports {
                ui.selectable_value(&mut app.selected_port, port.clone(), port);
            }
        });

    if ui
        .button("⟳")
        .on_hover_text("Refresh the port list")
        .clicked()
    {
        app.refresh_ports();
    }
}

/// A dot and a word for the connection state, with the frame rate while streaming.
fn status_pill(app: &App, ui: &mut Ui) {
    let (color, text) = match &app.connection {
        Connection::Streaming => (GOOD, format!("streaming · {} Hz", app.history.rate())),
        Connection::Connected => (WARN, "connected · waiting for the check".to_owned()),
        Connection::Idle(Some(reason)) => (BAD, format!("disconnected · {reason}")),
        Connection::Idle(None) => (MUTED, "disconnected".to_owned()),
    };

    egui::Frame::new()
        .fill(color.gamma_multiply(0.12))
        .stroke(Stroke::new(1.0, color.gamma_multiply(0.5)))
        .corner_radius(12)
        .inner_margin(Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (dot, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), Sense::hover());
                ui.painter().circle_filled(dot.center(), 4.0, color);
                ui.label(RichText::new(text).color(color));
            });
        });
}

/// The large distance, the range gauge, the window statistics and the counters.
fn readout(app: &App, ui: &mut Ui) {
    let latest = app.history.latest();

    ui.label(
        RichText::new("DISTANCE")
            .text_style(theme::caption())
            .color(MUTED),
    );
    ui.horizontal(|ui| {
        let value = latest.map_or_else(|| "—".to_owned(), |s| format!("{:.0}", s.millimeters));
        ui.label(
            RichText::new(value)
                .text_style(theme::readout())
                .color(ACCENT),
        );
        ui.label(RichText::new("mm").size(20.0).color(MUTED));
    });

    if let Some(sample) = latest {
        ui.label(RichText::new(format!("{:.3} m", sample.millimeters / 1000.0)).color(MUTED));
    }

    ui.add_space(8.0);
    gauge(ui, latest.map(|sample| sample.millimeters));
    ui.add_space(16.0);

    let window = app.window_seconds;
    ui.label(
        RichText::new(format!("LAST {window:.0} S"))
            .text_style(theme::caption())
            .color(MUTED),
    );
    stat_cards(ui, app.history.stats(window));
    ui.add_space(16.0);

    ui.label(
        RichText::new("LINK")
            .text_style(theme::caption())
            .color(MUTED),
    );
    counters(app, ui);
}

/// A bar from 0 to 4 m with the reading filled in, and a tick at the 1.3 m limit of the
/// high precision mode.
#[expect(
    clippy::cast_possible_truncation,
    reason = "shares of the bar are in 0..=1, which f32 holds"
)]
fn gauge(ui: &mut Ui, millimeters: Option<f64>) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 10.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 5.0, RAISED);

    if let Some(mm) = millimeters {
        let share = (mm / RANGE_MM).clamp(0.0, 1.0) as f32;
        let mut filled = rect;
        filled.set_width(rect.width() * share);
        painter.rect_filled(filled, 5.0, ACCENT);
    }

    let tick_x = rect.left() + rect.width() * (HIGH_PRECISION_MM / RANGE_MM) as f32;
    painter.line_segment(
        [
            egui::pos2(tick_x, rect.top() - 3.0),
            egui::pos2(tick_x, rect.bottom() + 3.0),
        ],
        Stroke::new(1.5, WARN),
    );

    ui.horizontal(|ui| {
        ui.label(RichText::new("0").small().color(MUTED));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new("4 m").small().color(MUTED));
            ui.label(
                RichText::new("│ 1.3 m high precision limit")
                    .small()
                    .color(WARN),
            );
        });
    });
}

/// Four cards: mean, standard deviation, minimum and maximum.
fn stat_cards(ui: &mut Ui, stats: Option<Stats>) {
    let value = |pick: fn(&Stats) -> f64| stats.map(|s| pick(&s));
    let cards = [
        ("mean", value(|s| s.mean)),
        ("σ", value(|s| s.std_dev)),
        ("min", value(|s| s.min)),
        ("max", value(|s| s.max)),
    ];

    egui::Grid::new("stats")
        .num_columns(2)
        .spacing([8.0, 8.0])
        .show(ui, |ui| {
            for (index, (label, value)) in cards.into_iter().enumerate() {
                stat_card(ui, label, value);

                if index % 2 == 1 {
                    ui.end_row();
                }
            }
        });
}

/// One statistic: a caption over a value in millimeters.
fn stat_card(ui: &mut Ui, label: &str, value: Option<f64>) {
    egui::Frame::new()
        .fill(RAISED)
        .corner_radius(6)
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(110.0);
            ui.label(RichText::new(label).small().color(MUTED));
            let text = value.map_or_else(|| "—".to_owned(), |v| format!("{v:.1} mm"));
            ui.label(RichText::new(text).monospace().size(16.0));
        });
}

/// Frames, lost frames, timeouts, errors and corrupt pieces; non-zero problems in color.
fn counters(app: &App, ui: &mut Ui) {
    let history = &app.history;
    let rows = [
        ("frames", history.frames, MUTED),
        ("lost", history.lost, WARN),
        ("no target", history.invalid, MUTED),
        ("timeouts", history.timeouts, WARN),
        ("errors", history.errors, BAD),
        ("corrupt", history.corrupt, BAD),
    ];

    egui::Grid::new("counters")
        .num_columns(2)
        .spacing([24.0, 4.0])
        .show(ui, |ui| {
            for (label, count, color) in rows {
                ui.label(RichText::new(label).color(MUTED));
                let color = if count == 0 || label == "frames" {
                    theme::TEXT
                } else {
                    color
                };
                ui.label(RichText::new(count.to_string()).monospace().color(color));
                ui.end_row();
            }
        });
}

/// The plot controls and the distance over time.
fn plot(app: &mut App, ui: &mut Ui) {
    plot_controls(app, ui);

    let now = app.paused_at.unwrap_or_else(|| app.history.now());
    let window = app.window_seconds;
    let live = app.paused_at.is_none();
    // Live, the plot shows exactly the window; paused, all kept samples, to pan through.
    let span = if live { window } else { KEEP_SECONDS };
    let points: PlotPoints = app
        .history
        .window(KEEP_SECONDS)
        .filter(|sample| sample.time <= now && sample.time >= now - span)
        .map(|sample| [sample.time - now, sample.millimeters])
        .collect();
    let mean = app.history.stats(window).map(|stats| stats.mean);

    Plot::new("distance")
        .allow_drag(!live)
        .allow_zoom(!live)
        .allow_scroll(!live)
        .include_x(-window)
        .include_x(0.0)
        .include_y(0.0)
        .x_axis_label("seconds")
        .y_axis_label("mm")
        .show_background(false)
        .grid_color(BORDER)
        .label_formatter(|hover| match hover {
            HoverPosition::NearDataPoint { position, .. } => {
                Some(format!("{:.1} s\n{:.0} mm", position.x, position.y))
            }
            HoverPosition::Elsewhere { .. } => None,
        })
        .show(ui, |plot| {
            if live {
                plot.set_plot_bounds_x(-window..=0.0);
                plot.set_auto_bounds([false, true]);
            }

            plot.line(
                Line::new("distance", points)
                    .color(ACCENT)
                    .width(2.0)
                    .fill(0.0)
                    .fill_alpha(0.08),
            );

            if let Some(mean) = mean {
                plot.hline(
                    HLine::new("mean", mean)
                        .color(MUTED)
                        .style(LineStyle::dashed_loose()),
                );
            }

            plot.vline(VLine::new("now", 0.0).color(BORDER));
        });
}

/// The window picker, pause and clear.
fn plot_controls(app: &mut App, ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("WINDOW")
                .text_style(theme::caption())
                .color(MUTED),
        );

        for seconds in WINDOWS {
            ui.selectable_value(&mut app.window_seconds, seconds, format!("{seconds:.0} s"));
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.button("Clear").clicked() {
                app.history.clear();
                app.paused_at = None;
            }

            let label = if app.paused_at.is_some() {
                "▶ Resume"
            } else {
                "⏸ Pause"
            };
            if ui.button(label).clicked() {
                app.paused_at = match app.paused_at {
                    Some(_) => None,
                    None => Some(app.history.now()),
                };
            }
        });
    });
}

/// The check report from the firmware, colored by result.
fn report(app: &App, ui: &mut Ui) {
    ui.label(
        RichText::new("DEVICE REPORT")
            .text_style(theme::caption())
            .color(MUTED),
    );
    egui::ScrollArea::vertical()
        .stick_to_bottom(true)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if app.report.is_empty() {
                ui.label(RichText::new("Connect to run the check.").color(MUTED));
            }

            for line in &app.report {
                ui.label(RichText::new(line).monospace().color(line_color(line)));
            }
        });
}

/// The color of a report line: green for PASS, red for FAIL, muted for INFO.
fn line_color(line: &str) -> Color32 {
    if line.starts_with("PASS") {
        GOOD
    } else if line.starts_with("FAIL") {
        BAD
    } else if line.starts_with("INFO") {
        MUTED
    } else {
        theme::TEXT
    }
}
