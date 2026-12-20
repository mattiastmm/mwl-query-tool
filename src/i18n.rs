use std::path::Path;

use serde::{Deserialize, Serialize};

/// Supported UI display languages.
/// CSV export headers, protocol error strings, and diagnostic logs remain in English.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Language {
    #[default]
    English,
    Estonian,
}

impl Language {
    pub const fn code(self) -> &'static str {
        match self {
            Language::English => "EN",
            Language::Estonian => "ET",
        }
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            Language::English => "EN — English",
            Language::Estonian => "ET — Eesti",
        }
    }

    pub const fn strings(self) -> &'static UiStrings {
        match self {
            Language::English => &EN_STRINGS,
            Language::Estonian => &ET_STRINGS,
        }
    }

    pub fn showing_items(self, visible: usize, total: usize) -> String {
        match self {
            Language::English => format!("Showing {visible} / {total} item(s)"),
            Language::Estonian => format!("Kuvatakse {visible} / {total} kirjet"),
        }
    }

    pub fn show_logs(self, count: usize) -> String {
        match self {
            Language::English => format!("Show Logs ({count})"),
            Language::Estonian => format!("Näita logisid ({count})"),
        }
    }

    pub fn hide_logs(self, count: usize) -> String {
        match self {
            Language::English => format!("Hide Logs ({count})"),
            Language::Estonian => format!("Peida logid ({count})"),
        }
    }

    pub fn query_succeeded(self, count: usize) -> String {
        match self {
            Language::English => format!("Query succeeded: {count} worklist item(s) returned."),
            Language::Estonian => format!("Päring õnnestus: leiti {count} tööloendi kirjet."),
        }
    }

    pub fn exported_rows(self, count: usize, path: &Path) -> String {
        match self {
            Language::English => format!("Exported {count} row(s) to {}", path.display()),
            Language::Estonian => format!("Eksporditi {count} rida faili {}", path.display()),
        }
    }
}

/// Complete compile-time checked UI string set for a language.
pub struct UiStrings {
    pub window_title: &'static str,

    // Top Panel — Row 1: Connection & Language
    pub pacs_ip_label: &'static str,
    pub port_label: &'static str,
    pub local_ae_label: &'static str,
    pub remote_ae_label: &'static str,
    pub modality_label: &'static str,
    pub modality_hint: &'static str,
    pub modality_preset_tooltip: &'static str,
    pub common_modalities: &'static [(&'static str, &'static str)],
    pub timeout_label: &'static str,
    pub language_label: &'static str,
    pub language_tooltip: &'static str,

    // Top Panel — Row 2: Scheduled Date & Query Execution
    pub scheduled_date_label: &'static str,
    pub single_day: &'static str,
    pub date_range: &'static str,
    pub prev_day_tooltip: &'static str,
    pub next_day_tooltip: &'static str,
    pub date_hint: &'static str,
    pub today: &'static str,
    pub tomorrow: &'static str,
    pub from_label: &'static str,
    pub to_label: &'static str,
    pub next_7_days: &'static str,
    pub query_pacs: &'static str,
    pub querying_pacs: &'static str,
    pub cancel: &'static str,
    pub cancelling_query: &'static str,

    // Top Panel — Row 3: Filter, Clear, CSV Export & Logs
    pub filter_label: &'static str,
    pub filter_hint: &'static str,
    pub clear_filter: &'static str,
    pub clear_results: &'static str,
    pub clear_results_tooltip: &'static str,
    pub csv_delimiter_label: &'static str,
    pub comma_delimiter: &'static str,
    pub semicolon_delimiter: &'static str,
    pub export_csv_btn: &'static str,
    pub export_dialog_title: &'static str,
    pub export_dialog_filter: &'static str,

    // Bottom Panel — Logs Drawer
    pub logs_heading: &'static str,
    pub copy_all: &'static str,
    pub clear_logs: &'static str,
    pub no_logs_yet: &'static str,

    // Right Panel — Worklist Item Inspector
    pub inspector_heading: &'static str,
    pub hide_empty: &'static str,
    pub close: &'static str,
    pub col_tag: &'static str,
    pub col_attribute: &'static str,
    pub col_value: &'static str,

    // Central Panel — Results Table & Empty States
    pub empty_initial: &'static str,
    pub empty_filtered: &'static str,
    pub table_headers: [&'static str; 10],
}

const EN_MODALITIES: &[(&str, &str)] = &[
    ("", "All Modalities (blank)"),
    ("ECG", "ECG — Electrocardiography"),
    ("CT", "CT — Computed Tomography"),
    ("MR", "MR — Magnetic Resonance"),
    ("US", "US — Ultrasound"),
    ("CR", "CR — Computed Radiography"),
    ("DX", "DX — Digital Radiography"),
    ("XA", "XA — X-Ray Angiography"),
    ("MG", "MG — Mammography"),
    ("NM", "NM — Nuclear Medicine"),
    ("PT", "PT — PET"),
    ("OT", "OT — Other"),
];

const ET_MODALITIES: &[(&str, &str)] = &[
    ("", "Kõik modaalsused (tühi)"),
    ("ECG", "ECG — Elektrokardiograafia (EKG)"),
    ("CT", "CT — Kompuutertomograafia"),
    ("MR", "MR — Magnetresonantstomograafia"),
    ("US", "US — Ultraheliuuring"),
    ("CR", "CR — Kompuuterradiograafia"),
    ("DX", "DX — Digitaalradiograafia"),
    ("XA", "XA — Röntgenangiograafia"),
    ("MG", "MG — Mammograafia"),
    ("NM", "NM — Nukleaarmeditsiin"),
    ("PT", "PT — Positronemissioontomograafia (PET)"),
    ("OT", "OT — Muu"),
];

pub static EN_STRINGS: UiStrings = UiStrings {
    window_title: "DICOM MWL Query Tool",

    pacs_ip_label: "PACS IP:",
    port_label: "Port:",
    local_ae_label: "Local AE:",
    remote_ae_label: "Remote AE:",
    modality_label: "Modality:",
    modality_hint: "All",
    modality_preset_tooltip: "Select a common modality",
    common_modalities: EN_MODALITIES,
    timeout_label: "Timeout (s):",
    language_label: "Language:",
    language_tooltip: "Select user interface language",

    scheduled_date_label: "Scheduled Date:",
    single_day: "Single Day",
    date_range: "Date Range",
    prev_day_tooltip: "Previous day",
    next_day_tooltip: "Next day",
    date_hint: "YYYY-MM-DD",
    today: "Today",
    tomorrow: "Tomorrow",
    from_label: "From:",
    to_label: "To:",
    next_7_days: "Next 7 Days",
    query_pacs: "Query PACS",
    querying_pacs: "Querying PACS...",
    cancel: "Cancel",
    cancelling_query: "Cancelling query...",

    filter_label: "Filter:",
    filter_hint: "Name, ID, Accession, Location...",
    clear_filter: "Clear",
    clear_results: "Clear Results",
    clear_results_tooltip: "Remove loaded patient records from memory",
    csv_delimiter_label: "CSV Delimiter:",
    comma_delimiter: "Comma (,)",
    semicolon_delimiter: "Semicolon (;)",
    export_csv_btn: "Export CSV...",
    export_dialog_title: "Export Worklist to CSV",
    export_dialog_filter: "CSV Files",

    logs_heading: "Application & DICOM Logs",
    copy_all: "Copy All",
    clear_logs: "Clear",
    no_logs_yet: "No log entries yet.",

    inspector_heading: "Worklist Item Details",
    hide_empty: "Hide empty",
    close: "Close",
    col_tag: "Tag",
    col_attribute: "Attribute",
    col_value: "Value",

    empty_initial: "Enter PACS connection details above and click \"Query PACS\".",
    empty_filtered: "No rows match the current filter.",
    table_headers: [
        "Date",
        "Time",
        "Mod",
        "Patient Name",
        "Patient ID",
        "DOB",
        "Sex",
        "Accession #",
        "Location",
        "Requested Procedure",
    ],
};

pub static ET_STRINGS: UiStrings = UiStrings {
    window_title: "DICOM MWL päringutööriist",

    pacs_ip_label: "PACS-i IP:",
    port_label: "Port:",
    local_ae_label: "Lokaalne AE:",
    remote_ae_label: "Serveri AE:",
    modality_label: "Modaalsus:",
    modality_hint: "Kõik",
    modality_preset_tooltip: "Vali levinud modaalsus",
    common_modalities: ET_MODALITIES,
    timeout_label: "Timeout (s):",
    language_label: "Keel:",
    language_tooltip: "Vali kasutajaliidese keel",

    scheduled_date_label: "Planeeritud kuupäev:",
    single_day: "Üks päev",
    date_range: "Kuupäevavahemik",
    prev_day_tooltip: "Eelmine päev",
    next_day_tooltip: "Järgmine päev",
    date_hint: "AAAA-KK-PP",
    today: "Täna",
    tomorrow: "Homme",
    from_label: "Alates:",
    to_label: "Kuni:",
    next_7_days: "Järgmised 7 päeva",
    query_pacs: "Päri PACS-ist",
    querying_pacs: "Pärimine PACS-ist...",
    cancel: "Katkesta",
    cancelling_query: "Päringu katkestamine...",

    filter_label: "Filter:",
    filter_hint: "Nimi, ID, viitenumber (ACC), asukoht...",
    clear_filter: "Tühjenda",
    clear_results: "Tühjenda tulemused",
    clear_results_tooltip: "Eemalda laaditud patsiendikirjed mälust",
    csv_delimiter_label: "CSV-eraldaja:",
    comma_delimiter: "Koma (,)",
    semicolon_delimiter: "Semikoolon (;)",
    export_csv_btn: "Ekspordi CSV...",
    export_dialog_title: "Ekspordi tööloend CSV-faili",
    export_dialog_filter: "CSV-failid",

    logs_heading: "Rakenduse ja DICOM-i logid",
    copy_all: "Kopeeri kõik",
    clear_logs: "Tühjenda",
    no_logs_yet: "Logikirjed puuduvad.",

    inspector_heading: "Tööloendi kirje üksikasjad",
    hide_empty: "Peida tühjad",
    close: "Sulge",
    col_tag: "Silt",
    col_attribute: "Atribuut",
    col_value: "Väärtus",

    empty_initial: "Sisesta ülal PACS-i ühenduse andmed ja klõpsa \"Päri PACS-ist\".",
    empty_filtered: "Ükski rida ei vasta praegusele filtrile.",
    table_headers: [
        "Kuupäev",
        "Kellaaeg",
        "Mod",
        "Patsiendi nimi",
        "Patsiendi ID",
        "Sünniaeg",
        "Sugu",
        "Viitenumber (ACC)",
        "Asukoht",
        "Tellitud protseduur",
    ],
};

#[cfg(test)]
mod tests {
    use super::{Language, EN_MODALITIES, ET_MODALITIES};

    #[test]
    fn modality_codes_match_across_languages() {
        assert_eq!(EN_MODALITIES.len(), ET_MODALITIES.len());
        for ((en_code, _), (et_code, _)) in EN_MODALITIES.iter().zip(ET_MODALITIES.iter()) {
            assert_eq!(en_code, et_code);
        }
    }

    #[test]
    fn formats_dynamic_strings() {
        assert_eq!(Language::English.showing_items(2, 5), "Showing 2 / 5 item(s)");
        assert_eq!(Language::Estonian.showing_items(2, 5), "Kuvatakse 2 / 5 kirjet");
    }
}
