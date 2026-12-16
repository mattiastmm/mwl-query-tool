use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::models::WorklistItem;

/// Delimiter choice for CSV export.
/// Standard CSV uses Comma, while European Windows/Excel locales often expect Semicolon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CsvDelimiter {
    Comma,
    Semicolon,
}

impl CsvDelimiter {
    pub fn as_byte(self) -> u8 {
        match self {
            CsvDelimiter::Comma => b',',
            CsvDelimiter::Semicolon => b';',
        }
    }
}

/// Neutralizes spreadsheet formula injection (CWE-1236) for Excel/Calc.
/// Prefixes values starting with `=`, `+`, `-`, `@`, tab, or CR (even after
/// leading whitespace) with a single quote so they are treated as literal text.
fn sanitize_csv_cell(value: &str) -> String {
    let trimmed_start = value.trim_start_matches([' ', '\t', '\r', '\n']);
    let triggers_formula = trimmed_start
        .chars()
        .next()
        .is_some_and(|c| matches!(c, '=' | '+' | '-' | '@'))
        || value.starts_with(['\t', '\r']);

    if triggers_formula {
        format!("'{value}")
    } else {
        value.to_string()
    }
}

/// Returns a CSV-safe clone of `WorklistItem` with every field sanitized.
/// Exhaustive struct construction ensures any newly added field must be sanitized.
fn sanitize_item(item: &WorklistItem) -> WorklistItem {
    WorklistItem {
        scheduled_start_date: sanitize_csv_cell(&item.scheduled_start_date),
        scheduled_start_time: sanitize_csv_cell(&item.scheduled_start_time),
        modality: sanitize_csv_cell(&item.modality),
        patient_name: sanitize_csv_cell(&item.patient_name),
        patient_id: sanitize_csv_cell(&item.patient_id),
        patient_birth_date: sanitize_csv_cell(&item.patient_birth_date),
        patient_sex: sanitize_csv_cell(&item.patient_sex),
        accession_number: sanitize_csv_cell(&item.accession_number),
        requested_procedure_description: sanitize_csv_cell(&item.requested_procedure_description),
        scheduled_station_ae_title: sanitize_csv_cell(&item.scheduled_station_ae_title),
        scheduled_station_name: sanitize_csv_cell(&item.scheduled_station_name),
        scheduled_location: sanitize_csv_cell(&item.scheduled_location),
        scheduled_step_description: sanitize_csv_cell(&item.scheduled_step_description),
        scheduled_step_id: sanitize_csv_cell(&item.scheduled_step_id),
        requested_procedure_id: sanitize_csv_cell(&item.requested_procedure_id),
        requested_procedure_code_seq: sanitize_csv_cell(&item.requested_procedure_code_seq),
        reason_for_requested_procedure: sanitize_csv_cell(&item.reason_for_requested_procedure),
        study_instance_uid: sanitize_csv_cell(&item.study_instance_uid),
        admitting_date: sanitize_csv_cell(&item.admitting_date),
        admitting_time: sanitize_csv_cell(&item.admitting_time),
        admitting_diagnoses_description: sanitize_csv_cell(&item.admitting_diagnoses_description),
        visit_comments: sanitize_csv_cell(&item.visit_comments),
        other_patient_ids: sanitize_csv_cell(&item.other_patient_ids),
        other_patient_ids_seq: sanitize_csv_cell(&item.other_patient_ids_seq),
        patient_birth_name: sanitize_csv_cell(&item.patient_birth_name),
        patients_primary_language_code_seq: sanitize_csv_cell(
            &item.patients_primary_language_code_seq,
        ),
        patient_size: sanitize_csv_cell(&item.patient_size),
        country_of_residence: sanitize_csv_cell(&item.country_of_residence),
        patient_telephone_numbers: sanitize_csv_cell(&item.patient_telephone_numbers),
        ethnic_group: sanitize_csv_cell(&item.ethnic_group),
        patient_religious_preference: sanitize_csv_cell(&item.patient_religious_preference),
        patient_comments: sanitize_csv_cell(&item.patient_comments),
        specific_character_set: sanitize_csv_cell(&item.specific_character_set),
    }
}

/// Writes sanitized `WorklistItem` records to a UTF-8 CSV file with a leading BOM
/// so Microsoft Excel renders international characters cleanly without executing formulas.
pub fn export_csv(
    path: &Path,
    items: &[WorklistItem],
    delimiter: CsvDelimiter,
) -> Result<(), String> {
    if items.is_empty() {
        return Err("There are no results to export.".to_string());
    }

    // Build complete CSV in memory first so serialization failures never leave partial PHI on disk.
    let mut buf = Vec::with_capacity(items.len().saturating_mul(256).max(1024));
    // UTF-8 Byte Order Mark (BOM) for Excel compatibility
    buf.extend_from_slice(&[0xEF, 0xBB, 0xBF]);

    {
        let mut writer = csv::WriterBuilder::new()
            .delimiter(delimiter.as_byte())
            .from_writer(&mut buf);

        for item in items {
            let safe_item = sanitize_item(item);
            writer
                .serialize(&safe_item)
                .map_err(|e| format!("Failed to serialize CSV row: {e}"))?;
        }

        writer
            .flush()
            .map_err(|e| format!("Failed to flush CSV buffer: {e}"))?;
    }

    fs::write(path, &buf).map_err(|e| format!("Failed to write '{}': {e}", path.display()))?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::sanitize_csv_cell;

    #[test]
    fn neutralizes_formula_prefixes() {
        assert_eq!(sanitize_csv_cell("=CMD|' /C calc'!A0"), "'=CMD|' /C calc'!A0");
        assert_eq!(sanitize_csv_cell("+372 5550101"), "'+372 5550101");
        assert_eq!(sanitize_csv_cell("-1+1"), "'-1+1");
        assert_eq!(sanitize_csv_cell("@SUM(A1:A2)"), "'@SUM(A1:A2)");
        assert_eq!(sanitize_csv_cell("  =HYPERLINK(\"http://x\")"), "'  =HYPERLINK(\"http://x\")");
        assert_eq!(sanitize_csv_cell("\t=1+1"), "'\t=1+1");
    }

    #[test]
    fn preserves_normal_text() {
        assert_eq!(sanitize_csv_cell("Kask^Ülle"), "Kask^Ülle");
        assert_eq!(sanitize_csv_cell("12-Lead ECG"), "12-Lead ECG");
        assert_eq!(sanitize_csv_cell(""), "");
    }
}