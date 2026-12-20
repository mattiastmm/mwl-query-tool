use std::net::Ipv6Addr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::thread;

use chrono::{Days, Local, NaiveDate};
use eframe::egui;
use egui_extras::{Column, TableBuilder};

use crate::config::AppConfig;
use crate::dicom_mwl;
use crate::export::{self, CsvDelimiter};
use crate::i18n::Language;
use crate::logger::{self, LogCategory};
use crate::models::{DateFilter, QueryParams, WorklistItem};

const MAX_TIMEOUT_SECS: u64 = 120;
const MAX_AE_TITLE_BYTES: usize = 16;
const MAX_MODALITY_BYTES: usize = 16;
const MAX_HOST_LEN: usize = 253;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DateMode {
    Single,
    Range,
}

#[derive(Debug, Clone)]
enum StatusMessage {
    Idle,
    QuerySucceeded { count: usize },
    ExportSucceeded { count: usize, path: PathBuf },
    Cancelling,
    Error(String),
}

pub struct MwlApp {
    // --- Connection & query inputs ---
    ip: String,
    port: String,
    calling_ae: String,
    called_ae: String,
    modality: String,
    timeout_secs: String,

    // --- Date inputs (YYYY-MM-DD) ---
    date_mode: DateMode,
    start_date_str: String,
    end_date_str: String,

    // --- Table, filter & inspector state ---
    filter_text: String,
    items: Vec<WorklistItem>,
    selected_index: Option<usize>,
    hide_empty_fields: bool,

    // --- Export, language, config & logs ---
    csv_delimiter: CsvDelimiter,
    language: Language,
    applied_title_lang: Option<Language>,
    show_logs: bool,
    status: StatusMessage,
    last_saved_config: AppConfig,

    // --- Background query channel & cancellation flag ---
    pending_query: Option<Receiver<Result<Vec<WorklistItem>, String>>>,
    cancel_flag: Option<Arc<AtomicBool>>,
}

impl Default for MwlApp {
    fn default() -> Self {
        let cfg = AppConfig::load();
        let today_str = Local::now().date_naive().format("%Y-%m-%d").to_string();

        Self {
            ip: cfg.ip.clone(),
            port: cfg.port.clone(),
            calling_ae: cfg.calling_ae.clone(),
            called_ae: cfg.called_ae.clone(),
            modality: cfg.modality.clone(),
            timeout_secs: cfg.timeout_secs.clone(),

            date_mode: DateMode::Single,
            start_date_str: today_str.clone(),
            end_date_str: today_str,

            filter_text: String::new(),
            items: Vec::new(),
            selected_index: None,
            hide_empty_fields: cfg.hide_empty_fields,

            csv_delimiter: cfg.csv_delimiter,
            language: cfg.language,
            applied_title_lang: None,
            show_logs: false,
            status: StatusMessage::Idle,
            last_saved_config: cfg,

            pending_query: None,
            cancel_flag: None,
        }
    }
}

impl MwlApp {
    fn current_config(&self) -> AppConfig {
        AppConfig {
            ip: self.ip.trim().to_string(),
            port: self.port.trim().to_string(),
            calling_ae: self.calling_ae.trim().to_string(),
            called_ae: self.called_ae.trim().to_string(),
            modality: self.modality.trim().to_string(),
            timeout_secs: self.timeout_secs.trim().to_string(),
            csv_delimiter: self.csv_delimiter,
            hide_empty_fields: self.hide_empty_fields,
            language: self.language,
        }
    }

    fn save_config_if_changed(&mut self) {
        let current = self.current_config();
        if current != self.last_saved_config {
            current.save();
            self.last_saved_config = current;
        }
    }

    fn clear_results(&mut self) {
        self.items.clear();
        self.selected_index = None;
        self.filter_text.clear();
        self.status = StatusMessage::Idle;
    }

    fn poll_background_query(&mut self) {
        let Some(rx) = &self.pending_query else {
            return;
        };

        match rx.try_recv() {
            Ok(Ok(items)) => {
                let count = items.len();
                self.items = items;
                self.selected_index = None;
                log::info!("Query succeeded: {count} worklist item(s) returned.");
                self.status = StatusMessage::QuerySucceeded { count };
                self.pending_query = None;
                self.cancel_flag = None;
            }
            Ok(Err(err)) => {
                log::error!("Query failed: {err}");
                self.items.clear();
                self.selected_index = None;
                self.status = StatusMessage::Error(err);
                self.show_logs = true;
                self.pending_query = None;
                self.cancel_flag = None;
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => {
                let msg = "Background query worker terminated unexpectedly.".to_string();
                log::error!("{msg}");
                self.items.clear();
                self.selected_index = None;
                self.status = StatusMessage::Error(msg);
                self.show_logs = true;
                self.pending_query = None;
                self.cancel_flag = None;
            }
        }
    }

    fn build_query_params(&self) -> Result<QueryParams, String> {
        let ip = validate_host(&self.ip)?;

        let port: u16 = self
            .port
            .trim()
            .parse()
            .map_err(|_| "Port must be a valid number between 1 and 65535.".to_string())?;
        if port == 0 {
            return Err("Port must be between 1 and 65535.".into());
        }

        let calling_ae = validate_ae_title("Local AE Title", &self.calling_ae)?;
        let called_ae = validate_ae_title("Remote AE Title", &self.called_ae)?;
        let modality = validate_modality(&self.modality)?;

        let timeout_secs: u64 = self
            .timeout_secs
            .trim()
            .parse()
            .ok()
            .filter(|&t| (1..=MAX_TIMEOUT_SECS).contains(&t))
            .ok_or_else(|| format!("Timeout must be between 1 and {MAX_TIMEOUT_SECS} seconds."))?;

        let start = parse_date(&self.start_date_str)
            .ok_or_else(|| "Start date must be in YYYY-MM-DD format.".to_string())?;

        let date_filter = match self.date_mode {
            DateMode::Single => DateFilter::Single(start),
            DateMode::Range => {
                let end = parse_date(&self.end_date_str)
                    .ok_or_else(|| "End date must be in YYYY-MM-DD format.".to_string())?;
                if start > end {
                    return Err("Start date must be on or before end date.".into());
                }
                DateFilter::Range { start, end }
            }
        };

        Ok(QueryParams {
            ip,
            port,
            calling_ae,
            called_ae,
            modality,
            date_filter,
            timeout_secs,
        })
    }

    fn start_query(&mut self, ctx: &egui::Context) {
        let params = match self.build_query_params() {
            Ok(p) => p,
            Err(msg) => {
                log::warn!("Invalid query input: {msg}");
                self.status = StatusMessage::Error(msg);
                return;
            }
        };

        self.save_config_if_changed();

        // Clear previous patient list immediately so a failed/cancelled query
        // can never leave stale results visible or exportable.
        self.items.clear();
        self.selected_index = None;

        let (tx, rx) = mpsc::channel();
        let cancel_flag = Arc::new(AtomicBool::new(false));
        let worker_cancel = Arc::clone(&cancel_flag);
        let repaint_ctx = ctx.clone();

        self.status = StatusMessage::Idle;
        self.pending_query = Some(rx);
        self.cancel_flag = Some(cancel_flag);

        thread::spawn(move || {
            let result = dicom_mwl::run_mwl_query(&params, &worker_cancel);
            let _ = tx.send(result);
            repaint_ctx.request_repaint();
        });
    }

    fn cancel_query(&mut self) {
        if let Some(flag) = &self.cancel_flag {
            flag.store(true, Ordering::Relaxed);
            log::warn!("Cancellation requested by user (waiting for current socket read)...");
            self.status = StatusMessage::Cancelling;
        }
    }

    fn export_visible_to_csv(&mut self, visible_indices: &[usize]) {
        if visible_indices.is_empty() {
            let msg = "No rows available to export.".to_string();
            log::warn!("{msg}");
            self.status = StatusMessage::Error(msg);
            return;
        }

        let t = self.language.strings();
        let default_name = format!("mwl_export_{}.csv", Local::now().format("%Y%m%d_%H%M%S"));

        let Some(path) = rfd::FileDialog::new()
            .set_title(t.export_dialog_title)
            .set_file_name(&default_name)
            .add_filter(t.export_dialog_filter, &["csv"])
            .save_file()
        else {
            log::info!("CSV export cancelled by user.");
            return;
        };

        let export_rows: Vec<WorklistItem> = visible_indices
            .iter()
            .map(|&idx| self.items[idx].clone())
            .collect();

        match export::export_csv(&path, &export_rows, self.csv_delimiter) {
            Ok(()) => {
                let file_name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("export.csv");
                log::info!("Exported {} row(s) to CSV ({file_name}).", export_rows.len());
                self.status = StatusMessage::ExportSucceeded {
                    count: export_rows.len(),
                    path,
                };
            }
            Err(err) => {
                log::error!("CSV export failed: {err}");
                self.status = StatusMessage::Error(err);
                self.show_logs = true;
            }
        }
        self.save_config_if_changed();
    }

    fn filtered_indices(&self) -> Vec<usize> {
        let needle = self.filter_text.trim().to_lowercase();
        if needle.is_empty() {
            return (0..self.items.len()).collect();
        }

        self.items
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                item.patient_name.to_lowercase().contains(&needle)
                    || item.patient_id.to_lowercase().contains(&needle)
                    || item.accession_number.to_lowercase().contains(&needle)
                    || item
                        .requested_procedure_description
                        .to_lowercase()
                        .contains(&needle)
                    || item.scheduled_station_name.to_lowercase().contains(&needle)
                    || item
                        .scheduled_station_ae_title
                        .to_lowercase()
                        .contains(&needle)
                    || item.scheduled_start_date.to_lowercase().contains(&needle)
                    || item
                        .display_scheduled_date()
                        .to_lowercase()
                        .contains(&needle)
                    || item.scheduled_location.to_lowercase().contains(&needle)
            })
            .map(|(i, _)| i)
            .collect()
    }

    fn shift_start_date(&mut self, delta_days: i64) {
        let base = parse_date(&self.start_date_str).unwrap_or_else(|| Local::now().date_naive());
        let shifted = if delta_days >= 0 {
            base.checked_add_days(Days::new(delta_days as u64))
        } else {
            base.checked_sub_days(Days::new(delta_days.unsigned_abs()))
        };
        if let Some(d) = shifted {
            self.start_date_str = d.format("%Y-%m-%d").to_string();
        }
    }
}

impl Drop for MwlApp {
    fn drop(&mut self) {
        self.save_config_if_changed();
    }
}

impl eframe::App for MwlApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll_background_query();

        let is_busy = self.pending_query.is_some();
        let visible_indices = self.filtered_indices();

        // Keep inspector aligned with the active filter so hidden patients are never shown.
        if let Some(sel_idx) = self.selected_index {
            if !visible_indices.contains(&sel_idx) {
                self.selected_index = None;
            }
        }

        let log_count = logger::len();

        if self.applied_title_lang != Some(self.language) {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Title(
                self.language.strings().window_title.to_string(),
            ));
            self.applied_title_lang = Some(self.language);
        }

        // 1. TOP PANEL: Query controls & toolbar
        egui::Panel::top("query_bar").show(ui, |ui| {
            ui.add_space(4.0);

            // Row 1: Connection parameters & language switcher
            ui.horizontal_wrapped(|ui| {
                let t = self.language.strings();

                ui.label(t.pacs_ip_label);
                ui.add(
                    egui::TextEdit::singleline(&mut self.ip)
                        .desired_width(130.0)
                        .hint_text("10.0.0.10"),
                );

                ui.label(t.port_label);
                ui.add(egui::TextEdit::singleline(&mut self.port).desired_width(55.0));

                ui.label(t.local_ae_label);
                ui.add(
                    egui::TextEdit::singleline(&mut self.calling_ae)
                        .desired_width(120.0)
                        .hint_text("LOCAL_AE"),
                );

                ui.label(t.remote_ae_label);
                ui.add(
                    egui::TextEdit::singleline(&mut self.called_ae)
                        .desired_width(120.0)
                        .hint_text("PACS_MWL"),
                );

                // Editable Modality input + compact preset dropdown
                ui.label(t.modality_label);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    ui.add(
                        egui::TextEdit::singleline(&mut self.modality)
                            .desired_width(52.0)
                            .hint_text(t.modality_hint),
                    );
                    egui::ComboBox::from_id_salt("modality_presets")
                        .selected_text("")
                        .width(20.0)
                        .show_ui(ui, |ui| {
                            for &(code, label) in t.common_modalities {
                                let is_selected = self.modality.trim().eq_ignore_ascii_case(code);
                                if ui.selectable_label(is_selected, label).clicked() {
                                    self.modality = code.to_string();
                                }
                            }
                        })
                        .response
                        .on_hover_text(t.modality_preset_tooltip);
                });

                ui.label(t.timeout_label);
                ui.add(egui::TextEdit::singleline(&mut self.timeout_secs).desired_width(35.0));

                ui.separator();

                ui.label(t.language_label);
                let prev_lang = self.language;
                egui::ComboBox::from_id_salt("ui_language")
                    .selected_text(self.language.code())
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut self.language,
                            Language::English,
                            Language::English.display_name(),
                        );
                        ui.selectable_value(
                            &mut self.language,
                            Language::Estonian,
                            Language::Estonian.display_name(),
                        );
                    })
                    .response
                    .on_hover_text(t.language_tooltip);

                if self.language != prev_lang {
                    self.save_config_if_changed();
                }
            });

            let t = self.language.strings();

            ui.add_space(4.0);

            // Row 2: Date controls + Query / Cancel action
            ui.horizontal_wrapped(|ui| {
                ui.label(t.scheduled_date_label);
                ui.radio_value(&mut self.date_mode, DateMode::Single, t.single_day);
                ui.radio_value(&mut self.date_mode, DateMode::Range, t.date_range);

                ui.separator();

                match self.date_mode {
                    DateMode::Single => {
                        if ui.button("<").on_hover_text(t.prev_day_tooltip).clicked() {
                            self.shift_start_date(-1);
                        }
                        ui.add(
                            egui::TextEdit::singleline(&mut self.start_date_str)
                                .desired_width(90.0)
                                .hint_text(t.date_hint),
                        );
                        if ui.button(">").on_hover_text(t.next_day_tooltip).clicked() {
                            self.shift_start_date(1);
                        }
                        if ui.button(t.today).clicked() {
                            let d = Local::now().date_naive();
                            self.start_date_str = d.format("%Y-%m-%d").to_string();
                        }
                        if ui.button(t.tomorrow).clicked() {
                            if let Some(d) =
                                Local::now().date_naive().checked_add_days(Days::new(1))
                            {
                                self.start_date_str = d.format("%Y-%m-%d").to_string();
                            }
                        }
                    }
                    DateMode::Range => {
                        ui.label(t.from_label);
                        ui.add(
                            egui::TextEdit::singleline(&mut self.start_date_str)
                                .desired_width(90.0)
                                .hint_text(t.date_hint),
                        );
                        ui.label(t.to_label);
                        ui.add(
                            egui::TextEdit::singleline(&mut self.end_date_str)
                                .desired_width(90.0)
                                .hint_text(t.date_hint),
                        );
                        if ui.button(t.today).clicked() {
                            let d = Local::now().date_naive().format("%Y-%m-%d").to_string();
                            self.start_date_str = d.clone();
                            self.end_date_str = d;
                        }
                        if ui.button(t.next_7_days).clicked() {
                            let today = Local::now().date_naive();
                            self.start_date_str = today.format("%Y-%m-%d").to_string();
                            if let Some(end) = today.checked_add_days(Days::new(6)) {
                                self.end_date_str = end.format("%Y-%m-%d").to_string();
                            }
                        }
                    }
                }

                ui.separator();

                let query_btn = ui.add_enabled(
                    !is_busy,
                    egui::Button::new(egui::RichText::new(t.query_pacs).strong()),
                );
                if query_btn.clicked() {
                    self.start_query(ui.ctx());
                }

                if is_busy {
                    ui.spinner();
                    ui.label(t.querying_pacs);
                    if ui.button(t.cancel).clicked() {
                        self.cancel_query();
                    }
                }
            });

            ui.separator();

            // Row 3: Search filter, Clear Results, CSV export, and Logs toggle
            ui.horizontal_wrapped(|ui| {
                ui.label(t.filter_label);
                ui.add(
                    egui::TextEdit::singleline(&mut self.filter_text)
                        .desired_width(235.0)
                        .hint_text(t.filter_hint),
                );
                if !self.filter_text.is_empty() && ui.button(t.clear_filter).clicked() {
                    self.filter_text.clear();
                }

                ui.label(
                    self.language
                        .showing_items(visible_indices.len(), self.items.len()),
                );

                let can_clear = !is_busy && !self.items.is_empty();
                if ui
                    .add_enabled(can_clear, egui::Button::new(t.clear_results))
                    .on_hover_text(t.clear_results_tooltip)
                    .clicked()
                {
                    self.clear_results();
                }

                ui.separator();

                ui.label(t.csv_delimiter_label);
                egui::ComboBox::from_id_salt("csv_delimiter")
                    .selected_text(match self.csv_delimiter {
                        CsvDelimiter::Comma => t.comma_delimiter,
                        CsvDelimiter::Semicolon => t.semicolon_delimiter,
                    })
                    .width(115.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut self.csv_delimiter,
                            CsvDelimiter::Semicolon,
                            t.semicolon_delimiter,
                        );
                        ui.selectable_value(
                            &mut self.csv_delimiter,
                            CsvDelimiter::Comma,
                            t.comma_delimiter,
                        );
                    });

                let can_export = !is_busy && !visible_indices.is_empty();
                if ui
                    .add_enabled(can_export, egui::Button::new(t.export_csv_btn))
                    .clicked()
                {
                    self.export_visible_to_csv(&visible_indices);
                }

                ui.separator();

                let log_label = if self.show_logs {
                    self.language.hide_logs(log_count)
                } else {
                    self.language.show_logs(log_count)
                };
                if ui.button(log_label).clicked() {
                    self.show_logs = !self.show_logs;
                }
            });

            // Status banner
            match &self.status {
                StatusMessage::Idle => {}
                StatusMessage::QuerySucceeded { count } => {
                    let msg = self.language.query_succeeded(*count);
                    ui.add_space(2.0);
                    ui.label(egui::RichText::new(msg).color(egui::Color32::from_rgb(60, 175, 95)));
                }
                StatusMessage::ExportSucceeded { count, path } => {
                    let msg = self.language.exported_rows(*count, path);
                    ui.add_space(2.0);
                    ui.label(egui::RichText::new(msg).color(egui::Color32::from_rgb(60, 175, 95)));
                }
                StatusMessage::Cancelling => {
                    ui.add_space(2.0);
                    ui.label(
                        egui::RichText::new(t.cancelling_query)
                            .color(egui::Color32::from_rgb(225, 80, 80)),
                    );
                }
                StatusMessage::Error(msg) => {
                    ui.add_space(2.0);
                    ui.label(egui::RichText::new(msg).color(egui::Color32::from_rgb(225, 80, 80)));
                }
            }

            ui.add_space(4.0);
        });

        let t = self.language.strings();

        // 2. BOTTOM PANEL: Unified Application & DICOM Log Drawer
        if self.show_logs {
            let log_entries = logger::entries();
            egui::Panel::bottom("log_panel")
                .resizable(true)
                .default_size(160.0)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.strong(t.logs_heading);
                        if ui.small_button(t.copy_all).clicked() {
                            let all_text = log_entries
                                .iter()
                                .map(|e| e.format_line())
                                .collect::<Vec<_>>()
                                .join("\n");
                            ui.ctx().copy_text(all_text);
                        }
                        if ui.small_button(t.clear_logs).clicked() {
                            logger::clear();
                        }
                    });
                    ui.separator();
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .stick_to_bottom(true)
                        .show(ui, |ui| {
                            if log_entries.is_empty() {
                                ui.weak(t.no_logs_yet);
                            } else {
                                let dark = ui.visuals().dark_mode;
                                for entry in &log_entries {
                                    let color = match entry.category {
                                        LogCategory::Error => egui::Color32::from_rgb(230, 85, 85),
                                        LogCategory::Warn => {
                                            if dark {
                                                egui::Color32::from_rgb(235, 185, 70)
                                            } else {
                                                egui::Color32::from_rgb(175, 115, 0)
                                            }
                                        }
                                        LogCategory::Dicom => {
                                            if dark {
                                                egui::Color32::from_rgb(120, 200, 185)
                                            } else {
                                                egui::Color32::from_rgb(20, 115, 100)
                                            }
                                        }
                                        LogCategory::Info => ui.visuals().text_color(),
                                    };
                                    ui.label(
                                        egui::RichText::new(entry.format_line())
                                            .monospace()
                                            .color(color),
                                    );
                                }
                            }
                        });
                });
        }

        // 3. RIGHT PANEL: Full 33-tag row inspector
        if let Some(sel_idx) = self.selected_index {
            if let Some(item) = self.items.get(sel_idx).cloned() {
                let lang = self.language;
                let mut close_inspector = false;
                egui::Panel::right("inspector_panel")
                    .resizable(true)
                    .default_size(400.0)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.strong(t.inspector_heading);
                            ui.checkbox(&mut self.hide_empty_fields, t.hide_empty);
                            if ui.small_button(t.close).clicked() {
                                close_inspector = true;
                            }
                        });
                        ui.separator();

                        egui::ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                egui::Grid::new("inspector_grid")
                                    .num_columns(3)
                                    .striped(true)
                                    .spacing([10.0, 4.0])
                                    .show(ui, |ui| {
                                        ui.strong(t.col_tag);
                                        ui.strong(t.col_attribute);
                                        ui.strong(t.col_value);
                                        ui.end_row();

                                        for (tag, label, value) in item.all_fields(lang) {
                                            if self.hide_empty_fields && value.is_empty() {
                                                continue;
                                            }
                                            ui.monospace(tag);
                                            ui.label(label);
                                            ui.label(value);
                                            ui.end_row();
                                        }
                                    });
                            });
                    });

                if close_inspector {
                    self.selected_index = None;
                }
            } else {
                self.selected_index = None;
            }
        }

        // 4. CENTRAL PANEL: Interactive worklist results table
        egui::CentralPanel::default().show(ui, |ui| {
            if self.items.is_empty() {
                ui.centered_and_justified(|ui| {
                    ui.weak(t.empty_initial);
                });
                return;
            }

            if visible_indices.is_empty() {
                ui.centered_and_justified(|ui| {
                    ui.weak(t.empty_filtered);
                });
                return;
            }

            let mut newly_selected = None;

            let text_selection = ui.visuals().selection;
            let row_highlight = if ui.visuals().dark_mode {
                egui::Color32::from_rgb(48, 56, 68)
            } else {
                egui::Color32::from_rgb(220, 228, 238)
            };

            ui.scope(|ui| {
                ui.visuals_mut().selection.bg_fill = row_highlight;

                TableBuilder::new(ui)
                    .id_salt("results_table")
                    .striped(true)
                    .resizable(true)
                    .sense(egui::Sense::click())
                    .column(Column::initial(92.0)) // Scheduled Date (YYYY-MM-DD)
                    .column(Column::initial(66.0)) // Scheduled Time (HH:MM)
                    .column(Column::initial(55.0)) // Modality
                    .column(Column::initial(160.0)) // Patient Name
                    .column(Column::initial(100.0)) // Patient ID
                    .column(Column::initial(92.0)) // Birth Date (YYYY-MM-DD)
                    .column(Column::initial(46.0)) // Sex
                    .column(Column::initial(132.0)) // Accession # / Viitenumber (ACC)
                    .column(Column::initial(110.0)) // Location
                    .column(Column::remainder()) // Requested Procedure
                    .header(24.0, |mut header| {
                        for title in t.table_headers {
                            header.col(|ui| {
                                ui.strong(title);
                            });
                        }
                    })
                    .body(|body| {
                        body.rows(22.0, visible_indices.len(), |mut row| {
                            let item_idx = visible_indices[row.index()];
                            let item = &self.items[item_idx];
                            row.set_selected(self.selected_index == Some(item_idx));

                            let sched_date = item.display_scheduled_date();
                            let sched_time = item.display_scheduled_time();
                            let dob = item.display_birth_date();

                            row.col(|ui| table_cell(ui, &sched_date, text_selection));
                            row.col(|ui| table_cell(ui, &sched_time, text_selection));
                            row.col(|ui| table_cell(ui, &item.modality, text_selection));
                            row.col(|ui| table_cell(ui, &item.patient_name, text_selection));
                            row.col(|ui| table_cell(ui, &item.patient_id, text_selection));
                            row.col(|ui| table_cell(ui, &dob, text_selection));
                            row.col(|ui| table_cell(ui, &item.patient_sex, text_selection));
                            row.col(|ui| table_cell(ui, &item.accession_number, text_selection));
                            row.col(|ui| table_cell(ui, &item.scheduled_location, text_selection));
                            row.col(|ui| {
                                table_cell(
                                    ui,
                                    &item.requested_procedure_description,
                                    text_selection,
                                )
                            });

                            if row.response().clicked() {
                                newly_selected = Some(item_idx);
                            }
                        });
                    });
            });

            if let Some(idx) = newly_selected {
                self.selected_index = Some(idx);
            }
        });
    }
}

fn table_cell(ui: &mut egui::Ui, text: &str, text_selection: egui::style::Selection) {
    ui.visuals_mut().selection = text_selection;
    ui.label(text);
}

fn parse_date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok()
}

/// Validates an IPv4 address, IPv6 address (with or without brackets), or DNS hostname.
fn validate_host(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("PACS IP / Hostname is required.".into());
    }
    if trimmed.len() > MAX_HOST_LEN {
        return Err(format!(
            "PACS IP / Hostname must be at most {MAX_HOST_LEN} characters."
        ));
    }

    let bare = trimmed
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(trimmed);

    if bare.parse::<Ipv6Addr>().is_ok() {
        return Ok(bare.to_string());
    }

    if trimmed.contains(':') {
        return Err(
            "Enter the port in the Port field rather than inside PACS IP / Hostname.".into(),
        );
    }

    if !trimmed
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
    {
        return Err(
            "PACS IP / Hostname may only contain letters, digits, dots, hyphens, or an IPv6 address."
                .into(),
        );
    }

    Ok(trimmed.to_string())
}

/// Validates DICOM VR::AE (Application Entity): 1..=16 printable ASCII bytes, no backslash.
fn validate_ae_title(label: &str, raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(format!("{label} is required."));
    }
    if trimmed.len() > MAX_AE_TITLE_BYTES {
        return Err(format!(
            "{label} must be at most {MAX_AE_TITLE_BYTES} ASCII characters."
        ));
    }
    if !trimmed
        .bytes()
        .all(|b| (0x20..=0x7E).contains(&b) && b != b'\\')
    {
        return Err(format!(
            "{label} must contain only printable ASCII characters (no backslash)."
        ));
    }
    Ok(trimmed.to_string())
}

/// Validates DICOM VR::CS (Code String) for Modality: blank (all) or 1..=16 A-Z/0-9/_/space.
fn validate_modality(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    let normalized = trimmed.to_ascii_uppercase();
    if normalized.len() > MAX_MODALITY_BYTES {
        return Err(format!(
            "Modality must be at most {MAX_MODALITY_BYTES} characters."
        ));
    }
    if !normalized
        .bytes()
        .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_' || b == b' ')
    {
        return Err(
            "Modality must contain only letters, digits, underscores, or spaces (leave blank for all)."
                .into(),
        );
    }
    Ok(normalized)
}

#[cfg(test)]
mod tests {
    use super::{validate_ae_title, validate_host, validate_modality};

    #[test]
    fn validates_hosts() {
        assert_eq!(validate_host("10.0.0.10").unwrap(), "10.0.0.10");
        assert_eq!(validate_host("pacs.hospital.local").unwrap(), "pacs.hospital.local");
        assert_eq!(validate_host("[::1]").unwrap(), "::1");
        assert_eq!(validate_host("2001:db8::1").unwrap(), "2001:db8::1");
        assert!(validate_host("10.0.0.10:104").is_err());
        assert!(validate_host("10.0.0.10 evil").is_err());
    }

    #[test]
    fn validates_ae_and_modality() {
        assert_eq!(validate_ae_title("Local AE", "ECG_CART_01").unwrap(), "ECG_CART_01");
        assert!(validate_ae_title("Local AE", "TOO_LONG_AE_TITLE_17").is_err());
        assert!(validate_ae_title("Local AE", r"BAD\AE").is_err());

        assert_eq!(validate_modality("").unwrap(), "");
        assert_eq!(validate_modality("ecg").unwrap(), "ECG");
        assert!(validate_modality("ECG*").is_err());
        assert!(validate_modality(r"ECG\CT").is_err());
    }
}