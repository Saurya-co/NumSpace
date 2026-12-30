# NumSpace

A desktop app for number work. Plain Python for the language. Python libraries for the maths. A small Rust window so the app stays light.

Status: decisions from the design grill. No code yet.

## 1. What it is

The core idea: give Python a MATLAB-like interface — same window shape, same flow.

NumSpace is a free, offline desktop app for engineers and scientists. It does the common jobs people open MATLAB for: load data, work on it with matrices and statistics, plot it, save it.

The user writes plain Python. A helper module gives MATLAB-style names (`zeros`, `linspace`, `plot`, `disp`), so MATLAB code is short to translate by hand.

The promise that MATLAB cannot make: no account, no licence server, no telemetry. Data and code stay on the machine. The network is used only when the user installs a package, and the app asks first.

## 2. What it is not

- Not MATLAB-compatible. It does not run old `.m` files. There is no promise to match MATLAB behaviour in detail.
- Not a notebook. One code file per workspace, not cells.
- Not a toolbox platform in v1. No Simulink-like models, no App Designer, no symbolic maths in v1.
- Not a cloud app. No sync, no share links, no web version.

## 3. Decisions

| # | Decision | Choice |
|---|---|---|
| 1 | User and job | Engineers and scientists who want MATLAB-style work plus Python libraries |
| 2 | Compatibility | MATLAB-like subset, not MATLAB-compatible |
| 3 | Shape | One window: editor, console, plot pane, variable browser |
| 4 | Language | Plain Python + helper module of about 30 functions; 0-based indices |
| 5 | Runtime split | Rust app shell + separate Python kernel process |
| 6 | Rust scope | Window, editor, plot pixels, file dialogs. No maths in Rust at v1 |
| 7 | Low resource targets | Cold start < 1.5 s, idle RAM < 150 MB, plot update < 100 ms |
| 8 | Libraries | numpy, scipy, matplotlib, pandas. Installed on demand |
| 9 | Python environment | One venv per workspace, made by the app, listed in a panel |
| 10 | Python source | Use the user's Python if found; else offer one small download |
| 11 | Plot pane | Matplotlib draws, kernel sends pixels, pane zooms and pans the picture |
| 12 | v1 maths | Arrays, linear algebra, plotting, import, statistics, FFT and filters, ODE solvers, image basics |
| 13 | Editor | Existing egui editor crate; Python completion in v2 |
| 14 | Run model | Run the file, and a console line by line, on one shared live session |
| 15 | Variables | One live session per workspace; list refreshes after each run |
| 16 | Packages | Console accepts `pip` lines; a prompt warns about network use |
| 17 | Privacy | Offline-first, no account, no telemetry |
| 18 | Licence | Open source, MIT or Apache-2.0 |
| 19 | Platforms | Windows first, then Linux, then macOS |

## 4. Architecture

```
+--------------------------- NumSpace window (Rust, egui) ---------------------------+
|  editor pane  |  plot pane        |  variable browser  |  package panel          |
|               |                   |                                          |
|  console pane |  status: run time, peak memory                            |
+------------------------------------+-----------------------------------------------+
                                     |
                       stdin/stdout, one JSON object per line
                                     |
+--------------------------- Python kernel (child process) --------------------------+
|  runs user code in one live session (globals kept between runs)                    |
|  helper module (numpyspace)                                                        |
|  captures stdout, stderr, warnings, figures, errors                                |
+------------------------------------------------------------------------------------+
                                     |
                              workspace .venv  (numpy, scipy, matplotlib, pandas)
```

Why a child process and not embedded Python: a Python crash must not take the window down. The app can also use the user's own Python build without linking against it. The cost is one pipe hop per call, which is small next to the work numpy does.

Transport: newline-delimited JSON on stdin/stdout. No open port, so nothing on the network. A figure travels as a run id plus a temporary PNG file path, or as base64 when small. Pick one per message and keep it consistent.

Messages, kernel to window: `ready`, `stdout`, `stderr`, `warning`, `error` (with file, line, text), `figure` (run id, size), `vars` (name, shape, type, preview), `done` (elapsed ms, peak RSS).

Messages, window to kernel: `run_file` (path), `run_line` (text), `pip` (args), `restart`, `shutdown`, `get_vars`, `get_figure` (run id).

Kill rule: if the kernel does not answer a `ping` inside 2 s while idle, the app offers a restart. A restart clears variables, so the app asks first.

## 5. Repository layout

```
NumSpace/
  crates/
    app/            egui window, panes, layout
    kernel_bridge/  spawn, JSON lines, state machine, restart
    editor/         editor widget wrapper, highlighter setup
  python/
    NumSpace_kernel/  kernel loop, session, capture, helper module
  packaging/        Windows installer, later Linux and macOS
  SPEC.md
```

## 6. v1 acceptance list

On release day, a user must do all five without leaving the app:

1. Load a CSV and a `.mat` file into variables.
2. Clean the data (drop gaps, scale a column) and plot it.
3. Fit a line to the data and draw it on the same plot.
4. Filter a signal with FFT and plot the result.
5. Save the figure as a file and save a variable back to disk.

Each task runs through the editor, the kernel, numpy or scipy, the plot pane and file I/O. Five tasks, five risks.

## 7. Plan, 2 months

| Week | Work |
|---|---|
| 1 | Kernel process, JSON line protocol, run a file from a test harness |
| 2 | egui window, editor pane, console pane, run button |
| 3 | Figure path: matplotlib to pixels to plot pane; `vars` message and browser |
| 4 | Console line runs, shared session, error with file and line, click to jump |
| 5 | venv creation, package panel, pip lines with network prompt, Python discovery |
| 6 | Helper module, sample scripts, CSV and `.mat` import |
| 7 | Statistics, FFT, filters, ODE solvers; image basics |
| 8 | Windows installer, start and memory measurement, fix what the numbers show |


## 8. Risks, most serious first

1. **The resource target is the hard one.** egui alone is about 27 MB and 85-470 ms on Windows. Python plus numpy adds 40-70 MB before matplotlib loads. Matplotlib adds 60-100 MB and about 1 s on first import. Idle RAM under 150 MB is reachable only while no figure is open. Measure in week 2 and publish the real number. Sources: [desktop framework memory benchmark](https://github.com/HeyVasily/rust-desktop-comparison), [egui vs Tauri measurements](https://github.com/noctelvirei/database-ide/issues/3).
2. **Two months for this scope is tight.** The cut order is fixed: image basics first, then ODE solvers, then Excel and HDF5 import, then plot zoom.
3. **No Python completion in v1.** Users used to an IDE will notice. Say it in the docs before release.
4. **The matplotlib picture is not a MATLAB plot.** Zoom and pan move the image, not the axes. Labels stay fixed in size. Users who zoom deep will see pixels.
5. **Python discovery on Windows** has many shapes: Microsoft Store Python, conda, pyenv, per-user installs. Expect a support burden; keep the manual path (pick the interpreter) in the first release.
6. **Users bring MATLAB habits.** 0-based indices and no `end` keyword will cause real errors. The docs need one short page: "coming from MATLAB, read this first".

## 9. Open items (closed)

- Final name: NumSpace.
- Settings live per workspace (`.numspace/`).
- No welcome screen. Samples ship in the folder.
- No code signing for v3.0.0. The installer SHA-256 is published in `README.md`.

v3.0.0 scope is in V3.md. v4.0.0 scope is in V4.md. v4.1.0 scope is in V4.1.md.
v4.2.0 scope is in V4.2.md. v4.3.0 scope is in V4.3.md.
