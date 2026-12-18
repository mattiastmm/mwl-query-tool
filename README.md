# DICOM MWL Query Tool

A lightweight, standalone desktop application for querying **DICOM Modality Worklist (MWL)** servers (`C-FIND`, SOP Class `1.2.840.10008.5.1.4.31`), inspecting scheduled patient procedures, and exporting results to CSV.

Built in Rust with [`egui` / `eframe`](https://github.com/emilk/egui) and [`dicom-rs`](https://github.com/Enet4/dicom-rs) to replace manual DCMTK `findscu` workflows with a single portable Windows executable designed for locked-down clinical/enterprise workstations — **no administrator rights, installer, external runtimes, or `%TEMP%` self-extraction required**.

## Features

- **DICOM MWL C-FIND SCU**
  - Connects via IPv4, IPv6, or DNS hostname with configurable Port, Local AE Title (`-aet`), Remote AE Title (`-aec`), and timeout (1–120 s).
  - Supports **Single Day** (with `<`, `>`, `Today`, `Tomorrow` shortcuts) and **Date Range** (`Today`, `Next 7 Days`) scheduled date filters.
  - Editable **Modality** filter with common presets (`ECG` default, `CT`, `MR`, `US`, `CR`, `DX`, `XA`, `MG`, `NM`, `PT`, `OT`, or blank for all modalities).
  - Requests UTF-8 (`ISO_IR 192`) and runs queries on a background thread with cancellation support so the UI stays responsive.
- **Interactive Table & 33-Tag Detail Inspector**
  - Displays key fields (Scheduled Date/Time, Modality, Patient Name, Patient ID, DOB, Sex, Accession #, Location, Requested Procedure) in a resizable table.
  - Instant client-side search filter across patient, accession, procedure, station, date, and location fields (automatically closes the inspector if the selected row is filtered out).
  - Click any row to open the side inspector showing all **33 queried DICOM attributes** (including formatted Code Sequences and Other Patient IDs Sequence) with a **Hide empty** toggle.
- **Safe, Excel-Friendly CSV Export**
  - Exports the currently visible (filtered) rows to UTF-8 CSV with a leading BOM (`0xEF, 0xBB, 0xBF`) so Microsoft Excel displays international characters properly.
  - Configurable delimiter: **Semicolon (`;`)** (default, for European Excel locales) or **Comma (`,`)**.
  - Builds the full CSV in memory before writing (preventing truncated partial PHI files on failure) and neutralizes spreadsheet formula injection (CWE-1236) by prefixing cells beginning with `=`, `+`, `-`, `@`, tab, or CR with `'` (also prevents Excel from mangling international phone numbers such as `+372...`).
- **Enterprise Windows Portability**
  - Statically linked CRT (`+crt-static`) bundles `vcruntime140.dll` into one standalone `.exe`.
  - Defaults to the DirectX 12 (`wgpu`) backend on Windows so the UI renders reliably on VMs and RDP sessions without OpenGL 1.1 or third-party Vulkan overlay issues.
  - In-memory **Application & DICOM Logs** drawer (capped at 2,000 entries and 1,024 chars/entry, never written to disk) with `Copy All` and `Clear`.

## Security & Privacy

- **Strictly read-only & zero `unsafe`:** Sends only DICOM `C-FIND-RQ` (`0x0020`) on SOP Class `1.2.840.10008.5.1.4.31` — never `C-STORE`, `C-MOVE`, `C-GET`, or any write/delete command. Contains zero `unsafe` first-party Rust code, opens no inbound listening sockets, makes no background network/telemetry calls, and writes nothing to the Windows Registry.
- **Plaintext DICOM over TCP (No TLS):** Associations use unencrypted DICOM Upper Layer TCP without TLS. **Deploy only on trusted/isolated clinical VLANs or over encrypted tunnels (VPN/IPsec).**
- **PHI handling:**
  - Query results are held strictly in memory and are cleared automatically when starting a new query, on query failure, or when clicking **Clear Results**.
  - Only non-PHI connection/UI preferences are persisted to `%APPDATA%\mwl-query-tool\config.json` (only written when settings change; size-capped at 64 KiB on load; full local paths are omitted from logs).
  - Patient records remain in process memory until cleared or the application exits (no memory zeroization or idle auto-clear timer). Click **Clear Results** when stepping away, and store or delete exported plaintext CSV files (which contain all 33 queried tags) in accordance with local PHI/GDPR policies.
- **Input validation & defensive bounds:** Strictly validates host/IPv6, port (`1–65535`), DICOM `VR::AE` titles (1–16 printable ASCII bytes, no `\`), `VR::CS` modality (rejects `*`, `?`, `\`), and timeout (`1–120 s`). Enforces protocol bounds of 10,000 items, 64 KiB command PDU, 4 MiB dataset PDU, 16 unexpected PDUs, and an overall query deadline of up to 300 s.
- **Auditable dependencies:** `Cargo.lock` is committed so builds are reproducible and can be audited with `cargo audit`.

## Getting Started

### Prerequisites (Development Machine Only)

Target Windows workstations only need the compiled `.exe`. To build from source:

- [Rust toolchain](https://rustup.rs/) (Edition 2024, `x86_64-pc-windows-msvc` target on Windows)
- [Microsoft C++ Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) (Windows) — install the **"Desktop development with C++"** workload (provides the MSVC linker and Windows SDK `rc.exe` required by Rust's MSVC target and `winresource`)

### Build, Run & Verify

```powershell
# Run in development mode
cargo run

# Build optimized standalone release binary (target\release\mwl-query-tool.exe)
cargo build --release

# Run unit tests (input validation & CSV formula-injection sanitization)
cargo test

# Optional: check dependencies for known vulnerabilities (requires cargo-audit)
cargo audit
```

Release builds use size optimization (`opt-level = "s"`), LTO, symbol stripping, static CRT linking (`.cargo/config.toml`), embedded Windows icon/metadata (`build.rs`), and the Windows GUI subsystem (no console window).

To copy the standalone executable to `dist/` and optionally reclaim the multi-GB `target/` build cache:

```powershell
mkdir -Force .\dist
Copy-Item .\target\release\mwl-query-tool.exe .\dist\
cargo clean
```

## Usage

1. Enter your **PACS IP / Hostname**, **Port** (default `104`), **Local AE**, and **Remote AE**.
2. Choose a **Modality** (default `ECG`; leave blank to query all modalities) and a **Scheduled Date** or **Date Range**.
3. Click **Query PACS** (use **Cancel** to abort an in-flight query).
4. Use the **Filter** bar to narrow results, click a row to inspect all 33 DICOM tags, click **Export CSV...** to save the visible rows, or click **Clear Results** to clear loaded patient records from memory.
5. Toggle **Show Logs** to inspect DICOM association negotiation, C-FIND status codes, or troubleshoot connection errors.

## Local Testing with Mock MWL Fixtures

The `mock-mwl/TEST_MWL/` directory includes synthetic (non-PHI) DICOM worklist fixtures (`ecg_day1`, `ecg_day2`, `ct_day1`) for testing locally against [DCMTK's `wlmscpfs`](https://support.dcmtk.org/docs/wlmscpfs.html):

```powershell
# 1. Create the empty lockfile required by wlmscpfs (excluded by .gitignore)
New-Item -ItemType File -Path .\mock-mwl\TEST_MWL\lockfile -Force

# 2. Start the local mock MWL SCP on unprivileged port 11112
#    -v: verbose logging
#    -dfr: allow .wl files that omit optional tags
#    -csk: preserve Specific Character Set (ISO_IR 192 / UTF-8)
#    -dfp: root directory containing AE subfolders (TEST_MWL)
wlmscpfs -v -dfr -csk -dfp .\mock-mwl 11112
```

Then query from the app using:
- **PACS IP:** `127.0.0.1`
- **Port:** `11112`
- **Local AE:** `LOCAL_AE` (any valid AE title)
- **Remote AE:** `TEST_MWL`
- **Scheduled Date:** `2026-12-16` (1 ECG match) or range `2026-12-16` to `2026-12-17` (2 ECG matches)

If you edit the UTF-8 `.dump` files, recompile them into `.wl` files (`wlmscpfs` only reads `.wl`):

```powershell
dump2dcm .\mock-mwl\TEST_MWL\ecg_day1.dump .\mock-mwl\TEST_MWL\ecg_day1.wl
dump2dcm .\mock-mwl\TEST_MWL\ecg_day2.dump .\mock-mwl\TEST_MWL\ecg_day2.wl
dump2dcm .\mock-mwl\TEST_MWL\ct_day1.dump  .\mock-mwl\TEST_MWL\ct_day1.wl
```

> **Note:** DCMTK's `wlmscpfs` only returns its built-in MWL tag subset, so some optional tags present in the `.dump` files (such as `(0010,0101)` or `(0038,0020)`) will appear blank when testing against `wlmscpfs`.

## Queried & Exported DICOM Tags

<details>
<summary>View all 33 DICOM tags included in the detail inspector and CSV export</summary>

| DICOM Tag | CSV Column / Attribute |
| --- | --- |
| `(0040,0100).(0040,0002)` | Scheduled Date |
| `(0040,0100).(0040,0003)` | Scheduled Time |
| `(0040,0100).(0008,0060)` | Modality |
| `(0010,0010)` | Patient Name |
| `(0010,0020)` | Patient ID |
| `(0010,0030)` | Birth Date |
| `(0010,0040)` | Sex |
| `(0008,0050)` | Accession Number |
| `(0032,1060)` | Requested Procedure Description |
| `(0040,0100).(0040,0001)` | Scheduled Station AE Title |
| `(0040,0100).(0040,0010)` | Scheduled Station Name |
| `(0040,0100).(0040,0011)` | Scheduled Location |
| `(0040,0100).(0040,0007)` | Scheduled Step Description |
| `(0040,0100).(0040,0009)` | Scheduled Step ID |
| `(0040,1001)` | Requested Procedure ID |
| `(0032,1064)` | Requested Procedure Code *(SQ)* |
| `(0040,1002)` | Reason for Requested Procedure |
| `(0020,000D)` | Study Instance UID |
| `(0038,0020)` | Admitting Date |
| `(0038,0021)` | Admitting Time |
| `(0008,1080)` | Admitting Diagnoses |
| `(0038,4000)` | Visit Comments |
| `(0010,1000)` | Other Patient IDs |
| `(0010,1002)` | Other Patient IDs Sequence *(SQ)* |
| `(0010,1005)` | Patient Birth Name |
| `(0010,0101)` | Primary Language *(SQ)* |
| `(0010,1020)` | Patient Size |
| `(0010,2150)` | Country of Residence |
| `(0010,2154)` | Telephone Numbers |
| `(0010,2160)` | Ethnic Group |
| `(0010,21F0)` | Religious Preference |
| `(0010,4000)` | Patient Comments |
| `(0008,0005)` | Character Set |

</details>

## Troubleshooting & Known Limitations

- **Association rejected by PACS:** Most PACS/RIS servers require your **Local AE Title** (and workstation IP) to be whitelisted on the server before accepting `C-FIND` requests. Outbound TCP traffic to the PACS port (typically `104`) must also be permitted.
- **Multiple Scheduled Procedure Steps (`(0040,0100)`):** Only the first SPS item in each MWL response dataset is parsed; additional SPS items within a single response are not expanded.
- **Cancel responsiveness:** Because `dicom-ul` uses synchronous blocking socket reads, clicking **Cancel** stops immediately between PDUs, or after the active socket read timeout expires if the server stalls mid-packet.
- **Unsigned executable & AppLocker / WDAC:** Release builds are unsigned by default. While no admin privileges are needed under standard Windows policies, environments enforcing strict AppLocker or Windows Defender Application Control allowlisting may require Authenticode code-signing or IT allowlisting.
- **Graphics backend override:** Windows defaults to DirectX 12 (`wgpu`) to avoid OpenGL/Vulkan overlay issues; if needed, override this via the `WGPU_BACKEND` environment variable (e.g. `vulkan` or `dx12`).

## Project Structure

```text
├── .cargo/config.toml     # Static CRT linker flag (+crt-static) for Windows MSVC builds
├── assets/                # Application window & executable icons (.png / .ico)
├── build.rs               # Embeds Windows icon and file metadata via winresource
├── mock-mwl/TEST_MWL/     # Synthetic DCMTK wlmscpfs test fixtures (.dump / .wl)
└── src/
    ├── main.rs            # Entry point, window/icon setup, Windows DX12 backend config
    ├── ui.rs              # egui interface, input validation, table, inspector, log drawer
    ├── dicom_mwl.rs       # DICOM association & MWL C-FIND SCU implementation
    ├── models.rs          # Query parameters, date formatting, and 33-tag WorklistItem model
    ├── export.rs          # UTF-8 BOM CSV writer with formula-injection sanitization
    ├── config.rs          # Non-PHI user preference persistence (%APPDATA%)
    └── logger.rs          # Bounded in-memory logger & panic hook
```

## Disclaimer

This project—including its source code, security hardening, and documentation—was developed with the assistance of AI tools. It is provided **"as is"** without warranty of any kind and is **not** a certified medical device. Before deploying in any clinical or production environment, independently review the source code, validate behavior against your PACS/RIS, and ensure compliance with your organization's IT security and data-privacy policies.

