# lazybio

Keyboard-first terminal interface for Windows fingerprint enrollment management, built in Rust with Ratatui and Crossterm. Uses the native Windows Biometric Framework (WinBio) system pool. No Python, vendor management software, third-party fingerprint driver, raw fingerprint capture, database editor, or cloud service.

## License

lazybio is licensed under the [GNU Affero General Public License](LICENSE), version 3 or any later version. The [original MIT notice](NOTICE) applies to the imported source snapshot.

## Requirements

- Windows 10/11 with a functioning Windows Biometric Framework-compatible fingerprint driver.
- An interactive local terminal (Windows Terminal or console) for capture.
- Rust stable with the Windows MSVC target and Visual Studio Build Tools (Desktop development with C++ / Windows SDK) to compile the source.
- No separate runtime installation after compilation, aside from normal Windows component/runtime requirements.

WinBio is **not supported for Enhanced Sign-in Security (ESS) fingerprint sensors**. A driver or Windows Hello configuration can further limit API access. Do not disable security features or take ownership of Windows biometric files to make this utility work.

## Build and run

In PowerShell, from the extracted project directory:

```powershell
cargo build --release
.\target\release\lazybio.exe
```

To install the executable into your Cargo bin directory:

```powershell
cargo install --path .
lazybio
```

If `cargo` is missing, install Rust for Windows from <https://rustup.rs/>; select the default MSVC toolchain and install the matching Windows SDK / Build Tools.

## Terminal controls

Running without a subcommand opens the TUI and lists the readers and enrolled subtypes for the current Windows account. Redirected output defaults to a plain list.

- `Tab`, `h` / `l`: switch between readers and fingerprints.
- Arrow keys or `j` / `k`: navigate.
- `t`: keep trying until the first match for your account.
- `Shift+T`: test repeatedly. Lift your finger between touches. Press `Esc` to stop.
- `a`: enroll a fingerprint in an available ANSI subtype. Move/lift the finger between captures until Windows accepts it.
- `e`: edit/reset the selected subtype's local label.
- `d`: delete the selected Windows enrollment. Requires typing `DELETE`.
- `r` or `F5`: reload the system-pool readers and their enrollments.
- `?`: help.
- `Esc` / `Ctrl+C`: request cancellation during capture.
- `q` / `Esc`: leave the TUI when not capturing.

Both test modes work from either panel. A match selects the reader and fingerprint. Unnamed fingerprints appear as `Slot <number>`. After testing, press `e` to give the selected fingerprint a local name.

Example (illustration; actual reader names and subtypes come from Windows):

```text
 lazybio / Windows fingerprint manager
 ┌ Readers ───────────────┐ ┌ Enrolled subtypes ───────────────┐
 │ [1] USB Fingerprint (3)│ │   2  Right index     [0x02]       │
 │                        │ │ > 6  Left thumb      [0x06]       │
 │                        │ │   8  Slot 8          [0x08]       │
 └────────────────────────┘ └───────────────────────────────────┘
 MATCH: Left thumb · reader 1, subtype 6 (0x06)
 Tab focus   ↑↓/jk move   t identify   T continuous   a add   e rename
 d delete    r refresh    ? help   q quit
```

## Scriptable commands

Reader and subtype numbers are decimal (subtypes also support hexadecimal). Use the actual numbers from `list`.

```powershell
lazybio readers
lazybio list
lazybio test
lazybio test --repeat
lazybio enroll 1 4
lazybio rename 1 4 "Right ring"
lazybio delete 1 4
lazybio --demo
lazybio --demo list
```

`delete --yes` confirms the permanent deletion for scripts. Zero and wildcard (255) subtypes are always rejected. There is deliberately no "delete all" command.

Demo mode uses an isolated simulated reader and in-memory labels, not Windows APIs. Its mutations last only for the process.

## Scope and limitations

- WinBio exposes enrolled **subtypes**, not every underlying physical template or its raw content. Windows Hello or a particular adapter may group multiple samples under one subtype or not expose all Hello enrollments to classic WinBio. In that case lazybio cannot enumerate or distinguish those individual templates.
- ANSI subtype names are hints, not proof of which anatomical finger was used. Identify the finger and then assign a label.
- Only the current process's Windows account SID is used for enumeration, enrollment verification, and deletion. Identification results belonging to a different account are not displayed.
- Labels are application metadata stored in `%LOCALAPPDATA%\lazybio\labels.json` and keyed by device instance ID and subtype. No fingerprints, authentication secrets or SID are saved. Label modifications do not alter the Windows template. Labels may become stale when changing enrollments outside lazybio; test again after such changes. Run one lazybio instance at a time to avoid concurrent label edits.
- Windows does not provide an API to edit a stored biometric template's contents. To change the physical finger, enroll another unused subtype, test it, and deliberately delete the old subtype only when appropriate.
- Windows controls match accuracy, storage, policy and the reader. A matching result is not a new sign-in credential. lazybio never unlocks the computer or bypasses Windows authentication.
- Cancellation is cooperative with WinBioCancel; waiting for a non-responsive reader may take time. A commit, once started, cannot be rolled back by pressing Esc.
- The program does not change Windows Hello, ESS, registry, driver or service settings. Keep PIN/password available before deleting a fingerprint.
- Initial source release: actual native calls and reader compatibility must be verified on Windows with the intended device. CI compiles and runs unit tests without hardware.

## Development

```powershell
cargo fmt
cargo check
cargo test
cargo run -- --demo
```

Architecture:
- `src/bio/windows.rs`: minimal Windows SDK ABI, native session and buffer lifetime, SID isolation, enrollment transaction.
- `src/bio/demo.rs`: simulated backend for safe exploration and tests.
- `src/app.rs`: reader list, selection and refresh state.
- `src/labels.rs`: local labels, validation and atomic JSON replacement.
- `src/tui.rs`: Ratatui screens, keyboard handling and confirmations.
- `src/worker.rs`: background capture, progress and cancellation.
- `src/main.rs`: CLI routing and commands.

Windows CI builds on `windows-latest`, tests the demo and non-hardware logic, and uploads a release executable as a workflow artifact.

References:
- https://learn.microsoft.com/windows/win32/secbiomet/biometric-service-api-reference
- https://learn.microsoft.com/windows/win32/api/winbio/nf-winbio-winbioenumenrollments
- https://learn.microsoft.com/windows/win32/api/winbio/nf-winbio-winbioidentify
- https://learn.microsoft.com/windows/win32/api/winbio/nf-winbio-winbiodeletetemplate
- https://learn.microsoft.com/windows/win32/api/winbio/nf-winbio-winbioenrollbegin
- https://learn.microsoft.com/windows/win32/api/winbio/nf-winbio-winbioenrollcapture
- https://learn.microsoft.com/windows/win32/api/winbio/nf-winbio-winbioenrollcommit
- https://learn.microsoft.com/windows/win32/api/winbio/nf-winbio-winbiocancel
- https://learn.microsoft.com/windows/win32/secbiomet/client-error-codes
