use std::net::Ipv6Addr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use dicom_core::value::DataSetSequence;
use dicom_core::{DataElement, PrimitiveValue, Tag, VR};
use dicom_encoding::TransferSyntaxIndex;
use dicom_object::InMemDicomObject;
use dicom_transfer_syntax_registry::entries::IMPLICIT_VR_LITTLE_ENDIAN;
use dicom_transfer_syntax_registry::TransferSyntaxRegistry;
use dicom_ul::association::ClientAssociationOptions;
use dicom_ul::pdu::{PDataValue, PDataValueType, Pdu, PresentationContextResultReason};

use crate::models::{QueryParams, WorklistItem};

/// Modality Worklist Information Model - FIND SOP Class UID
const MWL_FIND_SOP_CLASS_UID: &str = "1.2.840.10008.5.1.4.31";

/// Defensive limits against runaway queries or misbehaving peers.
const MAX_WORKLIST_ITEMS: usize = 10_000;
const MAX_COMMAND_PDU_BYTES: usize = 64 * 1024; // 64 KiB
const MAX_DATASET_PDU_BYTES: usize = 4 * 1024 * 1024; // 4 MiB
const MAX_UNEXPECTED_PDUS: usize = 16;
const MAX_TOTAL_QUERY_SECS: u64 = 300;

/// Formats `host:port`, adding brackets around bare IPv6 literals.
fn format_socket_addr(host: &str, port: u16) -> String {
    let bare = host.trim().trim_start_matches('[').trim_end_matches(']');
    if bare.parse::<Ipv6Addr>().is_ok() {
        format!("[{bare}]:{port}")
    } else {
        format!("{bare}:{port}")
    }
}

/// Runs a Modality Worklist C-FIND query and returns all matching worklist items.
pub fn run_mwl_query(
    params: &QueryParams,
    cancel_flag: &AtomicBool,
) -> Result<Vec<WorklistItem>, String> {
    if cancel_flag.load(Ordering::Relaxed) {
        return Err("Query cancelled by user.".to_string());
    }

    let date_str = params.date_filter.to_dicom_da()?;
    let addr = format_socket_addr(&params.ip, params.port);
    let timeout = Duration::from_secs(params.timeout_secs);
    let overall_timeout = Duration::from_secs(
        params
            .timeout_secs
            .saturating_mul(4)
            .clamp(params.timeout_secs.max(30), MAX_TOTAL_QUERY_SECS),
    );
    let started_at = Instant::now();

    log::info!(
        target: "dicom",
        "Connecting to {} (Local AE: '{}', Remote AE: '{}')...",
        addr, params.calling_ae, params.called_ae
    );

    // 1. Negotiate DICOM Association
    let mut association = ClientAssociationOptions::new()
        .calling_ae_title(params.calling_ae.trim())
        .called_ae_title(params.called_ae.trim())
        .with_abstract_syntax(MWL_FIND_SOP_CLASS_UID)
        .read_timeout(timeout)
        .write_timeout(timeout)
        .establish(&addr)
        .map_err(|e| format!("Failed to establish DICOM association with {addr}: {e}"))?;

    if cancel_flag.load(Ordering::Relaxed) {
        drop(association);
        return Err("Query cancelled by user.".to_string());
    }

    let pc = association
        .presentation_contexts()
        .iter()
        .find(|pc| pc.reason == PresentationContextResultReason::Acceptance)
        .cloned()
        .ok_or_else(|| {
            "Server rejected the MWL-FIND presentation context (1.2.840.10008.5.1.4.31)."
                .to_string()
        })?;

    let data_ts = TransferSyntaxRegistry
        .get(&pc.transfer_syntax)
        .ok_or_else(|| format!("Unsupported negotiated transfer syntax: {}", pc.transfer_syntax))?;

    let cmd_ts = IMPLICIT_VR_LITTLE_ENDIAN.erased();

    log::info!(
        target: "dicom",
        "Association accepted. Presentation Context ID: {}, Transfer Syntax: {}",
        pc.id,
        data_ts.name()
    );

    // 2. Build and serialize C-FIND-RQ Command + Identifier Dataset
    let cmd_obj = build_c_find_rq_command();
    let query_obj = build_mwl_identifier_dataset(&params.modality, &date_str);

    let mut cmd_bytes = Vec::new();
    cmd_obj
        .write_dataset_with_ts(&mut cmd_bytes, &cmd_ts)
        .map_err(|e| format!("Failed to encode C-FIND-RQ command: {e}"))?;

    let mut data_bytes = Vec::new();
    query_obj
        .write_dataset_with_ts(&mut data_bytes, data_ts)
        .map_err(|e| format!("Failed to encode MWL query dataset: {e}"))?;

    let modality_display = if params.modality.trim().is_empty() {
        "*"
    } else {
        params.modality.trim()
    };
    log::info!(
        target: "dicom",
        "Sending C-FIND-RQ (Modality='{}', ScheduledDate='{}')...",
        modality_display,
        date_str
    );

    association
        .send(&Pdu::PData {
            data: vec![PDataValue {
                presentation_context_id: pc.id,
                value_type: PDataValueType::Command,
                is_last: true,
                data: cmd_bytes,
            }],
        })
        .map_err(|e| format!("Failed to send C-FIND command PDU: {e}"))?;

    association
        .send(&Pdu::PData {
            data: vec![PDataValue {
                presentation_context_id: pc.id,
                value_type: PDataValueType::Data,
                is_last: true,
                data: data_bytes,
            }],
        })
        .map_err(|e| format!("Failed to send C-FIND dataset PDU: {e}"))?;

    // 3. Receive C-FIND-RSP loop with strict memory, PDU, and time bounds
    let mut items = Vec::new();
    let mut cmd_buf = Vec::new();
    let mut data_buf = Vec::new();
    let mut unexpected_pdus: usize = 0;
    let mut done = false;

    while !done {
        if cancel_flag.load(Ordering::Relaxed) {
            drop(association);
            return Err("Query cancelled by user.".to_string());
        }
        if started_at.elapsed() > overall_timeout {
            drop(association);
            return Err(format!(
                "Query exceeded maximum total duration ({}s). Narrow your date range or modality filter.",
                overall_timeout.as_secs()
            ));
        }

        let pdu = association
            .receive()
            .map_err(|e| format!("Error receiving PDU from server: {e}"))?;

        match pdu {
            Pdu::PData { data } => {
                for pdv in data {
                    match pdv.value_type {
                        PDataValueType::Command => {
                            if cmd_buf.len().saturating_add(pdv.data.len()) > MAX_COMMAND_PDU_BYTES
                            {
                                drop(association);
                                return Err(format!(
                                    "C-FIND-RSP command exceeded safety limit ({MAX_COMMAND_PDU_BYTES} bytes)."
                                ));
                            }
                            cmd_buf.extend_from_slice(&pdv.data);

                            if pdv.is_last {
                                let rsp_cmd =
                                    InMemDicomObject::read_dataset_with_ts(&cmd_buf[..], &cmd_ts)
                                        .map_err(|e| {
                                            format!("Failed to decode C-FIND-RSP command: {e}")
                                        })?;
                                cmd_buf.clear();

                                let status = rsp_cmd
                                    .element(Tag(0x0000, 0x0900))
                                    .map_err(|e| format!("Missing Status (0000,0900): {e}"))?
                                    .to_int::<u16>()
                                    .map_err(|e| format!("Invalid Status value: {e}"))?;

                                match status {
                                    0xFF00 | 0xFF01 => {
                                        log::info!(
                                            target: "dicom",
                                            "Received C-FIND-RSP Pending (0x{status:04X})"
                                        );
                                    }
                                    0x0000 => {
                                        log::info!(
                                            target: "dicom",
                                            "Received C-FIND-RSP Success (0x0000). Total matches: {}",
                                            items.len()
                                        );
                                        done = true;
                                    }
                                    other => {
                                        let _ = association.release();
                                        return Err(format!(
                                            "PACS returned C-FIND error status: 0x{other:04X}"
                                        ));
                                    }
                                }
                            }
                        }
                        PDataValueType::Data => {
                            if data_buf.len().saturating_add(pdv.data.len()) > MAX_DATASET_PDU_BYTES
                            {
                                drop(association);
                                return Err(format!(
                                    "MWL response dataset exceeded safety limit ({MAX_DATASET_PDU_BYTES} bytes)."
                                ));
                            }
                            data_buf.extend_from_slice(&pdv.data);

                            if pdv.is_last {
                                if items.len() >= MAX_WORKLIST_ITEMS {
                                    drop(association);
                                    return Err(format!(
                                        "Query exceeded safety limit of {MAX_WORKLIST_ITEMS} items. Narrow your date range or modality filter."
                                    ));
                                }

                                let item =
                                    InMemDicomObject::read_dataset_with_ts(&data_buf[..], data_ts)
                                        .map_err(|e| {
                                            format!("Failed to decode MWL response dataset: {e}")
                                        })?;
                                data_buf.clear();
                                items.push(WorklistItem::from_dicom(&item));
                            }
                        }
                    }
                }
            }
            Pdu::AbortRQ { source } => {
                return Err(format!("Association aborted by peer: {source:?}"));
            }
            Pdu::ReleaseRQ => {
                log::warn!(target: "dicom", "Peer requested association release unexpectedly.");
                done = true;
            }
            _ => {
                unexpected_pdus += 1;
                log::warn!(
                    target: "dicom",
                    "Ignored unexpected non-data PDU ({unexpected_pdus}/{MAX_UNEXPECTED_PDUS})."
                );
                if unexpected_pdus >= MAX_UNEXPECTED_PDUS {
                    drop(association);
                    return Err(format!(
                        "Aborted query after receiving {MAX_UNEXPECTED_PDUS} unexpected PDUs from peer."
                    ));
                }
            }
        }
    }

    // 4. Gracefully release the DICOM association
    if let Err(e) = association.release() {
        log::warn!(target: "dicom", "Association release returned warning: {e}");
    } else {
        log::info!(target: "dicom", "Association released cleanly.");
    }

    Ok(items)
}

fn build_c_find_rq_command() -> InMemDicomObject {
    InMemDicomObject::command_from_element_iter([
        DataElement::new(
            Tag(0x0000, 0x0002),
            VR::UI,
            PrimitiveValue::from(MWL_FIND_SOP_CLASS_UID),
        ),
        DataElement::new(Tag(0x0000, 0x0100), VR::US, PrimitiveValue::from(0x0020_u16)),
        DataElement::new(Tag(0x0000, 0x0110), VR::US, PrimitiveValue::from(1_u16)),
        DataElement::new(Tag(0x0000, 0x0700), VR::US, PrimitiveValue::from(0x0000_u16)),
        DataElement::new(Tag(0x0000, 0x0800), VR::US, PrimitiveValue::from(0x0000_u16)),
    ])
}

fn build_mwl_identifier_dataset(modality: &str, scheduled_date: &str) -> InMemDicomObject {
    let empty = |group: u16, elem: u16, vr: VR| {
        DataElement::new(Tag(group, elem), vr, PrimitiveValue::Empty)
    };
    let empty_sq = |group: u16, elem: u16| {
        DataElement::new(
            Tag(group, elem),
            VR::SQ,
            DataSetSequence::from(Vec::<InMemDicomObject>::new()),
        )
    };

    let modality_val = if modality.trim().is_empty() {
        PrimitiveValue::Empty
    } else {
        PrimitiveValue::from(modality.trim())
    };

    let sps_item = InMemDicomObject::from_element_iter([
        DataElement::new(Tag(0x0008, 0x0060), VR::CS, modality_val),
        empty(0x0040, 0x0001, VR::AE),
        DataElement::new(
            Tag(0x0040, 0x0002),
            VR::DA,
            PrimitiveValue::from(scheduled_date),
        ),
        empty(0x0040, 0x0003, VR::TM),
        empty(0x0040, 0x0007, VR::LO),
        empty(0x0040, 0x0009, VR::SH),
        empty(0x0040, 0x0010, VR::SH),
        empty(0x0040, 0x0011, VR::SH),
    ]);

    InMemDicomObject::from_element_iter([
        DataElement::new(
            Tag(0x0008, 0x0005),
            VR::CS,
            PrimitiveValue::from("ISO_IR 192"),
        ),
        empty(0x0008, 0x0050, VR::SH),
        empty(0x0008, 0x1080, VR::LO),
        empty(0x0010, 0x0010, VR::PN),
        empty(0x0010, 0x0020, VR::LO),
        empty(0x0010, 0x0030, VR::DA),
        empty(0x0010, 0x0040, VR::CS),
        empty_sq(0x0010, 0x0101),
        empty(0x0010, 0x1000, VR::LO),
        empty_sq(0x0010, 0x1002),
        empty(0x0010, 0x1005, VR::PN),
        empty(0x0010, 0x1020, VR::DS),
        empty(0x0010, 0x2150, VR::LO),
        empty(0x0010, 0x2154, VR::SH),
        empty(0x0010, 0x2160, VR::SH),
        empty(0x0010, 0x21F0, VR::LO),
        empty(0x0010, 0x4000, VR::LT),
        empty(0x0020, 0x000D, VR::UI),
        empty(0x0032, 0x1060, VR::LO),
        empty_sq(0x0032, 0x1064),
        empty(0x0038, 0x0020, VR::DA),
        empty(0x0038, 0x0021, VR::TM),
        empty(0x0038, 0x4000, VR::LT),
        DataElement::new(
            Tag(0x0040, 0x0100),
            VR::SQ,
            DataSetSequence::from(vec![sps_item]),
        ),
        empty(0x0040, 0x1001, VR::SH),
        empty(0x0040, 0x1002, VR::LO),
    ])
}