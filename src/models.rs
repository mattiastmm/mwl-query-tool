use chrono::NaiveDate;
use dicom_core::Tag;
use dicom_object::InMemDicomObject;
use serde::Serialize;

use crate::i18n::Language;

/// Represents either a single scheduled date or a date range for (0040,0002).
#[derive(Debug, Clone)]
pub enum DateFilter {
    Single(NaiveDate),
    Range { start: NaiveDate, end: NaiveDate },
}

impl DateFilter {
    /// Formats the date into the DICOM DA (Date) query format:
    /// - Single day: "YYYYMMDD"
    /// - Range:      "YYYYMMDD-YYYYMMDD"
    pub fn to_dicom_da(&self) -> Result<String, String> {
        match self {
            DateFilter::Single(date) => Ok(date.format("%Y%m%d").to_string()),
            DateFilter::Range { start, end } => {
                if start > end {
                    return Err("Start date must be on or before end date.".to_string());
                }
                Ok(format!(
                    "{}-{}",
                    start.format("%Y%m%d"),
                    end.format("%Y%m%d")
                ))
            }
        }
    }
}

/// All user-configurable parameters for an MWL C-FIND query.
#[derive(Debug, Clone)]
pub struct QueryParams {
    pub ip: String,
    pub port: u16,
    pub calling_ae: String, // Local AE Title (-aet)
    pub called_ae: String,  // Remote PACS/MWL AE Title (-aec)
    pub modality: String,   // Default: "ECG"
    pub date_filter: DateFilter,
    pub timeout_secs: u64,
}


/// Flattened representation of a single MWL response covering all 33 queried tags.
/// Field order determines the CSV column order.
#[derive(Debug, Clone, Serialize)]
pub struct WorklistItem {
    // --- Most commonly scanned columns first ---
    #[serde(rename = "Scheduled Date")]
    pub scheduled_start_date: String, // (0040,0100)[0].(0040,0002)
    #[serde(rename = "Scheduled Time")]
    pub scheduled_start_time: String, // (0040,0100)[0].(0040,0003)
    #[serde(rename = "Modality")]
    pub modality: String, // (0040,0100)[0].(0008,0060)
    #[serde(rename = "Patient Name")]
    pub patient_name: String, // (0010,0010)
    #[serde(rename = "Patient ID")]
    pub patient_id: String, // (0010,0020)
    #[serde(rename = "Birth Date")]
    pub patient_birth_date: String, // (0010,0030)
    #[serde(rename = "Sex")]
    pub patient_sex: String, // (0010,0040)
    #[serde(rename = "Accession Number")]
    pub accession_number: String, // (0008,0050)
    #[serde(rename = "Requested Procedure Description")]
    pub requested_procedure_description: String, // (0032,1060)
    #[serde(rename = "Scheduled Station AE Title")]
    pub scheduled_station_ae_title: String, // (0040,0100)[0].(0040,0001)
    #[serde(rename = "Scheduled Station Name")]
    pub scheduled_station_name: String, // (0040,0100)[0].(0040,0010)
    #[serde(rename = "Scheduled Location")]
    pub scheduled_location: String, // (0040,0100)[0].(0040,0011)

    // --- Additional scheduling & procedure details ---
    #[serde(rename = "Scheduled Step Description")]
    pub scheduled_step_description: String, // (0040,0100)[0].(0040,0007)
    #[serde(rename = "Scheduled Step ID")]
    pub scheduled_step_id: String, // (0040,0100)[0].(0040,0009)
    #[serde(rename = "Requested Procedure ID")]
    pub requested_procedure_id: String, // (0040,1001)
    #[serde(rename = "Requested Procedure Code")]
    pub requested_procedure_code_seq: String, // (0032,1064) SQ
    #[serde(rename = "Reason for Requested Procedure")]
    pub reason_for_requested_procedure: String, // (0040,1002)
    #[serde(rename = "Study Instance UID")]
    pub study_instance_uid: String, // (0020,000D)

    // --- Visit & admission details ---
    #[serde(rename = "Admitting Date")]
    pub admitting_date: String, // (0038,0020)
    #[serde(rename = "Admitting Time")]
    pub admitting_time: String, // (0038,0021)
    #[serde(rename = "Admitting Diagnoses")]
    pub admitting_diagnoses_description: String, // (0008,1080)
    #[serde(rename = "Visit Comments")]
    pub visit_comments: String, // (0038,4000)

    // --- Extended patient demographics ---
    #[serde(rename = "Other Patient IDs")]
    pub other_patient_ids: String, // (0010,1000)
    #[serde(rename = "Other Patient IDs Sequence")]
    pub other_patient_ids_seq: String, // (0010,1002) SQ
    #[serde(rename = "Patient Birth Name")]
    pub patient_birth_name: String, // (0010,1005)
    #[serde(rename = "Primary Language")]
    pub patients_primary_language_code_seq: String, // (0010,0101) SQ
    #[serde(rename = "Patient Size")]
    pub patient_size: String, // (0010,1020)
    #[serde(rename = "Country of Residence")]
    pub country_of_residence: String, // (0010,2150)
    #[serde(rename = "Telephone Numbers")]
    pub patient_telephone_numbers: String, // (0010,2154)
    #[serde(rename = "Ethnic Group")]
    pub ethnic_group: String, // (0010,2160)
    #[serde(rename = "Religious Preference")]
    pub patient_religious_preference: String, // (0010,21F0)
    #[serde(rename = "Patient Comments")]
    pub patient_comments: String, // (0010,4000)
    #[serde(rename = "Character Set")]
    pub specific_character_set: String, // (0008,0005)
}

impl WorklistItem {
    /// Parses a raw DICOM MWL response dataset into a flattened `WorklistItem`.
    pub fn from_dicom(ds: &InMemDicomObject) -> Self {
        let sps = ds
            .element(Tag(0x0040, 0x0100))
            .ok()
            .and_then(|e| e.items())
            .and_then(|items| items.first());

        let sps_str = |tag: Tag| -> String {
            sps.map(|item| get_dicom_str(item, tag)).unwrap_or_default()
        };

        Self {
            scheduled_start_date: sps_str(Tag(0x0040, 0x0002)),
            scheduled_start_time: sps_str(Tag(0x0040, 0x0003)),
            modality: sps_str(Tag(0x0008, 0x0060)),
            patient_name: get_dicom_str(ds, Tag(0x0010, 0x0010)),
            patient_id: get_dicom_str(ds, Tag(0x0010, 0x0020)),
            patient_birth_date: get_dicom_str(ds, Tag(0x0010, 0x0030)),
            patient_sex: get_dicom_str(ds, Tag(0x0010, 0x0040)),
            accession_number: get_dicom_str(ds, Tag(0x0008, 0x0050)),
            requested_procedure_description: get_dicom_str(ds, Tag(0x0032, 0x1060)),
            scheduled_station_ae_title: sps_str(Tag(0x0040, 0x0001)),
            scheduled_station_name: sps_str(Tag(0x0040, 0x0010)),
            scheduled_location: sps_str(Tag(0x0040, 0x0011)),
            scheduled_step_description: sps_str(Tag(0x0040, 0x0007)),
            scheduled_step_id: sps_str(Tag(0x0040, 0x0009)),
            requested_procedure_id: get_dicom_str(ds, Tag(0x0040, 0x1001)),
            requested_procedure_code_seq: format_code_sequence(ds, Tag(0x0032, 0x1064)),
            reason_for_requested_procedure: get_dicom_str(ds, Tag(0x0040, 0x1002)),
            study_instance_uid: get_dicom_str(ds, Tag(0x0020, 0x000D)),
            admitting_date: get_dicom_str(ds, Tag(0x0038, 0x0020)),
            admitting_time: get_dicom_str(ds, Tag(0x0038, 0x0021)),
            admitting_diagnoses_description: get_dicom_str(ds, Tag(0x0008, 0x1080)),
            visit_comments: get_dicom_str(ds, Tag(0x0038, 0x4000)),
            other_patient_ids: get_dicom_str(ds, Tag(0x0010, 0x1000)),
            other_patient_ids_seq: format_other_patient_ids_sequence(ds, Tag(0x0010, 0x1002)),
            patient_birth_name: get_dicom_str(ds, Tag(0x0010, 0x1005)),
            patients_primary_language_code_seq: format_code_sequence(ds, Tag(0x0010, 0x0101)),
            patient_size: get_dicom_str(ds, Tag(0x0010, 0x1020)),
            country_of_residence: get_dicom_str(ds, Tag(0x0010, 0x2150)),
            patient_telephone_numbers: get_dicom_str(ds, Tag(0x0010, 0x2154)),
            ethnic_group: get_dicom_str(ds, Tag(0x0010, 0x2160)),
            patient_religious_preference: get_dicom_str(ds, Tag(0x0010, 0x21F0)),
            patient_comments: get_dicom_str(ds, Tag(0x0010, 0x4000)),
            specific_character_set: get_dicom_str(ds, Tag(0x0008, 0x0005)),
        }
    }

    /// Returns all 33 fields as `(DICOM Tag, Label, Value)` tuples for full detail views.
    pub fn all_fields(&self, lang: Language) -> Vec<(&'static str, &'static str, &str)> {
        let lbl = |en: &'static str, et: &'static str| match lang {
            Language::English => en,
            Language::Estonian => et,
        };

        vec![
            ("(0040,0100).(0040,0002)", lbl("Scheduled Start Date", "Planeeritud alguskuupäev"), &self.scheduled_start_date),
            ("(0040,0100).(0040,0003)", lbl("Scheduled Start Time", "Planeeritud algusaeg"), &self.scheduled_start_time),
            ("(0040,0100).(0008,0060)", lbl("Modality", "Modaalsus"), &self.modality),
            ("(0010,0010)", lbl("Patient Name", "Patsiendi nimi"), &self.patient_name),
            ("(0010,0020)", lbl("Patient ID", "Patsiendi ID"), &self.patient_id),
            ("(0010,0030)", lbl("Patient Birth Date", "Patsiendi sünnikuupäev"), &self.patient_birth_date),
            ("(0010,0040)", lbl("Patient Sex", "Patsiendi sugu"), &self.patient_sex),
            ("(0008,0050)", lbl("Accession Number", "Viitenumber (ACC)"), &self.accession_number),
            ("(0032,1060)", lbl("Requested Procedure Description", "Tellitud protseduuri kirjeldus"), &self.requested_procedure_description),
            ("(0040,0100).(0040,0001)", lbl("Scheduled Station AE Title", "Planeeritud jaama AE nimi"), &self.scheduled_station_ae_title),
            ("(0040,0100).(0040,0010)", lbl("Scheduled Station Name", "Planeeritud jaama nimi"), &self.scheduled_station_name),
            ("(0040,0100).(0040,0011)", lbl("Scheduled Location", "Planeeritud asukoht"), &self.scheduled_location),
            ("(0040,0100).(0040,0007)", lbl("Scheduled Step Description", "Planeeritud etapi kirjeldus"), &self.scheduled_step_description),
            ("(0040,0100).(0040,0009)", lbl("Scheduled Step ID", "Planeeritud etapi ID"), &self.scheduled_step_id),
            ("(0040,1001)", lbl("Requested Procedure ID", "Tellitud protseduuri ID"), &self.requested_procedure_id),
            ("(0032,1064)", lbl("Requested Procedure Code Seq", "Tellitud protseduuri koodijada"), &self.requested_procedure_code_seq),
            ("(0040,1002)", lbl("Reason for Requested Procedure", "Tellitud protseduuri põhjus"), &self.reason_for_requested_procedure),
            ("(0020,000D)", lbl("Study Instance UID", "Uuringu eksemplari UID"), &self.study_instance_uid),
            ("(0038,0020)", lbl("Admitting Date", "Vastuvõtukuupäev"), &self.admitting_date),
            ("(0038,0021)", lbl("Admitting Time", "Vastuvõtuaeg"), &self.admitting_time),
            ("(0008,1080)", lbl("Admitting Diagnoses", "Vastuvõtudiagnoosid"), &self.admitting_diagnoses_description),
            ("(0038,4000)", lbl("Visit Comments", "Visiidi märkused"), &self.visit_comments),
            ("(0010,1000)", lbl("Other Patient IDs", "Muud patsiendi ID-d"), &self.other_patient_ids),
            ("(0010,1002)", lbl("Other Patient IDs Sequence", "Muude patsiendi ID-de jada"), &self.other_patient_ids_seq),
            ("(0010,1005)", lbl("Patient Birth Name", "Patsiendi sünninimi"), &self.patient_birth_name),
            ("(0010,0101)", lbl("Primary Language Code Seq", "Põhikeele koodijada"), &self.patients_primary_language_code_seq),
            ("(0010,1020)", lbl("Patient Size", "Patsiendi pikkus"), &self.patient_size),
            ("(0010,2150)", lbl("Country of Residence", "Elukohariik"), &self.country_of_residence),
            ("(0010,2154)", lbl("Telephone Numbers", "Telefoninumbrid"), &self.patient_telephone_numbers),
            ("(0010,2160)", lbl("Ethnic Group", "Etniline rühm"), &self.ethnic_group),
            ("(0010,21F0)", lbl("Religious Preference", "Usuline kuuluvus"), &self.patient_religious_preference),
            ("(0010,4000)", lbl("Patient Comments", "Patsiendi märkused"), &self.patient_comments),
            ("(0008,0005)", lbl("Specific Character Set", "Kasutatav märgistik"), &self.specific_character_set),
        ]
    }
    /// Formats Scheduled Start Date (YYYYMMDD) as YYYY-MM-DD for table display.
    pub fn display_scheduled_date(&self) -> String {
        format_dicom_date(&self.scheduled_start_date)
    }

    /// Formats Scheduled Start Time (HHMMSS[.FFFFFF]) as HH:MM for table display.
    pub fn display_scheduled_time(&self) -> String {
        format_dicom_time(&self.scheduled_start_time)
    }

    /// Formats Patient Birth Date (YYYYMMDD) as YYYY-MM-DD for table display.
    pub fn display_birth_date(&self) -> String {
        format_dicom_date(&self.patient_birth_date)
    }
}

/// Extracts single- or multi-value DICOM string attributes safely.
fn get_dicom_str(obj: &InMemDicomObject, tag: Tag) -> String {
    let Ok(elem) = obj.element(tag) else {
        return String::new();
    };

    if let Ok(values) = elem.to_multi_str() {
        values
            .iter()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" | ")
    } else if let Ok(val) = elem.to_str() {
        val.trim().to_string()
    } else {
        String::new()
    }
}

/// Formats standard DICOM Code Sequences such as (0032,1064) and (0010,0101).
/// Example: "ECG12 (LOCAL): 12-Lead Electrocardiogram"
fn format_code_sequence(ds: &InMemDicomObject, seq_tag: Tag) -> String {
    let Some(items) = ds.element(seq_tag).ok().and_then(|e| e.items()) else {
        return String::new();
    };

    items
        .iter()
        .filter_map(|item| {
            let code = get_dicom_str(item, Tag(0x0008, 0x0100)); // CodeValue
            let scheme = get_dicom_str(item, Tag(0x0008, 0x0102)); // CodingSchemeDesignator
            let meaning = get_dicom_str(item, Tag(0x0008, 0x0104)); // CodeMeaning

            let mut parts = String::new();
            if !code.is_empty() {
                parts.push_str(&code);
            }
            if !scheme.is_empty() {
                if !parts.is_empty() {
                    parts.push(' ');
                }
                parts.push('(');
                parts.push_str(&scheme);
                parts.push(')');
            }
            if !meaning.is_empty() {
                if !parts.is_empty() {
                    parts.push_str(": ");
                }
                parts.push_str(&meaning);
            }

            if parts.is_empty() { None } else { Some(parts) }
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// Formats OtherPatientIDsSequence (0010,1002).
/// Example: "48204150001 (EE-NID)"
fn format_other_patient_ids_sequence(ds: &InMemDicomObject, seq_tag: Tag) -> String {
    let Some(items) = ds.element(seq_tag).ok().and_then(|e| e.items()) else {
        return String::new();
    };

    items
        .iter()
        .filter_map(|item| {
            let pid = get_dicom_str(item, Tag(0x0010, 0x0020)); // PatientID
            let issuer = get_dicom_str(item, Tag(0x0010, 0x0021)); // IssuerOfPatientID
            let id_type = get_dicom_str(item, Tag(0x0010, 0x0022)); // TypeOfPatientID

            let mut out = pid;
            if !issuer.is_empty() {
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push('(');
                out.push_str(&issuer);
                out.push(')');
            }
            if !id_type.is_empty() {
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push('[');
                out.push_str(&id_type);
                out.push(']');
            }

            if out.is_empty() { None } else { Some(out) }
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// Formats a DICOM DA value ("YYYYMMDD") into "YYYY-MM-DD".
/// Falls back to the raw string if the format is non-standard.
pub fn format_dicom_date(raw: &str) -> String {
    let s = raw.trim();
    if s.len() == 8 && s.bytes().all(|b| b.is_ascii_digit()) {
        format!("{}-{}-{}", &s[0..4], &s[4..6], &s[6..8])
    } else {
        s.to_string()
    }
}

/// Formats a DICOM TM value ("HHMMSS" or "HHMMSS.FFFFFF") into "HH:MM".
/// Falls back to the raw string if fewer than 4 leading digits exist.
pub fn format_dicom_time(raw: &str) -> String {
    let s = raw.trim();
    if s.len() >= 4 && s.as_bytes()[0..4].iter().all(|b| b.is_ascii_digit()) {
        format!("{}:{}", &s[0..2], &s[2..4])
    } else {
        s.to_string()
    }
}