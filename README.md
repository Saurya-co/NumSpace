# NumSpace v4.3.0

Give Python a MATLAB-like interface: same window shape, same flow.
Desktop app for number work with plain Python and a helper module (`numpyspace`).
A Rust (egui) window hosts the editor, plot pane, variable list, package panel and console.
A separate Python kernel process runs the user's code and talks to the window in JSON lines.

## Build and run

```
cargo build --release
```

The binary is `target/release/numspace` (`numspace.exe` on Windows).

The release artifact is the folder `dist/NumSpace/`. Keep `numspace.exe` and the `python` folder together. Start `numspace.exe` to run the app; there is no installer.
The app uses the OpenGL (glow) renderer, because the Vulkan driver crashed on the test machine (Intel `igvk64.dll`).

Run the checks:

```
cargo test
python python/numspace_kernel/test_kernel.py
```

## v4.1.0 highlights

- **Live/Notebook view**: top-bar **Live** toggle shows `# %%` cells as rich text (`# %% [markdown]`), LaTeX, editable code, output and figures in one view. **Run cell** runs one cell.
- **Interactive controls**: `slider(...)`, `dropdown(...)` and `button(...)` in a cell become real controls in Live view; tuning one re-runs the cell with the new values. In a plain script they return defaults.
- **Live Tasks**: each control cell shows a live code block that updates as you tune values.
- **App Builder**: palette, drag-and-drop canvas, property grid and callbacks. **Run app** runs the generated Python on the local kernel. Saves plain-text `.nsapp` or `.py`.
- **Local-only sharing**: export an app as a folder or a single plain-text `.nsappinstall` (USB or Git). No account, no cloud.

## v4.3.0 highlights

- **Datastore / tall arrays**: `datastore(path)` opens a local CSV or Parquet file lazily with `dask` (install on demand from Packages). The Variables pane shows a large-data preview and a small table head.
- **More import formats**: `read_json`, `read_xml`, `read_images` and `stream_csv` read local files only.
- **Variable table maturity**: categorical, datetime and duration columns, missing values shown as `—`, and sparklines in table column headers.
- **Format round-trip**: `convert_file(src, dst)` copies between `.mat`, `.parquet` and `.hdf5`; checked in `python/numspace_kernel/test_kernel.py`.
- **Environment lockfile**: **Write lockfile** in Packages writes `.numspace/environment.lock` with exact versions and SHA-256 checksums. The Offline Bundle Builder includes it so the download set reinstalls offline.
- No account, no telemetry, no silent downloads.

## v4.2.0 highlights

- **Toolboxes**: top-bar **Toolboxes** opens the catalogue of seven MATLAB equivalents (Signal, Image, Control, Statistics and ML, Symbolic, Wavelets, Optimisation) with their Python packages and installed state. **Install** uses the existing pinned, SHA-256 checked, cached pip path; the catalogue works offline.
- **Function Reference**: top-bar **Reference** shows each helper's Python signature, MATLAB form, example and a compare note. Click a name to put it in the Command Window.
- **No account, no catalogue server**: the catalogue is plain data in the kernel; the wheel cache and `.numspace/packages.lock` hold the offline state.
- Deep learning is not in this release; it stays optional.

## v4.0.0 highlights

- **Egress Monitor**: whitelist in `.numspace/egress.txt`; every allowed or blocked download shows in a live log. Blocked hosts never start pip.
- **On-demand libraries**: install one package with an optional exact version. The wheel is SHA-256 checked, cached in `.numspace/wheels/`, recorded in `.numspace/packages.lock`, and installs offline from cache.
- **Offline Bundle Builder** (optional, separate): `python packaging/build_offline_bundle.py <workspace> <folder>` copies wheels and lockfile plus `install_offline.py` for air-gapped machines.
- **Variable Explorer**: numeric variables show summary stats and a sparkline, **Plot** draws the variable, and **Code** puts an editable assignment into the Command Window.
- **Formats**: `read_parquet` / `save_parquet` (on demand) and nested-dict HDF5 round-trip, plus `.mat`.
- **Desktop Search**: top-bar search jumps the editor and looks up `numpyspace` and session function help.
- **Themes**: light and dark toggle, saved per workspace in `.numspace/theme.txt`; Escape closes dialogs.
- **Docs**: full guide in `docs/COMING_FROM_MATLAB.md`; locked scope in `V4.md`.

## v3.0.0 highlights

- Command Window: `>>` prompt, Up/Down history, bare expressions print and store `ans`, trailing `;` stores `ans` and prints nothing.
- Variable editor: click a numeric variable in the Variables pane to open an editable grid with Apply and Cancel. Large arrays and other types open read-only.

## Run without installer

The app runs from the folder `dist/NumSpace/`. Start `dist/NumSpace/numspace.exe` directly. No installer is needed.
The installer scripts stay in `packaging/` for a later release.

## Name note

`NumOne` was the working name. The app is `NumSpace` everywhere.

## Earlier highlights (v2.0.0)

- Click error lines in the console to jump the editor cursor.
- Run the whole file, a selection, or one line. Stop a run to restart the kernel.
- Jedi-based completion (Ctrl+Space) and signature hints.
- Real axis zoom on the plot (scroll to zoom, double-click to reset).
- Excel/HDF5 import and `.mat` round-trip helpers.
- Variable table view, package list and uninstall.
- Per-workspace Python path, Windows Python discovery, Download Python link.
- Console export, tabs, find/replace.
- Windows installer script in `packaging/`.
- `docs/COMING_FROM_MATLAB.md` for MATLAB users.
