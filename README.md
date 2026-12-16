# DICOM MWL Query Tool

A lightweight, standalone desktop application for querying **DICOM Modality Worklist (MWL)** servers (`C-FIND`, SOP Class `1.2.840.10008.5.1.4.31`), inspecting scheduled patient procedures, and exporting results to CSV.

Built in Rust with [`egui` / `eframe`](https://github.com/emilk/egui) and [`dicom-rs`](https://github.com/Enet4/dicom-rs), targeting a single portable Windows executable with static CRT linking and no external runtime dependencies.

## Features

- **DICOM MWL C-FIND SCU**
  - Connects via IPv4, IPv6, or DNS hostname with configurable Port, Local AE Title, Remote AE Title, and timeout (1–120 s).
  - Supports **Single Day** (with `<`, `>`, `Today`, `Tomorrow` shortcuts) and **Date Range** (`Today`, `Next 7 Days`) scheduled date filters.
  - Editable **Modality** filter with common presets (`ECG`, `CT`, `MR`, `US`, `CR`, `DX`, `XA`, `MG`, `NM`, `PT`, `OT`, or blank for all modalities).
  - Requests UTF-8 (`ISO_IR 192`) and runs queries on a background thread with cancellation support so the UI stays responsive.
- **Interactive Table & 33-Tag Detail Inspector**
  - Displays key fields (Scheduled Date/Time, Modality, Patient Name, Patient ID, DOB, Sex, Accession #, Location, Requested Procedure) in a resizable table.
  - Instant client-side search filter across patient, accession, procedure, station, date, and location fields.
  - Click any row to open the side inspector showing all **33 queried DICOM attributes** (including formatted Code Sequences and Other Patient IDs Sequence) with a **Hide empty** toggle.
- **Safe, Excel-Friendly CSV Export**
  - Exports the currently visible (filtered) rows to UTF-8 CSV with a leading BOM so Microsoft Excel displays international characters properly.
  - Configurable delimiter: **Semicolon (`;`)** (default, for European Excel locales) or **Comma (`,`)**.
  - Neutralizes spreadsheet formula injection (CWE-1236) by prefixing cells beginning with `=`, `+`, `-`, `@`, tab, or CR with `'`.
- **Privacy & Defensive Bounds**
  - Patient data and query results stay strictly in memory (with a **Clear Results** button) and are never written to configuration or log files.
  - Only non-PHI connection and UI preferences are saved to `%APPDATA%\mwl-query-tool\config.json` (no administrator privileges required).
  - Built-in in-memory **Application & DICOM Logs** drawer with `Copy All` and `Clear`.
  - Defensive network/memory limits against runaway queries (max 10,000 items, 64 KiB command PDU, 4 MiB dataset PDU, overall query timeout cap of 300 s).

## Getting Started

### Prerequisites

- [Rust toolchain](https://rustup.rs/) (Edition 2024, MSVC target on Windows: `x86_64-pc-windows-msvc`)

### Build & Run

```powershell
# Run in development mode
cargo run

# Build optimized standalone release binary (target/release/mwl-query-tool.exe)
cargo build --release

# Run unit tests
cargo test
```

Release builds use size optimization (`opt-level = "s"`), LTO, symbol stripping, static CRT linking (`.cargo/config.toml`), and the Windows GUI subsystem (no console window).

## Usage

1. Enter your **PACS IP / Hostname**, **Port** (default `104`), **Local AE**, and **Remote AE**.
2. Choose a **Modality** (default `ECG`; leave blank to query all modalities) and a **Scheduled Date** or **Date Range**.
3. Click **Query PACS**.
4. Use the **Filter** bar to narrow results, click a row to inspect all 33 DICOM tags, or click **Export CSV...** to save the visible rows.
5. Toggle **Show Logs** to inspect DICOM association negotiation, C-FIND status codes, or troubleshoot connection errors.

## Local Testing with Mock MWL Fixtures

The `mock-mwl/TEST_MWL/` directory includes synthetic (non-PHI) DICOM worklist fixtures (`ecg_day1`, `ecg_day2`, `ct_day1`) for testing against [DCMTK's `wlmscpfs`](https://support.dcmtk.org/docs/wlmscpfs.html):

```powershell
# Start a local mock MWL SCP listening on port 10400
wlmscpfs -dfp mock-mwl 10400
```

Then query from the app using:
- **PACS IP:** `127.0.0.1`
- **Port:** `10400`
- **Local AE:** `LOCAL_AE` (any valid AE title)
- **Remote AE:** `TEST_MWL`
- **Scheduled Date:** `2026-12-16` (or range `2026-12-16` to `2026-12-17`)

If you edit the `.dump` files, regenerate the `.wl` binaries with `dump2dcm <file>.dump <file>.wl`.

## Project Structure

```text
├── .cargo/config.toml     # Static CRT linker flag for Windows MSVC builds
├── assets/                # Application window & executable icons (.png / .ico)
├── build.rs               # Embeds Windows icon and file metadata via winresource
├── mock-mwl/TEST_MWL/     # Synthetic DCMTK wlmscpfs test fixtures
└── src/
    ├── main.rs            # Entry point, window/icon setup, DX12 backend selection
    ├── ui.rs              # egui interface, input validation, table, inspector, log drawer
    ├── dicom_mwl.rs       # DICOM association & MWL C-FIND SCU implementation
    ├── models.rs          # Query parameters, date formatting, and 33-tag WorklistItem model
    ├── export.rs          # UTF-8 BOM CSV writer with formula-injection sanitization
    ├── config.rs          # Non-PHI user preference persistence (%APPDATA%)
    └── logger.rs          # Bounded in-memory logger & panic hook
```
