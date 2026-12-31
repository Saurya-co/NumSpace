// NumSpace: desktop app for number work with plain Python and a helper module.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod components;
mod theme;

use components::{
    badge, button, card, input_frame, kbd, link_button, list_row, modal_frame, note_box,
    palette_row, rule, section_label, tabs, text_input, toggle, Kind, TabAction,
};
use eframe::egui;
use editor::{EditorPalette, EditorWidget};
use egui::{
    pos2, vec2, Align, Align2, CornerRadius, CursorIcon, Frame, Layout, Margin, Rect,
    RichText, ScrollArea, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, Vec2,
};
use kernel_bridge::{
    CellWidget, Completion, DocCell, EgressEntry, Event, KernelBridge, PkgInfo, PythonSpec,
    RefItem, State, ToolboxInfo, VarInfo,
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};
use theme::*;

const STARTER: &str = "import numpy as np\n\nx = linspace(0, 2 * np.pi, 200)\ny = sin(x)\nplot(x, y, label=\"sin(x)\")\ndisp(\"Hello from NumSpace\")\n";

fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

// ---------- Python discovery ----------

fn probe(program: &str) -> Option<PythonSpec> {
    let mut cmd = std::process::Command::new(program);
    cmd.args(["-c", "import sys; print(sys.executable); print(sys.version.split()[0])"]);
    no_window(&mut cmd);
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut lines = text.lines();
    let exe = lines.next()?.trim().to_owned();
    let version = lines.next().unwrap_or("").trim().to_owned();
    if exe.is_empty() {
        return None;
    }
    Some(PythonSpec { program: exe, version })
}

fn no_window(cmd: &mut std::process::Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    #[cfg(not(windows))]
    let _ = cmd;
}

fn find_python(workspace: &Path) -> Option<PythonSpec> {
    let mut candidates: Vec<String> = Vec::new();
    if let Ok(p) = std::env::var("NUMSPACE_PYTHON") {
        candidates.push(p);
    }
    // Per-workspace setting.
    let settings_py = workspace.join(".numspace/python.txt");
    if let Ok(p) = std::fs::read_to_string(&settings_py) {
        let p = p.trim();
        if !p.is_empty() {
            candidates.push(p.to_owned());
        }
    }
    // Workspace venv first, so the app picks it up on the next start.
    candidates.push(
        workspace.join(".venv/Scripts/python.exe").to_string_lossy().into_owned(),
    );
    candidates.push(workspace.join(".venv/bin/python").to_string_lossy().into_owned());
    // Windows discovery.
    candidates.push("py".into());
    candidates.push("python".into());
    candidates.push("python3".into());
    for c in candidates {
        if let Some(spec) = probe(&c) {
            return Some(spec);
        }
    }
    None
}

fn draw_sparkline(ui: &mut Ui, rect: Rect, vals: &[f64]) {
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for x in vals {
        lo = lo.min(*x);
        hi = hi.max(*x);
    }
    let span = if (hi - lo).abs() < 1e-12 { 1.0 } else { hi - lo };
    let n = vals.len();
    let pts: Vec<egui::Pos2> = vals
        .iter()
        .enumerate()
        .map(|(i, x)| {
            let fx = if n > 1 { i as f32 / (n - 1) as f32 } else { 0.0 };
            let fy = 1.0 - ((*x - lo) / span) as f32;
            pos2(
                rect.left() + fx * rect.width(),
                rect.top() + 2.0 + fy * (rect.height() - 4.0),
            )
        })
        .collect();
    ui.painter()
        .add(egui::Shape::line(pts, Stroke::new(2.0, blue_fg())));
}

fn editor_palette() -> EditorPalette {
    let c = palette();
    EditorPalette {
        dark: !is_light(),
        name: if is_light() { "NumSpace Light" } else { "NumSpace Dark" },
        bg: c.surface,
        cursor: c.text,
        selection: c.selection,
        comments: c.text_muted,
        functions: c.syntax_function,
        keywords: c.syntax_keyword,
        literals: c.syntax_literal,
        numerics: c.syntax_number,
        punctuation: c.text_muted,
        strs: c.success,
        types: c.text_soft,
        special: c.warning,
    }
}

fn scan_workspace_dir(dir: &Path, rel: &str, group: &'static str, out: &mut Vec<WorkspaceFileInfo>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut files: Vec<PathBuf> = rd
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_file())
        .collect();
    files.sort();
    for path in files {
        let name = file_name(&path);
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let is_python = ext == "py";
        let wanted = is_python
            || matches!(
                ext.as_str(),
                "csv" | "mat" | "png" | "parquet" | "h5" | "json" | "xml"
            );
        if !wanted || name.starts_with('.') {
            continue;
        }
        let row_group = if is_python {
            group
        } else if ext == "png" {
            "Figures"
        } else {
            "Data"
        };
        out.push(WorkspaceFileInfo {
            path: path.clone(),
            rel: format!("{rel}{name}"),
            label: name,
            is_python,
            group: row_group,
        });
    }
}

fn scan_workspace_files(workspace: &Path) -> Vec<WorkspaceFileInfo> {
    let mut out = Vec::new();
    scan_workspace_dir(&workspace.join("samples"), "samples/", "Sample scripts", &mut out);
    scan_workspace_dir(workspace, "", "Workspace", &mut out);
    if out.iter().all(|f| !f.is_python) {
        scan_workspace_dir(&workspace.join("dist/NumSpace"), "dist/NumSpace/", "Sample scripts", &mut out);
    }
    out
}

#[derive(Clone)]
struct ConsoleEntry {
    kind: ConsoleKind,
    text: String,
    line: Option<u32>,
}

#[derive(Clone, Copy, PartialEq)]
enum ConsoleKind {
    Echo,
    Stdout,
    Stderr,
    Warning,
    Error,
    Info,
    Rule,
}

#[derive(Clone)]
struct WorkspaceFileInfo {
    path: PathBuf,
    rel: String,
    label: String,
    is_python: bool,
    group: &'static str,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ToastKind {
    Success,
    Info,
    Danger,
}

#[derive(Clone)]
struct Toast {
    text: String,
    kind: ToastKind,
    undo_console: Option<Vec<ConsoleEntry>>,
    expires_at: Instant,
}

#[derive(Clone)]
enum PaletteAction {
    Run,
    Save,
    RunSelection,
    RunLine,
    Stop,
    Restart,
    ToggleTheme,
    ToggleLive,
    Builder,
    Toolboxes,
    Reference,
    Egress,
    FocusConsole,
    ClearConsole,
    Find,
    NewTab,
    WriteLockfile,
    OpenFile(PathBuf),
    Helper(String),
}

#[derive(Clone)]
struct PaletteItem {
    group: &'static str,
    label: String,
    hint: String,
    shortcut: &'static str,
    action: PaletteAction,
}

const HELPER_CATALOG: &[(&str, &str)] = &[
    ("linspace", "Evenly spaced numbers over an interval"),
    ("plot", "Draw x, y data in the Plot pane"),
    ("polyfit", "Least-squares polynomial fit"),
    ("polyval", "Evaluate a polynomial at points"),
    ("read_csv", "Read a local CSV file into a DataFrame"),
    ("datastore", "Lazy CSV or Parquet collection with dask"),
    ("convert_file", "Copy data between .mat, Parquet and HDF5"),
    ("savefig", "Save the current figure to disk"),
    ("fft", "Discrete Fourier transform"),
    ("filtfilt", "Zero-phase filter with SciPy"),
    ("ode45", "Solve an initial value problem"),
    ("std", "Standard deviation with ddof=1"),
    ("magic", "Magic square, like MATLAB magic(n)"),
];

#[derive(Clone)]
struct VarEditor {
    name: String,
    kind: String,
    shape: Vec<usize>,
    rows: Vec<Vec<String>>,
    editable: bool,
    truncated: bool,
    preview: String,
    error: Option<String>,
}

#[derive(Clone)]
struct Tab {
    name: String,
    path: Option<PathBuf>,
    code: String,
    dirty: bool,
}

#[derive(Clone)]
struct LiveCell {
    header: String,
    kind: String,
    source: String,
    text: String,
    widgets: Vec<CellWidget>,
    output: String,
    error: String,
    tex: Option<TextureHandle>,
}

fn default_max() -> f64 {
    1.0
}

#[derive(Clone, Serialize, Deserialize)]
struct DesignWidget {
    kind: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    label: String,
    #[serde(default)]
    x: f32,
    #[serde(default)]
    y: f32,
    #[serde(default)]
    min: f64,
    #[serde(default = "default_max")]
    max: f64,
    #[serde(default)]
    step: f64,
    #[serde(default)]
    value: f64,
    #[serde(default)]
    options: String,
    #[serde(default)]
    callback: String,
}

#[derive(Clone, Serialize, Deserialize)]
struct AppDesign {
    #[serde(default)]
    name: String,
    #[serde(default)]
    widgets: Vec<DesignWidget>,
}

impl Default for AppDesign {
    fn default() -> Self {
        Self {
            name: "my_app".into(),
            widgets: Vec::new(),
        }
    }
}

struct App {
    kernel: Option<KernelBridge>,
    python: Option<PythonSpec>,
    python_path: Option<String>,
    python_error: Option<String>,
    pythonpath: PathBuf,
    workspace: PathBuf,
    tabs: Vec<Tab>,
    active: usize,
    editor: EditorWidget,
    console: Vec<ConsoleEntry>,
    console_input: String,
    console_history: Vec<String>,
    history_pos: Option<usize>,
    var_editor: Option<VarEditor>,
    vars: Vec<VarInfo>,
    plot_tex: Option<TextureHandle>,
    plot_size: Vec2,
    plot_path: Option<String>,
    plot_serial: usize,
    plot_xlim: Option<[f64; 2]>,
    plot_ylim: Option<[f64; 2]>,
    plot_xlim0: Option<[f64; 2]>,
    plot_ylim0: Option<[f64; 2]>,
    pan: Vec2,
    target_pan: Vec2,
    last_run_ms: Option<f64>,
    peak_rss_mb: Option<f64>,
    pending_pip: Option<Vec<String>>,
    restart_ask: Option<String>,
    // Some(None): close the window, Some(Some(path)): open that file.
    confirm_discard: Option<Option<PathBuf>>,
    pending_tab_close: bool,
    venv_rx: Option<Receiver<Result<PathBuf, String>>>,
    venv_note: Option<String>,
    lockfile_note: Option<String>,
    was_dead: bool,
    was_unresponsive: bool,
    pending_jump: Option<u32>,
    editor_selection: Option<(usize, usize)>,
    caret: usize,
    pending_zoom: Option<([f64; 2], [f64; 2])>,
    last_zoom_sent: Instant,
    table_view: Option<String>,
    find_text: String,
    replace_text: String,
    find_focus: bool,
    completions: Vec<Completion>,
    completion_sig: String,
    completion_index: usize,
    completion_pos: Option<egui::Pos2>,
    show_completion: bool,
    packages: Vec<PkgInfo>,
    pkg_name: String,
    pkg_version: String,
    egress: Vec<EgressEntry>,
    show_egress: bool,
    egress_allow: String,
    egress_note: Option<String>,
    live_mode: bool,
    live_cells: Vec<LiveCell>,
    running_cell: Option<usize>,
    builder_open: bool,
    design: AppDesign,
    builder_sel: Option<usize>,
    builder_note: Option<String>,
    toolboxes: Vec<ToolboxInfo>,
    show_toolboxes: bool,
    ref_items: Vec<RefItem>,
    ref_filter: String,
    show_ref: bool,
    ref_selected: Option<String>,
    ref_loading: bool,
    toolbox_selected: Option<String>,
    toolbox_loading: bool,
    inspector_tab: usize,
    show_palette: bool,
    palette_query: String,
    palette_index: usize,
    palette_focus: bool,
    palette_last_query: String,
    show_find: bool,
    toast: Option<Toast>,
    workspace_files: Vec<WorkspaceFileInfo>,
    ui_zoom: f32,
    // Panel sizes: sidebar width, console height, editor width, inspector width.
    layout: [f32; 4],
    layout_dirty_at: Option<Instant>,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let workspace = default_workspace();
        let _ = std::fs::create_dir_all(&workspace);
        let workspace = workspace.canonicalize().unwrap_or(workspace);
        copy_samples_if_missing(&workspace);
        let light = std::fs::read_to_string(workspace.join(".numspace/theme.txt"))
            .map(|s| s.trim() == "light")
            .unwrap_or(false);
        setup_fonts(&cc.egui_ctx);
        setup_style(&cc.egui_ctx, light);
        let ui_zoom = std::fs::read_to_string(workspace.join(".numspace/zoom.txt"))
            .ok()
            .and_then(|s| s.trim().parse::<f32>().ok())
            .map(|z| z.clamp(0.8, 2.0))
            .unwrap_or(1.0);
        cc.egui_ctx.set_zoom_factor(ui_zoom);
        let layout = std::fs::read_to_string(workspace.join(".numspace/layout.txt"))
            .ok()
            .and_then(|s| {
                let v: Vec<f32> = s.split_whitespace().filter_map(|p| p.parse().ok()).collect();
                (v.len() == 4).then(|| [v[0], v[1], v[2], v[3]])
            })
            .unwrap_or([212.0, 196.0, 468.0, 304.0]);
        let initial_tab = {
            let sample = workspace.join("samples/clean_plot.py");
            match std::fs::read_to_string(&sample) {
                Ok(code) => Tab {
                    name: "clean_plot.py".into(),
                    path: Some(sample),
                    code,
                    dirty: false,
                },
                Err(_) => Tab {
                    name: "untitled.py".into(),
                    path: None,
                    code: STARTER.to_owned(),
                    dirty: false,
                },
            }
        };
        let workspace_files = scan_workspace_files(&workspace);
        let pythonpath = std::env::var_os("NUMSPACE_PYTHONPATH")
            .map(PathBuf::from)
            .or_else(|| {
                // Next to the exe in a shipped folder, or in the source tree for dev builds.
                let dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
                [dir.join("python"), dir.join("../python"), dir.join("../../python")]
                    .into_iter()
                    .find(|p| p.join("numspace_kernel").is_dir())
            })
            .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../python"));
        let pythonpath = pythonpath.canonicalize().unwrap_or(pythonpath);
        let python = find_python(&workspace);
        let mut app = Self {
            kernel: None,
            python,
            python_path: None,
            python_error: None,
            pythonpath,
            workspace,
            tabs: vec![initial_tab],
            active: 0,
            editor: {
                let mut e = EditorWidget::default();
                e.set_palette(editor_palette());
                e
            },
            console: Vec::new(),
            console_input: String::new(),
            console_history: Vec::new(),
            history_pos: None,
            var_editor: None,
            vars: Vec::new(),
            plot_tex: None,
            plot_size: vec2(1.0, 1.0),
            plot_path: None,
            plot_serial: 0,
            plot_xlim: None,
            plot_ylim: None,
            plot_xlim0: None,
            plot_ylim0: None,
            pan: Vec2::ZERO,
            target_pan: Vec2::ZERO,
            last_run_ms: None,
            peak_rss_mb: None,
            pending_pip: None,
            restart_ask: None,
            confirm_discard: None,
            pending_tab_close: false,
            venv_rx: None,
            venv_note: None,
            lockfile_note: None,
            was_dead: false,
            was_unresponsive: false,
            pending_jump: None,
            editor_selection: None,
            caret: 0,
            pending_zoom: None,
            last_zoom_sent: Instant::now() - Duration::from_secs(1),
            table_view: None,
            find_text: String::new(),
            replace_text: String::new(),
            find_focus: false,
            completions: Vec::new(),
            completion_sig: String::new(),
            completion_index: 0,
            completion_pos: None,
            show_completion: false,
            packages: Vec::new(),
            pkg_name: String::new(),
            pkg_version: String::new(),
            egress: Vec::new(),
            show_egress: false,
            egress_allow: String::new(),
            egress_note: None,
            live_mode: false,
            live_cells: Vec::new(),
            running_cell: None,
            builder_open: false,
            design: AppDesign::default(),
            builder_sel: None,
            builder_note: None,
            toolboxes: Vec::new(),
            show_toolboxes: false,
            ref_items: Vec::new(),
            ref_filter: String::new(),
            show_ref: false,
            ref_selected: None,
            ref_loading: false,
            toolbox_selected: None,
            toolbox_loading: false,
            inspector_tab: 0,
            show_palette: false,
            palette_query: String::new(),
            palette_index: 0,
            palette_focus: false,
            palette_last_query: String::new(),
            show_find: false,
            toast: None,
            workspace_files,
            ui_zoom,
            layout,
            layout_dirty_at: None,
        };
        if app.python.is_none() {
            app.python_error =
                Some("No Python found. Choose an interpreter in the Packages panel.".into());
        }
        app.start_kernel();
        app
    }

    fn push_console(&mut self, kind: ConsoleKind, text: impl Into<String>) {
        self.console.push(ConsoleEntry {
            kind,
            text: text.into(),
            line: None,
        });
        if self.console.len() > 2000 {
            let drop = self.console.len() - 2000;
            self.console.drain(0..drop);
        }
    }

    fn push_console_at(&mut self, kind: ConsoleKind, text: impl Into<String>, line: u32) {
        self.console.push(ConsoleEntry {
            kind,
            text: text.into(),
            line: Some(line),
        });
        if self.console.len() > 2000 {
            let drop = self.console.len() - 2000;
            self.console.drain(0..drop);
        }
    }

    fn notify(&mut self, text: impl Into<String>, kind: ToastKind) {
        self.toast = Some(Toast {
            text: text.into(),
            kind,
            undo_console: None,
            expires_at: Instant::now() + Duration::from_secs(4),
        });
    }

    fn clear_console_with_undo(&mut self) {
        if self.console.is_empty() {
            return;
        }
        let backup = std::mem::take(&mut self.console);
        self.toast = Some(Toast {
            text: "Console cleared".into(),
            kind: ToastKind::Info,
            undo_console: Some(backup),
            expires_at: Instant::now() + Duration::from_secs(6),
        });
    }

    fn open_workspace_file(&mut self, path: PathBuf) {
        if self.tabs[self.active].dirty {
            self.confirm_discard = Some(Some(path));
            return;
        }
        self.load_file(path);
    }

    fn start_kernel(&mut self) {
        let Some(py) = self.python.clone() else { return };
        self.kernel = None;
        self.vars.clear();
        self.was_dead = false;
        self.was_unresponsive = false;
        match KernelBridge::spawn(&py, &self.pythonpath, &self.workspace) {
            Ok(k) => {
                self.kernel = Some(k);
                self.python_error = None;
            }
            Err(e) => {
                self.python_error = Some(e);
            }
        }
    }

    fn poll_jobs(&mut self, ctx: &egui::Context) {
        let result = self.venv_rx.as_ref().and_then(|rx| rx.try_recv().ok());
        if let Some(result) = result {
            self.venv_rx = None;
            match result {
                Ok(venv_python) => match probe(&venv_python.to_string_lossy()) {
                    Some(spec) => {
                        self.python = Some(spec);
                        self.venv_note = Some("Workspace .venv is ready and in use.".into());
                        self.restart_kernel(ctx, "Kernel restarted on the workspace .venv.");
                    }
                    None => {
                        self.venv_note = Some("Made .venv, but it has no working Python.".into());
                    }
                },
                Err(msg) => {
                    self.venv_note = Some(format!("Could not make .venv: {msg}"));
                }
            }
        }
        if self.venv_rx.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }

    fn poll_kernel(&mut self, ctx: &egui::Context) {
        let Some(k) = &mut self.kernel else { return };
        k.tick();
        let events = k.poll();
        let unresponsive = k.unresponsive;
        let dead = k.state == State::Dead;
        let dead_msg = k.last_error.clone();
        let mut prompt: Option<String> = None;
        for ev in events {
            match ev {
                Event::Ready { python, .. } => {
                    self.python_path = Some(python);
                }
                Event::Stdout(t) => {
                    if let Some(i) = self.running_cell {
                        if let Some(c) = self.live_cells.get_mut(i) {
                            c.output.push_str(&t);
                        }
                    } else {
                        self.push_console(ConsoleKind::Stdout, t.trim_end_matches('\n'));
                    }
                }
                Event::Stderr(t) => {
                    if let Some(i) = self.running_cell {
                        if let Some(c) = self.live_cells.get_mut(i) {
                            c.output.push_str(&t);
                        }
                    } else {
                        self.push_console(ConsoleKind::Stderr, t);
                    }
                }
                Event::Warning(t) => self.push_console(ConsoleKind::Warning, t),
                Event::Error { file, line, text } => {
                    if let Some(rest) = text.strip_prefix("ModuleNotFoundError: No module named '") {
                        if let Some(m) = rest.split('\'').next() {
                            let root = m.split('.').next().unwrap_or(m).to_owned();
                            if !root.is_empty() && !self.pkg_name.eq_ignore_ascii_case(&root) {
                                self.pkg_name = root.clone();
                                self.push_console(
                                    ConsoleKind::Info,
                                    format!("Module '{root}' is missing. In Packages, set a version if you want one, then press Install package."),
                                );
                            }
                        }
                    }
                    let loc = match (&file, line) {
                        (Some(f), Some(l)) => format!("{}:{l}", file_name(Path::new(f))),
                        (_, Some(l)) => format!("line {l}"),
                        _ => String::new(),
                    };
                    if let Some(i) = self.running_cell {
                        if let Some(c) = self.live_cells.get_mut(i) {
                            c.error.push_str(&text);
                        }
                    }
                    let msg = if loc.is_empty() {
                        text
                    } else {
                        format!("{loc}   {text}")
                    };
                    if let Some(l) = line {
                        self.push_console_at(ConsoleKind::Error, msg, l);
                    } else {
                        self.push_console(ConsoleKind::Error, msg);
                    }
                }
                Event::Figure {
                    path,
                    xlim,
                    ylim,
                    ..
                } => {
                    if let Some(i) = self.running_cell {
                        if let Ok(tex) = texture_from_png(ctx, &format!("cell_fig_{i}"), &path) {
                            if let Some(c) = self.live_cells.get_mut(i) {
                                c.tex = Some(tex);
                            }
                        }
                    }
                    self.load_plot(ctx, &path, xlim, ylim);
                }
                Event::Vars(v) => self.vars = v,
                Event::Var(d) => {
                    self.var_editor = Some(VarEditor {
                        name: d.name,
                        kind: d.kind,
                        shape: d.shape,
                        rows: d
                            .rows
                            .into_iter()
                            .map(|r| r.into_iter().map(|v| format!("{v}")).collect())
                            .collect(),
                        editable: d.editable,
                        truncated: d.truncated,
                        preview: d.preview,
                        error: None,
                    });
                }
                Event::Done {
                    elapsed_ms,
                    peak_rss_mb,
                } => {
                    self.last_run_ms = Some(elapsed_ms);
                    self.peak_rss_mb = Some(peak_rss_mb);
                    self.running_cell = None;
                }
                Event::Pong => {}
                // No request path sends help events; the command palette covers search.
                Event::Help { .. } => {}
                Event::Completions { items, signature } => {
                    self.completions = items;
                    self.completion_sig = signature;
                    self.completion_index = 0;
                }
                Event::Packages(p) => {
                    self.packages = p;
                }
                Event::Egress(e) => {
                    self.egress.push(e);
                    if self.egress.len() > 500 {
                        let drop = self.egress.len() - 500;
                        self.egress.drain(0..drop);
                    }
                }
                Event::Code(text) => {
                    self.console_input = text;
                }
                Event::Doc(cells) => {
                    self.live_cells = cells.into_iter().map(cell_from_doc).collect();
                    self.running_cell = None;
                }
                Event::Toolboxes(items) => {
                    self.toolbox_loading = false;
                    if let Some(t) = items.first() {
                        if self.toolbox_selected.is_none() {
                            self.toolbox_selected = Some(t.id.clone());
                        }
                    }
                    self.toolboxes = items;
                }
                Event::Reference(items) => {
                    self.ref_loading = false;
                    if let Some(first) = items.first() {
                        let keep = self
                            .ref_selected
                            .as_ref()
                            .map(|n| items.iter().any(|i| &i.name == n))
                            .unwrap_or(false);
                        if !keep {
                            self.ref_selected = Some(first.name.clone());
                        }
                    } else {
                        self.ref_selected = None;
                    }
                    self.ref_items = items;
                }
                Event::Lockfile { path, packages } => {
                    let text = format!("Lockfile written: {packages} package(s) in {path}");
                    self.lockfile_note = Some(text.clone());
                    self.notify(text, ToastKind::Success);
                }
                Event::Dead(m) => {
                    prompt = Some(m);
                }
            }
        }
        if unresponsive && !self.was_unresponsive {
            prompt = Some("The Python kernel is not answering. Restart it?".into());
        }
        self.was_unresponsive = unresponsive;
        if let Some((xl, yl)) = self.pending_zoom.take() {
            // Coalesce scroll zoom: one kernel redraw per 80 ms at most.
            let ready = self.last_zoom_sent.elapsed() >= Duration::from_millis(80);
            match &mut self.kernel {
                Some(k) if k.state == State::Idle && ready => {
                    k.zoom(xl, yl);
                    self.last_zoom_sent = Instant::now();
                }
                _ => self.pending_zoom = Some((xl, yl)),
            }
            if self.pending_zoom.is_some() {
                ctx.request_repaint_after(Duration::from_millis(40));
            }
        }
        if dead && !self.was_dead && prompt.is_none() {
            prompt = Some(
                dead_msg.unwrap_or_else(|| "The Python kernel stopped. Restart it?".into()),
            );
        }
        self.was_dead = dead;
        if let Some(p) = prompt {
            if self.restart_ask.is_none() {
                self.restart_ask = Some(p);
            }
        }
    }

    fn restart_kernel(&mut self, _ctx: &egui::Context, note: &str) {
        self.start_kernel();
        self.push_console(ConsoleKind::Info, note);
    }

    fn load_plot(&mut self, ctx: &egui::Context, path: &str, xlim: [f64; 2], ylim: [f64; 2]) {
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) => {
                self.push_console(ConsoleKind::Error, format!("Could not read figure: {e}"));
                return;
            }
        };
        let img = match image::load_from_memory(&bytes) {
            Ok(i) => i.to_rgba8(),
            Err(e) => {
                self.push_console(ConsoleKind::Error, format!("Could not decode figure: {e}"));
                return;
            }
        };
        let size = [img.width() as usize, img.height() as usize];
        let color = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
        let tex = ctx.load_texture(
            format!("plot_{}", self.plot_serial),
            color,
            TextureOptions::LINEAR,
        );
        self.plot_serial += 1;
        self.plot_tex = Some(tex);
        self.plot_size = vec2(size[0] as f32, size[1] as f32);
        self.plot_path = Some(path.to_owned());
        self.plot_xlim = Some(xlim);
        self.plot_ylim = Some(ylim);
        if self.plot_xlim0.is_none() {
            self.plot_xlim0 = Some(xlim);
            self.plot_ylim0 = Some(ylim);
        }
        self.pan = Vec2::ZERO;
        self.target_pan = Vec2::ZERO;
    }

    fn new_tab(&mut self) {
        let n = self.tabs.len() + 1;
        self.tabs.push(Tab {
            name: format!("untitled_{n}.py"),
            path: None,
            code: String::new(),
            dirty: false,
        });
        self.active = self.tabs.len() - 1;
    }

    /// Zoom is saved per workspace, so each workspace keeps its own UI scale.
    fn set_zoom(&mut self, ctx: &egui::Context, next: f32) {
        let z = ((next * 20.0).round() / 20.0).clamp(0.8, 2.0);
        self.ui_zoom = z;
        ctx.set_zoom_factor(z);
        let dir = self.workspace.join(".numspace");
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("zoom.txt"), format!("{z}\n"));
        self.notify(format!("UI scale {}%", (z * 100.0).round()), ToastKind::Info);
    }

    fn open_file(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_directory(&self.workspace)
            .add_filter("Python", &["py"])
            .pick_file()
        else {
            return;
        };
        if self.tabs[self.active].dirty {
            self.confirm_discard = Some(Some(path));
            return;
        }
        self.load_file(path);
    }

    fn load_file(&mut self, path: PathBuf) {
        let canon = path.canonicalize().unwrap_or_else(|_| path.clone());
        if let Some(idx) = self.tabs.iter().position(|t| {
            t.path
                .as_ref()
                .map(|p| p.canonicalize().unwrap_or_else(|_| p.clone()))
                == Some(canon.clone())
        }) {
            self.active = idx;
            return;
        }
        match std::fs::read_to_string(&path) {
            Ok(text) => {
                let tab = &mut self.tabs[self.active];
                tab.code = text;
                tab.path = Some(path.clone());
                tab.name = file_name(&path);
                tab.dirty = false;
            }
            Err(e) => self.push_console(ConsoleKind::Error, format!("Could not open file: {e}")),
        }
    }

    fn pick_save_path(&mut self) -> Option<PathBuf> {
        let path = rfd::FileDialog::new()
            .set_directory(&self.workspace)
            .add_filter("Python", &["py"])
            .set_file_name("script.py")
            .save_file()?;
        Some(if path.extension().is_none() {
            path.with_extension("py")
        } else {
            path
        })
    }

    fn save_current(&mut self) {
        let existing = self.tabs[self.active].path.clone();
        let path = match existing {
            Some(p) => p,
            None => match self.pick_save_path() {
                Some(p) => p,
                None => return,
            },
        };
        let code = self.tabs[self.active].code.clone();
        match std::fs::write(&path, &code) {
            Ok(_) => {
                self.tabs[self.active].path = Some(path.clone());
                self.tabs[self.active].name = file_name(&path);
                self.tabs[self.active].dirty = false;
                self.workspace_files = scan_workspace_files(&self.workspace);
                let saved = self.tabs[self.active].name.clone();
                self.notify(format!("Saved {saved}"), ToastKind::Success);
            }
            Err(e) => self.push_console(ConsoleKind::Error, format!("Could not save file: {e}")),
        }
    }

    fn run_current(&mut self) {
        match self.kernel.as_ref().map(|k| k.state) {
            Some(State::Idle) => {}
            Some(State::Running) => return,
            Some(State::Dead) => {
                self.push_console(
                    ConsoleKind::Error,
                    "The Python kernel is stopped. Press Restart to start it.",
                );
                return;
            }
            None => {
                self.push_console(
                    ConsoleKind::Error,
                    "No Python kernel is running. Pick an interpreter in the Packages panel.",
                );
                return;
            }
        }
        let existing = self.tabs[self.active].path.clone();
        let path = match existing {
            Some(p) => p,
            None => match self.pick_save_path() {
                Some(p) => p,
                None => {
                    self.push_console(ConsoleKind::Info, "Run cancelled: the file was not saved.");
                    return;
                }
            },
        };
        let code = self.tabs[self.active].code.clone();
        if let Err(e) = std::fs::write(&path, &code) {
            self.push_console(
                ConsoleKind::Error,
                format!("Could not save {}: {e}", path.display()),
            );
            return;
        }
        self.tabs[self.active].path = Some(path.clone());
        self.tabs[self.active].name = file_name(&path);
        self.tabs[self.active].dirty = false;
        self.push_console(ConsoleKind::Rule, format!("run {}", file_name(&path)));
        if let Some(k) = &mut self.kernel {
            k.run_file(&path);
        }
    }

    fn submit_console(&mut self) {
        let line = self.console_input.trim().to_owned();
        if line.is_empty() {
            return;
        }
        self.console_input.clear();
        self.console_history.push(line.clone());
        self.history_pos = None;
        match self.kernel.as_ref().map(|k| k.state) {
            Some(State::Idle) => {}
            Some(State::Running) => {
                self.push_console(
                    ConsoleKind::Info,
                    "The kernel is busy. Wait for the current run to finish.",
                );
                self.console_input = line;
                return;
            }
            _ => {
                self.push_console(
                    ConsoleKind::Error,
                    "No Python kernel is running. Pick an interpreter in the Packages panel.",
                );
                return;
            }
        }
        if line == "pip" || line.starts_with("pip ") {
            let args: Vec<String> = line[3..].split_whitespace().map(str::to_owned).collect();
            if args.is_empty() {
                self.push_console(
                    ConsoleKind::Info,
                    "Use pip install <package> to add a package. The app asks before network use.",
                );
                self.console_input = line;
                return;
            }
            self.pending_pip = Some(args);
            return;
        }
        self.push_console(ConsoleKind::Echo, format!(">> {line}"));
        if let Some(k) = &mut self.kernel {
            k.run_line(&line);
        }
    }

    fn stop_current(&mut self) {
        if let Some(k) = &mut self.kernel {
            let _ = k.restart();
        }
        self.push_console(ConsoleKind::Info, "Kernel stopped and restarted.");
    }

    fn run_selection(&mut self) {
        let (a, b) = match self.editor_selection {
            Some((x, y)) if x < y => (x, y),
            _ => {
                self.push_console(ConsoleKind::Info, "Select some code first.");
                return;
            }
        };
        let code = self.tabs[self.active].code.clone();
        let chars: Vec<char> = code.chars().collect();
        if b > chars.len() {
            return;
        }
        let selected: String = chars[a..b].iter().collect();
        let start_line = chars[..a].iter().filter(|c| **c == '\n').count();
        let mut text = String::new();
        for _ in 0..start_line {
            text.push('\n');
        }
        text.push_str(&selected);
        let fname = self.tabs[self.active]
            .path
            .clone()
            .unwrap_or_else(|| PathBuf::from("<selection>"));
        self.push_console(ConsoleKind::Rule, "run selection".to_string());
        if let Some(k) = &mut self.kernel {
            k.run_selection(&text, &fname.to_string_lossy());
        }
    }

    fn run_line_at_cursor(&mut self) {
        let code = self.tabs[self.active].code.clone();
        let chars: Vec<char> = code.chars().collect();
        let cursor = self.editor_selection.map(|x| x.0).unwrap_or(0).min(chars.len());
        // find line boundaries
        let mut line_start = 0usize;
        for i in (0..cursor).rev() {
            if chars[i] == '\n' {
                line_start = i + 1;
                break;
            }
        }
        let mut line_end = chars.len();
        for i in cursor..chars.len() {
            if chars[i] == '\n' {
                line_end = i;
                break;
            }
        }
        let line_text: String = chars[line_start..line_end].iter().collect();
        if line_text.trim().is_empty() {
            self.push_console(ConsoleKind::Info, "Nothing to run on this line.");
            return;
        }
        let start_line = chars[..line_start].iter().filter(|c| **c == '\n').count();
        let mut text = String::new();
        for _ in 0..start_line {
            text.push('\n');
        }
        text.push_str(&line_text);
        let fname = self.tabs[self.active]
            .path
            .clone()
            .unwrap_or_else(|| PathBuf::from("<console>"));
        self.push_console(ConsoleKind::Rule, "run line".to_string());
        if let Some(k) = &mut self.kernel {
            k.run_selection(&text, &fname.to_string_lossy());
        }
    }

    fn request_completion(&mut self) {
        let code = self.tabs[self.active].code.clone();
        let chars: Vec<char> = code.chars().collect();
        let cursor = self.caret.min(chars.len());
        let mut line = 1usize;
        let mut col = 0usize;
        for i in 0..cursor {
            if chars[i] == '\n' {
                line += 1;
                col = 0;
            } else {
                col += 1;
            }
        }
        self.show_completion = true;
        if let Some(k) = &mut self.kernel {
            k.complete(&code, line as u32, col as u32);
        }
    }

    fn ask_restart(&mut self, reason: &str) {
        if self.kernel.is_none() {
            self.start_kernel();
            return;
        }
        self.restart_ask = Some(reason.to_owned());
    }

    fn start_venv(&mut self) {
        if self.venv_rx.is_some() {
            return;
        }
        let Some(py) = self.python.clone() else {
            self.python_error =
                Some("No Python found. Choose an interpreter first.".into());
            return;
        };
        let ws = self.workspace.clone();
        let (tx, rx) = channel();
        self.venv_rx = Some(rx);
        self.venv_note = Some("Making .venv in the workspace...".into());
        std::thread::spawn(move || {
            let mut cmd = std::process::Command::new(&py.program);
            cmd.args(["-m", "venv", ".venv"]).current_dir(&ws);
            no_window(&mut cmd);
            let res = match cmd.output() {
                Ok(o) if o.status.success() => {
                    let venv_python = if cfg!(windows) {
                        ws.join(".venv/Scripts/python.exe")
                    } else {
                        ws.join(".venv/bin/python")
                    };
                    Ok(venv_python)
                }
                Ok(o) => {
                    let err = String::from_utf8_lossy(&o.stderr).trim().to_owned();
                    Err(if err.is_empty() { "python -m venv failed".into() } else { err })
                }
                Err(e) => Err(e.to_string()),
            };
            let _ = tx.send(res);
        });
    }

    fn choose_python(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Python", &["exe"])
            .pick_file()
        else {
            return;
        };
        match probe(&path.to_string_lossy()) {
            Some(spec) => {
                self.python = Some(spec);
                self.python_error = None;
                self.start_kernel();
            }
            None => {
                self.python_error = Some("That file is not a working Python interpreter.".into());
            }
        }
    }

    fn set_light(&mut self, light: bool, ctx: &egui::Context) {
        setup_style(ctx, light);
        self.editor.set_palette(editor_palette());
        let dir = self.workspace.join(".numspace");
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("theme.txt"), if light { "light" } else { "dark" });
        self.workspace_files = scan_workspace_files(&self.workspace);
        ctx.request_repaint();
    }

    fn open_find(&mut self) {
        self.show_find = true;
        self.find_focus = true;
    }

    fn open_egress(&mut self) {
        self.show_egress = true;
        self.egress_allow = load_egress_allow(&self.workspace);
        self.egress_note = None;
    }

    fn open_palette(&mut self) {
        self.show_palette = true;
        self.palette_query.clear();
        self.palette_last_query.clear();
        self.palette_index = 0;
        self.palette_focus = true;
        self.workspace_files = scan_workspace_files(&self.workspace);
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let (run, stop, save, open, new_file, complete, esc, palette, find, zoom_in, zoom_out, zoom_reset) =
            ctx.input(|i| {
                (
                    (i.key_pressed(egui::Key::F5) && !i.modifiers.shift)
                        || (i.modifiers.ctrl && i.key_pressed(egui::Key::Enter)),
                    i.modifiers.shift && i.key_pressed(egui::Key::F5),
                    i.modifiers.ctrl && i.key_pressed(egui::Key::S),
                    i.modifiers.ctrl && i.key_pressed(egui::Key::O),
                    i.modifiers.ctrl && i.key_pressed(egui::Key::N),
                    i.modifiers.ctrl && i.key_pressed(egui::Key::Space),
                    i.key_pressed(egui::Key::Escape),
                    (i.modifiers.ctrl && i.key_pressed(egui::Key::K)) || i.key_pressed(egui::Key::F1),
                    i.modifiers.ctrl && i.key_pressed(egui::Key::F),
                    i.modifiers.ctrl
                        && (i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals)),
                    i.modifiers.ctrl && i.key_pressed(egui::Key::Minus),
                    i.modifiers.ctrl && i.key_pressed(egui::Key::Num0),
                )
            });
        // A dialog owns the keys and the mouse until it closes.
        let dialog_open = self.show_ref
            || self.show_toolboxes
            || self.show_egress
            || self.builder_open
            || self.var_editor.is_some()
            || self.table_view.is_some()
            || self.restart_ask.is_some()
            || self.pending_pip.is_some()
            || self.pending_tab_close
            || self.confirm_discard.is_some();
        if zoom_in {
            self.set_zoom(ctx, self.ui_zoom + 0.1);
        }
        if zoom_out {
            self.set_zoom(ctx, self.ui_zoom - 0.1);
        }
        if zoom_reset {
            self.set_zoom(ctx, 1.0);
        }
        if new_file {
            self.new_tab();
        }
        if stop {
            if matches!(self.kernel.as_ref().map(|k| k.state), Some(State::Running)) {
                self.stop_current();
            }
        }
        if palette {
            if self.show_palette {
                self.show_palette = false;
            } else {
                self.open_palette();
            }
            return;
        }
        if esc {
            if self.show_palette {
                self.show_palette = false;
                return;
            }
            self.show_egress = false;
            self.show_toolboxes = false;
            self.show_ref = false;
            self.show_completion = false;
            self.table_view = None;
            self.builder_open = false;
            self.show_find = false;
            return;
        }
        if self.show_palette || dialog_open {
            return;
        }
        if find {
            if self.show_find {
                self.show_find = false;
            } else {
                self.open_find();
            }
        }
        if run {
            self.run_current();
        }
        if save {
            self.save_current();
        }
        if open {
            self.open_file();
        }
        if complete {
            self.request_completion();
        }
    }

    // ---------- Menu, toolbar, and panes ----------

    fn menu_bar(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let full = ui.max_rect();
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = SP8;
            ui.label(RichText::new("NumSpace").font(mono_strong(TS_LG)).color(ink()));
            ui.add_space(SP4);
            let menu_font = |s: &str| RichText::new(s).font(sans(TS_BASE)).color(ink_soft());

            ui.menu_button(menu_font("File"), |ui| {
                ui.set_min_width(232.0);
                if components::menu_item(ui, "New file", "Ctrl+N") {
                    self.new_tab();
                    ui.close();
                }
                if components::menu_item(ui, "Open file…", "Ctrl+O") {
                    ui.close();
                    self.open_file();
                }
                if components::menu_item(ui, "Save", "Ctrl+S") {
                    ui.close();
                    self.save_current();
                }
                ui.separator();
                if components::menu_item(ui, "Write environment lockfile", "") {
                    ui.close();
                    if let Some(k) = &mut self.kernel {
                        k.write_lockfile();
                    }
                }
            });

            ui.menu_button(menu_font("Edit"), |ui| {
                ui.set_min_width(232.0);
                if components::menu_item(ui, "Command palette", "Ctrl+K") {
                    ui.close();
                    self.open_palette();
                }
                if components::menu_item(ui, "Find and replace", "Ctrl+F") {
                    ui.close();
                    self.open_find();
                }
                if components::menu_item(ui, "Trigger completion", "Ctrl+Space") {
                    ui.close();
                    self.request_completion();
                }
                ui.separator();
                if components::menu_item(ui, "Clear console", "") {
                    ui.close();
                    self.clear_console_with_undo();
                }
            });

            ui.menu_button(menu_font("View"), |ui| {
                ui.set_min_width(248.0);
                if components::menu_item(ui, "Live notebook", "") {
                    ui.close();
                    self.live_mode = !self.live_mode;
                    if self.live_mode {
                        self.request_doc();
                    }
                }
                if components::menu_item(ui, "App Builder", "") {
                    ui.close();
                    self.builder_open = true;
                }
                if components::menu_item(ui, "Toolboxes", "") {
                    ui.close();
                    self.show_toolboxes = true;
                    self.toolbox_loading = true;
                    self.request_toolboxes();
                }
                if components::menu_item(ui, "Function reference", "") {
                    ui.close();
                    self.show_ref = true;
                    self.ref_loading = true;
                    self.request_reference();
                }
                ui.separator();
                if components::menu_item(ui, "Egress Monitor", "") {
                    ui.close();
                    self.open_egress();
                }
                let theme_item = if is_light() { "Switch to dark theme" } else { "Switch to light theme" };
                if components::menu_item(ui, theme_item, "") {
                    ui.close();
                    self.set_light(!is_light(), &ctx);
                }
                ui.separator();
                if components::menu_item(ui, "Zoom in", "Ctrl+=") {
                    ui.close();
                    self.set_zoom(&ctx, self.ui_zoom + 0.1);
                }
                if components::menu_item(ui, "Zoom out", "Ctrl+-") {
                    ui.close();
                    self.set_zoom(&ctx, self.ui_zoom - 0.1);
                }
                if components::menu_item(ui, "Reset zoom", "Ctrl+0") {
                    ui.close();
                    self.set_zoom(&ctx, 1.0);
                }
            });

            ui.menu_button(menu_font("Run"), |ui| {
                ui.set_min_width(248.0);
                if components::menu_item(ui, "Run file", "F5") {
                    ui.close();
                    self.run_current();
                }
                if components::menu_item(ui, "Run selection", "") {
                    ui.close();
                    self.run_selection();
                }
                if components::menu_item(ui, "Run line at cursor", "") {
                    ui.close();
                    self.run_line_at_cursor();
                }
                ui.separator();
                if components::menu_item(ui, "Stop and restart kernel", "Shift+F5") {
                    ui.close();
                    self.stop_current();
                }
                if components::menu_item(ui, "Restart kernel…", "") {
                    ui.close();
                    self.ask_restart("Restart clears all variables in the live session.");
                }
            });

            ui.menu_button(menu_font("Help"), |ui| {
                ui.set_min_width(248.0);
                if components::menu_item(ui, "Function reference", "") {
                    ui.close();
                    self.show_ref = true;
                    self.ref_loading = true;
                    self.request_reference();
                }
                if components::menu_item(ui, "Command palette", "Ctrl+K") {
                    ui.close();
                    self.open_palette();
                }
                ui.separator();
                ui.label(RichText::new("NumSpace 4.3.0").font(mono(TS_XS)).color(muted()));
                ui.label(RichText::new("Offline by design. No account, no telemetry.").font(sans(TS_SM)).color(muted()));
            });

            ui.add_space(SP8);
            let palette_w = (ui.available_width() - 192.0).clamp(180.0, 360.0);
            if components::command_button(ui, palette_w).clicked() {
                self.open_palette();
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let theme_label = if is_light() { "Dark" } else { "Light" };
                if button(ui, theme_label, Kind::Ghost)
                    .on_hover_text("Toggle light and dark theme")
                    .clicked()
                {
                    self.set_light(!is_light(), &ctx);
                }
                if button(ui, &format!("Egress {}", self.egress.len()), Kind::Ghost)
                    .on_hover_text("Egress Monitor: whitelist and live connection log")
                    .clicked()
                {
                    self.open_egress();
                }
            });
        });
        ui.painter().hline(
            full.x_range(),
            full.bottom() + SP4,
            Stroke::new(1.0, border()),
        );
    }

    fn toolbar(&mut self, ui: &mut Ui) {
        let rel = active_relative_path(&self.workspace, &self.tabs[self.active]);
        let dirty = self.tabs[self.active].dirty;
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = SP8;
            ui.label(RichText::new("workspace").font(mono(TS_XS)).color(muted()));
            ui.label(RichText::new(rel).font(mono_medium(TS_BASE)).color(ink()));
            if dirty {
                badge(ui, "edited", accent_soft(), accent_text());
            }
            ui.add_space(SP8);
            if toggle(ui, "Live", self.live_mode)
                .on_hover_text("Live notebook view of the current file")
                .clicked()
            {
                self.live_mode = !self.live_mode;
                if self.live_mode {
                    self.request_doc();
                }
            }
            if toggle(ui, "Builder", self.builder_open)
                .on_hover_text("App Builder: canvas, palette, properties and callbacks")
                .clicked()
            {
                self.builder_open = !self.builder_open;
            }
            if toggle(ui, "Toolboxes", self.show_toolboxes)
                .on_hover_text("MATLAB equivalents as on-demand toolboxes")
                .clicked()
            {
                self.show_toolboxes = !self.show_toolboxes;
                if self.show_toolboxes {
                    self.toolbox_loading = true;
                    self.request_toolboxes();
                }
            }
            if toggle(ui, "Reference", self.show_ref)
                .on_hover_text("Function reference: signatures, examples, MATLAB notes")
                .clicked()
            {
                self.show_ref = !self.show_ref;
                if self.show_ref {
                    self.ref_loading = true;
                    self.request_reference();
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let ready = matches!(self.kernel.as_ref().map(|k| k.state), Some(State::Idle));
                let running = matches!(self.kernel.as_ref().map(|k| k.state), Some(State::Running));
                ui.add_enabled_ui(ready, |ui| {
                    if button(ui, "Run", Kind::Primary)
                        .on_hover_text("Run the current file (F5)")
                        .clicked()
                    {
                        self.run_current();
                    }
                });
                kbd(ui, "F5");
                ui.add_enabled_ui(running, |ui| {
                    if button(ui, "Stop", Kind::Quiet)
                        .on_hover_text("Stop the run and restart the kernel (Shift+F5)")
                        .clicked()
                    {
                        self.stop_current();
                    }
                });
                if button(ui, "Restart", Kind::Quiet)
                    .on_hover_text("Restart clears all session variables")
                    .clicked()
                {
                    self.ask_restart("Restart clears all variables in the live session.");
                }
                if button(ui, "Save", Kind::Quiet)
                    .on_hover_text("Save the current file (Ctrl+S)")
                    .clicked()
                {
                    self.save_current();
                }
            });
        });
    }

    fn sidebar_pane(&mut self, ui: &mut Ui) {
        let ws_name = file_name(&self.workspace);
        let ws_display = compact_workspace(&self.workspace);
        ui.add_space(SP4);
        section_label(ui, "Workspace");
        ui.label(
            RichText::new(if ws_name.is_empty() { "workspace" } else { &ws_name })
                .font(mono_strong(TS_MD))
                .color(ink()),
        );
        ui.label(RichText::new(ws_display).font(mono(TS_XS)).color(muted()));
        ui.add_space(SP12);

        let active_path = self.tabs[self.active].path.clone();
        let dirty = self.tabs[self.active].dirty;
        let files = self.workspace_files.clone();
        let vars_len = self.vars.len();
        let pkgs_len = self.packages.len();
        let inspector = self.inspector_tab;
        let mut open_path: Option<PathBuf> = None;
        let mut data_pick: Option<String> = None;
        let mut set_inspector: Option<usize> = None;

        ScrollArea::vertical()
            .id_salt("sidebar_files")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for group in ["Sample scripts", "Workspace", "Data", "Figures"] {
                    let rows: Vec<&WorkspaceFileInfo> = files.iter().filter(|f| f.group == group).collect();
                    if rows.is_empty() {
                        continue;
                    }
                    section_label(ui, group);
                    for f in rows {
                        if f.is_python {
                            let active = active_path
                                .as_ref()
                                .map(|p| same_file(p, &f.path))
                                .unwrap_or(false);
                            let meta = if active && dirty { "edited" } else { "" };
                            if list_row(ui, &f.label, meta, active).clicked() {
                                open_path = Some(f.path.clone());
                            }
                        } else {
                            let ext = f
                                .path
                                .extension()
                                .and_then(|e| e.to_str())
                                .unwrap_or("")
                                .to_ascii_uppercase();
                            let row = ui
                                .horizontal(|ui| {
                                    ui.add_space(SP12);
                                    ui.label(
                                        RichText::new(&f.label).font(mono(TS_SM)).color(ink_soft()),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(
                                            RichText::new(ext).font(mono(TS_XS)).color(muted()),
                                        );
                                    });
                                })
                                .response
                                .interact(Sense::click())
                                .on_hover_text("Put a reader call for this file in the console")
                                .on_hover_cursor(CursorIcon::PointingHand);
                            if row.clicked() {
                                data_pick = Some(f.rel.clone());
                            }
                            ui.add_space(SP4);
                        }
                    }
                    ui.add_space(SP8);
                }
                rule(ui);
                ui.add_space(SP8);
                section_label(ui, "Session");
                if list_row(ui, "Variables", &vars_len.to_string(), inspector == 0).clicked() {
                    set_inspector = Some(0);
                }
                if list_row(ui, "Packages", &pkgs_len.to_string(), inspector == 1).clicked() {
                    set_inspector = Some(1);
                }
                ui.add_space(SP12);
                ui.label(
                    RichText::new("Files and variables stay on this machine.")
                        .font(sans(TS_XS))
                        .color(muted()),
                );
            });

        if let Some(tab) = set_inspector {
            self.inspector_tab = tab;
        }
        if let Some(path) = open_path {
            self.open_workspace_file(path);
        }
        if let Some(rel) = data_pick {
            self.console_input = open_command(&rel);
            ui.ctx()
                .memory_mut(|m| m.request_focus(egui::Id::new("console_input")));
        }
    }

    fn status_bar(&mut self, ui: &mut Ui) {
        let code = &self.tabs[self.active].code;
        let cursor = self.caret.min(code.chars().count());
        let mut line = 1usize;
        let mut col = 1usize;
        for (i, ch) in code.chars().enumerate() {
            if i >= cursor {
                break;
            }
            if ch == '\n' {
                line += 1;
                col = 1;
            } else {
                col += 1;
            }
        }
        let mut restart_now = false;
        let mut fix_python = false;
        let no_python = self.python.is_none();
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = SP8;
            let (label, bg, fg, alert) = if no_python {
                ("No Python", red_bg(), red_fg(), false)
            } else {
                match self.kernel.as_ref().map(|k| k.state) {
                    Some(State::Idle) => ("Ready", green_bg(), green_fg(), false),
                    Some(State::Running) => ("Running", yellow_bg(), yellow_fg(), false),
                    Some(State::Dead) => ("Stopped", red_bg(), red_fg(), true),
                    None => ("Starting", yellow_bg(), yellow_fg(), true),
                }
            };
            badge(ui, label, bg, fg);
            if no_python
                && link_button(ui, "Choose Python")
                    .on_hover_text("Open Packages and pick an interpreter")
                    .clicked()
            {
                fix_python = true;
            }
            if alert
                && link_button(ui, "Restart")
                    .on_hover_text("Start the Python kernel again")
                    .clicked()
            {
                restart_now = true;
            }
            let py = match &self.python {
                Some(p) => format!("Python {}", p.version),
                None => "Python not found".to_string(),
            };
            ui.label(RichText::new(py).font(mono(TS_XS)).color(muted()));
            ui.label(RichText::new(format!("Ln {line}, Col {col}")).font(mono(TS_XS)).color(muted()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let mut parts: Vec<String> = Vec::new();
                parts.push("Offline · no telemetry".into());
                if let Some(mb) = self.peak_rss_mb {
                    parts.push(format!("peak {mb:.0} MB"));
                }
                if let Some(ms) = self.last_run_ms {
                    parts.push(if ms >= 1000.0 {
                        format!("run {:.2} s", ms / 1000.0)
                    } else {
                        format!("run {:.0} ms", ms)
                    });
                }
                ui.label(
                    RichText::new(parts.join("   ·   "))
                        .font(mono(TS_XS))
                        .color(muted()),
                );
            });
        });
        if fix_python {
            self.inspector_tab = 1;
        }
        if restart_now {
            self.start_kernel();
        }
    }

    fn editor_pane(&mut self, ui: &mut Ui) {
        let page_title = if self.live_mode { "Live notebook" } else { "Editor" };
        card().show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            let names: Vec<String> = self.tabs.iter().map(|t| t.name.clone()).collect();
            let dirt: Vec<bool> = self.tabs.iter().map(|t| t.dirty).collect();
            match tabs(ui, &names, self.active, &dirt, self.tabs.len() > 1) {
                TabAction::Select(i) => self.active = i,
                TabAction::Add => self.new_tab(),
                TabAction::Close(i) => {
                    self.active = i.min(self.tabs.len().saturating_sub(1));
                    if self.tabs[self.active].dirty {
                        self.pending_tab_close = true;
                    } else {
                        self.tabs.remove(self.active);
                        if self.active >= self.tabs.len() {
                            self.active = self.tabs.len().saturating_sub(1);
                        }
                    }
                }
                TabAction::None => {}
            }
            ui.add_space(SP8);
            ui.horizontal(|ui| {
                ui.label(RichText::new(page_title).font(heading(TS_LG)).color(ink()));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let ready = matches!(self.kernel.as_ref().map(|k| k.state), Some(State::Idle));
                    if toggle(ui, "Find", self.show_find).clicked() {
                        if self.show_find {
                            self.show_find = false;
                        } else {
                            self.open_find();
                        }
                    }
                    ui.add_enabled_ui(ready && !self.live_mode, |ui| {
                        if button(ui, "Run line", Kind::Ghost)
                            .on_hover_text("Run the line at the cursor")
                            .clicked()
                        {
                            self.run_line_at_cursor();
                        }
                        if button(ui, "Run selection", Kind::Ghost)
                            .on_hover_text("Run the selected code")
                            .clicked()
                        {
                            self.run_selection();
                        }
                    });
                });
            });
            ui.label(
                RichText::new(if self.live_mode {
                    "Text, LaTeX, code, output and figures in one view. Tune a control to re-run its cell."
                } else {
                    "Plain Python, 0-based indices. F5 runs the whole file in the shared session."
                })
                .font(sans(TS_SM))
                .color(muted()),
            );
            if self.show_find {
                ui.add_space(SP8);
                ui.horizontal(|ui| {
                    let find_w = ((ui.available_width() - 150.0) / 2.0).clamp(80.0, 180.0);
                    let find = ui.add_sized(
                        vec2(find_w, SP32),
                        egui::TextEdit::singleline(&mut self.find_text)
                            .id(egui::Id::new("find_input"))
                            .hint_text("Find in file")
                            .font(sans(TS_SM)),
                    );
                    if self.find_focus {
                        find.request_focus();
                        self.find_focus = false;
                    }
                    ui.add_sized(
                        vec2(find_w, SP32),
                        egui::TextEdit::singleline(&mut self.replace_text)
                            .hint_text("Replace with")
                            .font(sans(TS_SM)),
                    );
                    let enabled = !self.find_text.is_empty();
                    ui.add_enabled_ui(enabled, |ui| {
                        if button(ui, "Replace all", Kind::Quiet).clicked() {
                            let f = self.find_text.clone();
                            let r = self.replace_text.clone();
                            self.tabs[self.active].code =
                                self.tabs[self.active].code.replace(&f, &r);
                            self.tabs[self.active].dirty = true;
                        }
                    });
                    if button(ui, "×", Kind::Ghost).clicked() {
                        self.show_find = false;
                    }
                });
            }
            ui.add_space(SP8);
            if self.live_mode {
                self.live_pane(ui);
                return;
            }
            if let Some(line) = self.pending_jump.take() {
                let code = &self.tabs[self.active].code;
                let mut idx = 0usize;
                for (i, l) in code.split('\n').enumerate() {
                    if i + 1 == line as usize {
                        break;
                    }
                    idx += l.chars().count() + 1;
                }
                let id = ui.make_persistent_id("numspace_editor");
                let mut state =
                    egui::widgets::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
                state.cursor.set_char_range(Some(egui::text_selection::CCursorRange::one(
                    egui::text::CCursor::new(idx),
                )));
                state.store(ui.ctx(), id);
            }
            let code = &mut self.tabs[self.active].code;
            let out = self.editor.show(ui, code);
            if out.response.changed() {
                self.tabs[self.active].dirty = true;
            }
            self.editor_selection = out.cursor_range.map(|r| {
                let a = r.primary.index.0;
                let b = r.secondary.index.0;
                if a <= b { (a, b) } else { (b, a) }
            });
            if let Some(r) = out.cursor_range {
                self.caret = r.primary.index.0;
                let caret_rect = out.galley.pos_from_cursor(r.primary);
                self.completion_pos = Some(out.galley_pos + caret_rect.left_bottom().to_vec2());
            }
        });
    }

    fn request_doc(&mut self) {
        if let Some(k) = &mut self.kernel {
            k.parse_doc(&self.tabs[self.active].code);
        }
    }

    fn request_toolboxes(&mut self) {
        if let Some(k) = &mut self.kernel {
            k.list_toolboxes();
        }
    }

    fn request_reference(&mut self) {
        let q = self.ref_filter.clone();
        if let Some(k) = &mut self.kernel {
            k.reference(&q);
        }
    }

    fn sync_live_to_tab(&mut self) {
        let mut code = String::new();
        for c in &self.live_cells {
            if !c.header.is_empty() {
                code.push_str(&c.header);
                code.push('\n');
            }
            code.push_str(&c.source);
        }
        self.tabs[self.active].code = code;
        self.tabs[self.active].dirty = true;
    }

    fn run_live_cell(&mut self, idx: usize, button_idx: Option<usize>) {
        if !matches!(self.kernel.as_ref().map(|k| k.state), Some(State::Idle)) {
            return;
        }
        let Some(cell) = self.live_cells.get_mut(idx) else { return };
        cell.output.clear();
        cell.error.clear();
        cell.tex = None;
        let mut map = serde_json::Map::new();
        for (wi, w) in cell.widgets.iter().enumerate() {
            let val = match w.kind.as_str() {
                "slider" => serde_json::json!(w.value),
                "dropdown" => serde_json::json!(w.choice),
                "button" => serde_json::json!(button_idx == Some(wi)),
                _ => continue,
            };
            map.insert(w.name.clone(), val);
        }
        let source = cell.source.clone();
        self.running_cell = Some(idx);
        if let Some(k) = &mut self.kernel {
            k.run_cell(&source, &serde_json::Value::Object(map));
        }
    }

    fn live_pane(&mut self, ui: &mut Ui) {
        let mut refresh = false;
        ui.horizontal(|ui| {
            if button(ui, "Refresh", Kind::Quiet).clicked() {
                refresh = true;
            }
            ui.label(
                RichText::new("# %% cells  ·  # %% [markdown] for text and LaTeX")
                    .font(mono(TS_XS))
                    .color(muted()),
            );
        });
        if refresh {
            self.request_doc();
        }
        if self.live_cells.is_empty() {
            ui.add_space(8.0);
            ui.label(
                RichText::new("No cells yet. Press Refresh, or write `# %%` cells in the editor.")
                    .font(sans(TS_SM))
                    .color(muted()),
            );
            return;
        }
        let idle = matches!(self.kernel.as_ref().map(|k| k.state), Some(State::Idle));
        let mut actions: Vec<(usize, Option<usize>)> = Vec::new();
        let mut code_changed = false;
        ScrollArea::vertical()
            .id_salt("live_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (i, cell) in self.live_cells.iter_mut().enumerate() {
                    if cell.kind == "markdown" {
                        Frame::new()
                            .fill(warm())
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::same(10))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                render_markdown(ui, &cell.text);
                            });
                        ui.add_space(8.0);
                        continue;
                    }
                    Frame::new()
                        .fill(surface())
                        .stroke(Stroke::new(1.0, border()))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!("CELL {}", i + 1))
                                        .font(mono(TS_2XS))
                                        .color(muted()),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.add_enabled_ui(idle, |ui| {
                                        if button(ui, "Run cell", Kind::Quiet).clicked() {
                                            actions.push((i, None));
                                        }
                                    });
                                });
                            });
                            let rows = cell.source.lines().count().clamp(2, 14);
                            let resp = ui.add(
                                egui::TextEdit::multiline(&mut cell.source)
                                    .code_editor()
                                    .font(mono(TS_SM))
                                    .desired_rows(rows)
                                    .desired_width(f32::INFINITY),
                            );
                            if resp.changed() {
                                code_changed = true;
                            }
                            if !cell.widgets.is_empty() {
                                ui.add_space(6.0);
                                let mut rerun = false;
                                let mut released = false;
                                for (wi, w) in cell.widgets.iter_mut().enumerate() {
                                    match w.kind.as_str() {
                                        "slider" => {
                                            let step = if w.step > 0.0 {
                                                w.step
                                            } else {
                                                ((w.max - w.min) / 100.0).max(1e-6)
                                            };
                                            let r = ui.add(
                                                egui::Slider::new(&mut w.value, w.min..=w.max)
                                                    .step_by(step)
                                                    .text(&w.label),
                                            );
                                            if r.changed() {
                                                rerun = true;
                                            }
                                            if r.drag_stopped() {
                                                released = true;
                                            }
                                        }
                                        "dropdown" => {
                                            let old = w.choice.clone();
                                            let opts = w.options.clone();
                                            if opts.is_empty() {
                                                ui.label(
                                                    RichText::new(format!("{}: no options", w.label))
                                                        .color(muted()),
                                                );
                                            } else {
                                                egui::ComboBox::from_label(&w.label)
                                                    .selected_text(&w.choice)
                                                    .show_ui(ui, |ui| {
                                                        for o in &opts {
                                                            ui.selectable_value(
                                                                &mut w.choice,
                                                                o.clone(),
                                                                o,
                                                            );
                                                        }
                                                    });
                                            }
                                            if w.choice != old {
                                                rerun = true;
                                            }
                                        }
                                        "button" => {
                                            if button(ui, &w.label, Kind::Primary).clicked() {
                                                actions.push((i, Some(wi)));
                                            }
                                        }
                                        _ => {}
                                    }
                                }
                                // Re-run on release, not on every drag frame.
                                let dragging = ui.input(|i| i.pointer.primary_down());
                                if idle && (released || (rerun && !dragging)) {
                                    actions.push((i, None));
                                }
                                let task: Vec<String> = cell
                                    .widgets
                                    .iter()
                                    .map(live_task_code)
                                    .filter(|s| !s.is_empty())
                                    .collect();
                                if !task.is_empty() {
                                    Frame::new()
                                        .fill(blue_bg())
                                        .corner_radius(CornerRadius::same(4))
                                        .inner_margin(Margin::symmetric(8, 5))
                                        .show(ui, |ui| {
                                            ui.set_width(ui.available_width());
                                            ui.label(
                                                RichText::new("LIVE TASK")
                                                    .font(mono(TS_2XS))
                                                    .color(blue_fg()),
                                            );
                                            for line in &task {
                                                ui.label(
                                                    RichText::new(line)
                                                        .font(mono(TS_SM))
                                                        .color(blue_fg()),
                                                );
                                            }
                                        });
                                }
                            }
                            if !cell.output.is_empty() || !cell.error.is_empty() {
                                ui.add_space(6.0);
                                Frame::new()
                                    .fill(warm())
                                    .corner_radius(CornerRadius::same(4))
                                    .inner_margin(Margin::symmetric(8, 5))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        if !cell.output.is_empty() {
                                            ui.label(
                                                RichText::new(cell.output.trim_end())
                                                    .font(mono(TS_SM))
                                                    .color(ink_soft()),
                                            );
                                        }
                                        if !cell.error.is_empty() {
                                            ui.label(
                                                RichText::new(&cell.error)
                                                    .font(mono(TS_SM))
                                                    .color(red_fg()),
                                            );
                                        }
                                    });
                            }
                            if let Some(tex) = &cell.tex {
                                ui.add_space(6.0);
                                let ts = tex.resolution_vec2();
                                let w = ui.available_width().clamp(120.0, 440.0);
                                let h = (ts.y / ts.x.max(1.0) * w).min(320.0);
                                ui.add(egui::Image::new(egui::load::SizedTexture::new(
                                    tex.id(),
                                    vec2(w, h),
                                )));
                            }
                        });
                    ui.add_space(8.0);
                }
            });
        if code_changed {
            self.sync_live_to_tab();
        }
        for (i, b) in actions {
            self.run_live_cell(i, b);
        }
    }

    fn console_pane(&mut self, ui: &mut Ui) {
        card().show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            ui.horizontal(|ui| {
                ui.label(RichText::new("Console").font(heading(TS_LG)).color(ink()));
                ui.add_space(SP4);
                ui.label(
                    RichText::new("one shared Python session")
                        .font(mono(TS_XS))
                        .color(muted()),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if button(ui, "Export", Kind::Ghost)
                        .on_hover_text("Save the console text to a local file")
                        .clicked()
                    {
                        if let Some(path) = rfd::FileDialog::new()
                            .set_directory(&self.workspace)
                            .add_filter("Text", &["txt"])
                            .set_file_name("console.txt")
                            .save_file()
                        {
                            let mut s = String::new();
                            for e in &self.console {
                                s.push_str(&e.text);
                                s.push('\n');
                            }
                            match std::fs::write(&path, s) {
                                Ok(_) => self.notify(format!("Console exported to {}", path.display()), ToastKind::Success),
                                Err(e) => self.notify(format!("Could not export console: {e}"), ToastKind::Danger),
                            }
                        }
                    }
                    ui.add_enabled_ui(!self.console.is_empty(), |ui| {
                        if button(ui, "Clear", Kind::Ghost)
                            .on_hover_text("Clear the console. Undo is available in the toast.")
                            .clicked()
                        {
                            self.clear_console_with_undo();
                        }
                    });
                });
            });
            ui.add_space(SP4);
            let log_h = (ui.available_height() - SP32 - SP8).max(40.0);
            ScrollArea::vertical()
                .id_salt("console_log")
                .max_height(log_h)
                .auto_shrink([false, false])
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    if self.console.is_empty() {
                        ui.add_space(SP8);
                        ui.label(
                            RichText::new("No output yet. Press Run, or type a Python line below.")
                                .font(sans(TS_BASE))
                                .color(muted()),
                        );
                    }
                    for entry in &self.console {
                        if console_line(ui, entry.kind, &entry.text, entry.line).clicked() {
                            if let Some(l) = entry.line {
                                // The jump target lives in the editor, so leave Live view.
                                self.live_mode = false;
                                self.pending_jump = Some(l);
                            }
                        }
                    }
                });
            ui.add_space(SP4);
            let mut submit = false;
            let mut hist = 0i32;
            Frame::new()
                .fill(warm())
                .stroke(Stroke::new(1.0, border()))
                .corner_radius(CornerRadius::same(R_CONTROL))
                .inner_margin(margin(SP12, SP12, SP4, SP4))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(">>").font(mono_medium(TS_BASE)).color(accent_text()));
                        let out = egui::TextEdit::singleline(&mut self.console_input)
                            .id(egui::Id::new("console_input"))
                            .frame(egui::Frame::NONE)
                            .desired_width(f32::INFINITY)
                            .font(mono(TS_BASE))
                            .hint_text(
                                RichText::new("Type a Python line, or pip install <package>")
                                    .color(muted()),
                            )
                            .show(ui);
                        if out.response.has_focus() {
                            if ui.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
                                hist = 1;
                            }
                            if ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
                                hist = -1;
                            }
                        }
                        if out.response.lost_focus()
                            && ui.input(|i| i.key_pressed(egui::Key::Enter))
                        {
                            out.response.request_focus();
                            submit = true;
                        }
                    });
                });
            if hist == 1 && !self.console_history.is_empty() {
                let pos = match self.history_pos {
                    None => self.console_history.len() - 1,
                    Some(0) => 0,
                    Some(p) => p - 1,
                };
                self.history_pos = Some(pos);
                self.console_input = self.console_history[pos].clone();
            } else if hist == -1 {
                if let Some(p) = self.history_pos {
                    if p + 1 < self.console_history.len() {
                        self.history_pos = Some(p + 1);
                        self.console_input = self.console_history[p + 1].clone();
                    } else {
                        self.history_pos = None;
                        self.console_input.clear();
                    }
                }
            }
            if submit {
                self.submit_console();
            }
        });
    }

    fn side_pane(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if toggle(ui, &format!("Variables  {}", self.vars.len()), self.inspector_tab == 0).clicked() {
                self.inspector_tab = 0;
            }
            if toggle(ui, &format!("Packages  {}", self.packages.len()), self.inspector_tab == 1).clicked() {
                self.inspector_tab = 1;
            }
        });
        ui.add_space(SP8);
        // One scroll area for the whole card, so a long package list can never
        // draw over the console below it.
        ScrollArea::vertical()
            .id_salt("side_pane")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                card().show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    match self.inspector_tab {
                        0 => self.vars_card(ui),
                        _ => self.packages_card(ui),
                    }
                });
            });
    }

    fn vars_card(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Session variables").font(sans_medium(TS_SM)).color(muted()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(format!("{} in memory", self.vars.len())).font(mono(TS_XS)).color(muted()));
            });
        });
        ui.add_space(SP8);
        if self.vars.is_empty() {
            section_label(ui, "No variables yet");
            ui.add_space(SP4);
            ui.label(
                RichText::new("Run the current file to fill the session. Variables stay in memory until you restart the kernel.")
                    .font(sans(TS_BASE))
                    .color(muted()),
            );
            ui.add_space(SP12);
            let ready = matches!(self.kernel.as_ref().map(|k| k.state), Some(State::Idle));
            ui.add_enabled_ui(ready, |ui| {
                if button(ui, "Run current file", Kind::Quiet).clicked() {
                    self.run_current();
                }
            });
            return;
        }
        for v in self.vars.clone() {
            let mut table = false;
            let mut plot_clicked = false;
            let mut code_clicked = false;
            let resp = Frame::new()
                .fill(warm())
                .stroke(Stroke::new(1.0, border()))
                .corner_radius(CornerRadius::same(R_CARD))
                .inner_margin(margin(SP12, SP12, SP8, SP8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&v.name).font(mono_medium(TS_BASE)).color(ink()));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            badge(ui, &v.kind, blue_bg(), blue_fg());
                            if link_button(ui, "Code")
                                .on_hover_text("Put an editable assignment in the command window")
                                .clicked()
                            {
                                code_clicked = true;
                            }
                            if !v.columns.is_empty() && link_button(ui, "Table").clicked() {
                                self.table_view = Some(v.name.clone());
                                table = true;
                            }
                            if v.spark.len() >= 2
                                && link_button(ui, "Plot")
                                    .on_hover_text("Plot this variable in the Plot pane")
                                    .clicked()
                            {
                                plot_clicked = true;
                            }
                        });
                    });
                    ui.label(
                        RichText::new(format!("shape {}", v.shape))
                            .font(mono(TS_XS))
                            .color(muted()),
                    );
                    if !v.stats.is_empty() {
                        ui.label(RichText::new(&v.stats).font(mono(TS_XS)).color(ink_soft()));
                    }
                    if v.spark.len() >= 2 {
                        let (rect, _) =
                            ui.allocate_exact_size(vec2(ui.available_width(), SP24), Sense::hover());
                        draw_sparkline(ui, rect, &v.spark);
                    }
                    ui.add(
                        egui::Label::new(RichText::new(&v.preview).font(mono(TS_XS)).color(muted()))
                            .truncate(),
                    );
                })
                .response;
            let clicked = !table
                && !plot_clicked
                && !code_clicked
                && resp
                    .interact(Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .clicked();
            if clicked {
                if let Some(k) = &mut self.kernel {
                    if k.state == State::Idle {
                        k.get_var(&v.name);
                    }
                }
            }
            if plot_clicked {
                if let Some(k) = &mut self.kernel {
                    if k.state == State::Idle {
                        k.plot_var(&v.name);
                    }
                }
            }
            if code_clicked {
                if let Some(k) = &mut self.kernel {
                    if k.state == State::Idle {
                        k.var_code(&v.name);
                    }
                }
            }
            ui.add_space(SP8);
        }
    }

    fn packages_card(&mut self, ui: &mut Ui) {
        let has_venv = self.workspace.join(".venv").is_dir();
        let running = self.kernel.as_ref().map_or(false, |k| k.state == State::Running);
        let busy_venv = self.venv_rx.is_some();
        let ready = matches!(self.kernel.as_ref().map(|k| k.state), Some(State::Idle));

        ui.horizontal(|ui| {
            ui.label(RichText::new("Environment").font(sans_medium(TS_SM)).color(muted()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if has_venv {
                    badge(ui, "workspace venv", green_bg(), green_fg());
                } else {
                    badge(ui, "system Python", yellow_bg(), yellow_fg());
                }
            });
        });
        ui.add_space(SP8);
        match &self.python {
            Some(p) => {
                ui.label(RichText::new(format!("Python {}", p.version)).font(mono_medium(TS_BASE)).color(ink()));
                ui.add(
                    egui::Label::new(RichText::new(&p.program).font(mono(TS_XS)).color(muted())).truncate(),
                );
            }
            None => {
                ui.label(RichText::new("Python not found").font(mono_medium(TS_BASE)).color(red_fg()));
                ui.label(RichText::new("Choose an interpreter below to start the kernel.").font(sans(TS_SM)).color(muted()));
            }
        }
        ui.add_space(SP8);
        if let Some(err) = self.python_error.clone() {
            note_box(ui, &err, red_bg(), red_fg());
            ui.add_space(SP8);
        }
        if let Some(note) = self.venv_note.clone() {
            note_box(ui, &note, warm(), ink_soft());
            ui.add_space(SP8);
        }
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled_ui(!busy_venv && !running && self.python.is_some(), |ui| {
                if button(ui, "Make venv", Kind::Quiet).clicked() {
                    self.start_venv();
                }
            });
            ui.add_enabled_ui(!running, |ui| {
                if button(ui, "Choose Python", Kind::Quiet).clicked() {
                    self.choose_python();
                }
            });
        });
        ui.add_space(SP12);
        rule(ui);
        ui.add_space(SP12);

        ui.horizontal(|ui| {
            ui.label(RichText::new("Installed packages").font(sans_medium(TS_SM)).color(muted()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if link_button(ui, "Refresh").clicked() {
                    if let Some(k) = &mut self.kernel {
                        k.list_packages();
                    }
                }
            });
        });
        ui.add_space(SP8);
        if self.packages.is_empty() {
            ui.label(
                RichText::new("No packages reported yet. Refresh after the kernel is ready, or install one below.")
                    .font(sans(TS_SM))
                    .color(muted()),
            );
        } else {
            ScrollArea::vertical()
                .id_salt("installed_pkgs")
                .max_height(240.0)
                .show(ui, |ui| {
                    for p in self.packages.clone() {
                        Frame::new()
                            .fill(warm())
                            .corner_radius(CornerRadius::same(R_CONTROL))
                            .inner_margin(margin(SP12, SP8, SP4, SP4))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(&p.name).font(mono(TS_SM)).color(ink()));
                                    ui.label(RichText::new(&p.version).font(mono(TS_XS)).color(muted()));
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ready && link_button(ui, "Remove").clicked() {
                                            self.pending_pip = Some(vec!["uninstall".into(), "-y".into(), p.name.clone()]);
                                        }
                                    });
                                });
                            });
                        ui.add_space(SP4);
                    }
                });
        }
        ui.add_space(SP8);
        ui.add_enabled_ui(ready, |ui| {
            if button(ui, "Write lockfile", Kind::Quiet)
                .on_hover_text("Write .numspace/environment.lock with exact versions and checksums")
                .clicked()
            {
                if let Some(k) = &mut self.kernel {
                    k.write_lockfile();
                }
            }
        });
        ui.add_space(SP12);
        rule(ui);
        ui.add_space(SP12);

        section_label(ui, "On-demand library");
        if !has_venv {
            ui.label(RichText::new("Make a workspace venv before installing a package.").font(sans(TS_SM)).color(muted()));
        }
        ui.add_space(SP4);
        let can_install = has_venv && ready && !busy_venv;
        let mut ask_install: Option<(String, String)> = None;
        let input_w = ((ui.available_width() - SP8) / 2.0).max(80.0);
        ui.horizontal(|ui| {
            ui.add_sized(
                vec2(input_w, SP32),
                egui::TextEdit::singleline(&mut self.pkg_name)
                    .hint_text("Package")
                    .font(mono(TS_SM)),
            );
            ui.add_sized(
                vec2(input_w, SP32),
                egui::TextEdit::singleline(&mut self.pkg_version)
                    .hint_text("Version (optional)")
                    .font(mono(TS_SM)),
            );
        });
        ui.add_space(SP4);
        ui.add_enabled_ui(can_install, |ui| {
            if button(ui, "Install package", Kind::Quiet).clicked() {
                ask_install = Some((self.pkg_name.trim().to_owned(), self.pkg_version.trim().to_owned()));
            }
        });
        if let Some((name, version)) = ask_install {
            if name.is_empty() {
                self.venv_note = Some("Type a package name first.".into());
            } else {
                self.pending_pip = Some(vec!["__pkg__".into(), name, version]);
            }
        }
        ui.add_space(SP8);
        ui.label(
            RichText::new("Each install asks first, pins one package, checks SHA-256, caches the wheel, and shows in the Egress Monitor.")
                .font(sans(TS_XS))
                .color(muted()),
        );
        let cache = self.workspace.join(".numspace/wheels");
        if let Ok(rd) = std::fs::read_dir(&cache) {
            let mut files: Vec<String> = rd
                .filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect();
            files.sort();
            if !files.is_empty() {
                ui.add_space(SP8);
                section_label(ui, "Cached wheels");
                for f in files.iter().take(6) {
                    ui.add(egui::Label::new(RichText::new(f).font(mono(TS_XS)).color(ink_soft())).truncate());
                }
            }
        }
        ui.add_space(SP12);
        rule(ui);
        ui.add_space(SP12);
        section_label(ui, "Interpreter path");
        let mut py_path = self.python.as_ref().map(|p| p.program.clone()).unwrap_or_default();
        ui.add_sized(
            vec2(ui.available_width(), SP32),
            egui::TextEdit::singleline(&mut py_path).font(mono(TS_SM)),
        );
        ui.add_space(SP4);
        ui.horizontal_wrapped(|ui| {
            if button(ui, "Use interpreter", Kind::Quiet).clicked() {
                let dir = self.workspace.join(".numspace");
                let _ = std::fs::create_dir_all(&dir);
                let _ = std::fs::write(dir.join("python.txt"), &py_path);
                if let Some(spec) = probe(&py_path) {
                    self.python = Some(spec);
                    self.python_error = None;
                    self.start_kernel();
                } else {
                    self.python_error = Some("That path is not a working Python. Pick the python executable.".into());
                }
            }
            if link_button(ui, "Download Python").clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab("https://www.python.org/downloads/"));
            }
        });
    }

    fn plot_pane(&mut self, ui: &mut Ui) {
        let meta = self
            .plot_path
            .as_deref()
            .map(|p| file_name(Path::new(p)))
            .unwrap_or_else(|| "no figure".into());
        card().show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            ui.horizontal(|ui| {
                ui.label(RichText::new("Plot").font(heading(TS_LG)).color(ink()));
                ui.add_space(SP4);
                ui.label(RichText::new(meta).font(mono(TS_XS)).color(muted()));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if self.plot_tex.is_some()
                        && button(ui, "Reset view", Kind::Quiet)
                            .on_hover_text("Double-click the plot to reset zoom and pan")
                            .clicked()
                    {
                        if let (Some(xl), Some(yl)) = (self.plot_xlim0, self.plot_ylim0) {
                            if let Some(k) = &mut self.kernel {
                                if k.state == State::Idle {
                                    k.zoom(xl, yl);
                                }
                            }
                        }
                    }
                });
            });
            ui.add_space(SP8);
            let avail = ui.available_size();
            let (rect, resp) = ui.allocate_exact_size(avail, Sense::click_and_drag());
            let p = ui.painter_at(rect);
            p.rect(
                rect,
                CornerRadius::same(R_CARD),
                warm(),
                Stroke::new(1.0, border()),
                egui::StrokeKind::Inside,
            );
            let tex = self.plot_tex.as_ref().map(|t| t.id());
            if let Some(tex) = tex {
                if resp.dragged() {
                    self.target_pan += resp.drag_delta();
                }
                if resp.hovered() {
                    let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
                    let mut factor = 1.0f32;
                    if scroll != 0.0 {
                        factor *= (scroll * 0.0015).exp();
                    }
                    if pinch != 1.0 {
                        factor *= pinch;
                    }
                    if (factor - 1.0).abs() > 1e-4 {
                        if let (Some(xl), Some(yl)) = (self.plot_xlim, self.plot_ylim) {
                            if let Some(k) = &self.kernel {
                                if k.state == State::Idle {
                                    let xr = xl[1] - xl[0];
                                    let yr = yl[1] - yl[0];
                                    let xc = (xl[0] + xl[1]) * 0.5;
                                    let yc = (yl[0] + yl[1]) * 0.5;
                                    let nz = (xr / factor as f64).max(1e-9);
                                    let nw = (yr / factor as f64).max(1e-9);
                                    let nx = [xc - nz * 0.5, xc + nz * 0.5];
                                    let ny = [yc - nw * 0.5, yc + nw * 0.5];
                                    self.pending_zoom = Some((nx, ny));
                                    ui.ctx().request_repaint();
                                }
                            }
                        }
                    }
                }
                if resp.double_clicked() {
                    if let (Some(xl), Some(yl)) = (self.plot_xlim0, self.plot_ylim0) {
                        if let Some(k) = &mut self.kernel {
                            if k.state == State::Idle {
                                k.zoom(xl, yl);
                            }
                        }
                    } else {
                        self.target_pan = Vec2::ZERO;
                    }
                }
                let k = 0.25;
                self.pan += (self.target_pan - self.pan) * k;
                let moving = (self.target_pan - self.pan).length() > 0.1;
                let fit = rect.size() - vec2(32.0, 32.0);
                let fit_scale = (fit.x / self.plot_size.x)
                    .min(fit.y / self.plot_size.y)
                    .max(0.01);
                let dest = Rect::from_center_size(
                    rect.center() + self.pan,
                    self.plot_size * fit_scale,
                );
                p.image(
                    tex,
                    dest,
                    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                    palette().image_tint,
                );
                if moving {
                    ui.ctx().request_repaint();
                }
            } else {
                let c = rect.center();
                p.text(
                    c + vec2(0.0, -SP24),
                    Align2::CENTER_CENTER,
                    "No figure yet",
                    heading(TS_LG),
                    ink(),
                );
                p.text(
                    c + vec2(0.0, SP4),
                    Align2::CENTER_CENTER,
                    "Run a file that calls plot(...) to draw here.",
                    sans(TS_BASE),
                    muted(),
                );
                p.text(
                    c + vec2(0.0, SP24),
                    Align2::CENTER_CENTER,
                    "Drag to pan  ·  Scroll to zoom",
                    mono(TS_XS),
                    muted(),
                );
                p.text(
                    c + vec2(0.0, SP48),
                    Align2::CENTER_CENTER,
                    "Double-click to reset",
                    mono(TS_XS),
                    muted(),
                );
            }
        });
    }

    fn builder_dialog(&mut self, ctx: &egui::Context) {
        let mut close = false;
        let mut run_app = false;
        let mut save_nsapp = false;
        let mut open_nsapp = false;
        let mut save_py = false;
        let mut export_dir = false;
        let mut export_inst = false;
        let mut add_kind: Option<&'static str> = None;
        let mut remove_sel = false;
        let size = dialog_size(ctx.content_rect().size(), 980.0, 760.0);
        egui::Window::new("app_builder")
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .title_bar(false)
            .resizable(true)
            .collapsible(false)
            .fixed_size(size)
            .frame(modal_frame())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("App Builder").font(heading(TS_LG)).color(ink()));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if button(ui, "Close", Kind::Quiet).clicked() {
                            close = true;
                        }
                    });
                });
                ui.label(
                    RichText::new("Drag widgets on the canvas. Generated Python updates as you tune values. No login, no cloud; export for USB or Git.")
                        .font(sans(TS_SM))
                        .color(muted()),
                );
                ui.add_space(8.0);
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(104.0);
                        ui.label(RichText::new("PALETTE").font(mono(TS_2XS)).color(muted()));
                        for k in ["Slider", "Dropdown", "Button", "Plot", "Text"] {
                            if button(ui, k, Kind::Quiet)
                                .on_hover_text(format!("Add a {k} widget"))
                                .clicked()
                            {
                                add_kind = Some(k);
                            }
                        }
                    });
                    ui.vertical(|ui| {
                        let canvas_size =
                            vec2(((size.x - 48.0) - 104.0 - 220.0 - SP24).clamp(240.0, 500.0), 300.0);
                        let (canvas_rect, _) = ui.allocate_exact_size(canvas_size, Sense::click());
                        let p = ui.painter_at(canvas_rect);
                        p.rect_filled(canvas_rect, CornerRadius::same(8), canvas());
                        p.rect_stroke(
                            canvas_rect,
                            CornerRadius::same(8),
                            Stroke::new(1.0, border()),
                            StrokeKind::Inside,
                        );
                        let mut clicked_idx = None;
                        for (i, w) in self.design.widgets.iter_mut().enumerate() {
                            let pos = canvas_rect.min
                                + vec2(
                                    w.x.clamp(0.0, canvas_size.x - 160.0),
                                    w.y.clamp(0.0, canvas_size.y - 40.0),
                                );
                            let rect = Rect::from_min_size(pos, vec2(160.0, 40.0));
                            let id = ui.make_persistent_id(("nsapp_widget", i));
                            let resp = ui.interact(rect, id, Sense::click_and_drag());
                            if resp.dragged() {
                                let d = resp.drag_delta();
                                w.x = (w.x + d.x).clamp(0.0, canvas_size.x - 160.0);
                                w.y = (w.y + d.y).clamp(0.0, canvas_size.y - 40.0);
                            }
                            if resp.clicked() {
                                clicked_idx = Some(i);
                            }
                            let selected = self.builder_sel == Some(i);
                            p.rect_filled(
                                rect,
                                CornerRadius::same(6),
                                if selected { blue_bg() } else { surface() },
                            );
                            p.rect_stroke(
                                rect,
                                CornerRadius::same(6),
                                Stroke::new(
                                    if selected { 2.0 } else { 1.0 },
                                    if selected { accent() } else { border() },
                                ),
                                StrokeKind::Inside,
                            );
                            p.text(
                                rect.min + vec2(8.0, 6.0),
                                Align2::LEFT_TOP,
                                w.kind.to_uppercase(),
                                mono(TS_2XS),
                                muted(),
                            );
                            let label = if w.label.is_empty() { w.name.clone() } else { w.label.clone() };
                            p.text(
                                rect.min + vec2(8.0, 20.0),
                                Align2::LEFT_TOP,
                                label,
                                sans(TS_SM),
                                ink(),
                            );
                        }
                        if let Some(i) = clicked_idx {
                            self.builder_sel = Some(i);
                        }
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new("GENERATED PYTHON (LIVE TASK)")
                                .font(mono(TS_2XS))
                                .color(muted()),
                        );
                        let py = design_to_py(&self.design);
                        let max_w = ui.available_width().max(300.0);
                        Frame::new()
                            .fill(warm())
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::same(8))
                            .show(ui, |ui| {
                                ui.set_width(max_w);
                                ScrollArea::both().max_height(110.0).show(ui, |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(py)
                                                .font(mono(TS_XS))
                                                .color(ink_soft()),
                                        )
                                        .selectable(true),
                                    );
                                });
                            });
                    });
                    ui.vertical(|ui| {
                        ui.set_width(220.0);
                        ui.label(RichText::new("PROPERTIES").font(mono(TS_2XS)).color(muted()));
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("app name").color(muted()));
                            ui.add(
                                egui::TextEdit::singleline(&mut self.design.name)
                                    .desired_width(120.0),
                            );
                        });
                        if let Some(i) = self.builder_sel {
                            if let Some(w) = self.design.widgets.get_mut(i) {
                                ui.label(
                                    RichText::new(format!("{} widget", w.kind))
                                        .font(mono(TS_XS))
                                        .color(blue_fg()),
                                );
                                ui.horizontal(|ui| {
                                    ui.label("name");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut w.name)
                                            .desired_width(130.0),
                                    );
                                });
                                ui.horizontal(|ui| {
                                    ui.label("label");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut w.label)
                                            .desired_width(130.0),
                                    );
                                });
                                if w.kind == "slider" {
                                    ui.horizontal(|ui| {
                                        ui.label("min");
                                        ui.add(egui::DragValue::new(&mut w.min).speed(0.1));
                                        ui.label("max");
                                        ui.add(egui::DragValue::new(&mut w.max).speed(0.1));
                                    });
                                    ui.horizontal(|ui| {
                                        ui.label("step");
                                        ui.add(egui::DragValue::new(&mut w.step).speed(0.01));
                                        ui.label("value");
                                        ui.add(egui::DragValue::new(&mut w.value).speed(0.1));
                                    });
                                }
                                if w.kind == "dropdown" {
                                    ui.label(
                                        RichText::new("options (comma separated)")
                                            .font(sans(TS_XS))
                                            .color(muted()),
                                    );
                                    ui.add(
                                        egui::TextEdit::singleline(&mut w.options)
                                            .desired_width(190.0),
                                    );
                                }
                                ui.label(
                                    RichText::new("callback (Python code)")
                                        .font(sans(TS_XS))
                                        .color(muted()),
                                );
                                ui.add(
                                    egui::TextEdit::multiline(&mut w.callback)
                                        .code_editor()
                                        .desired_rows(4)
                                        .desired_width(190.0),
                                );
                                if button(ui, "Remove widget", Kind::Quiet).clicked() {
                                    remove_sel = true;
                                }
                            }
                        } else {
                            ui.label(
                                RichText::new("Select a widget on the canvas to edit its properties.")
                                    .font(sans(TS_SM))
                                    .color(muted()),
                            );
                        }
                    });
                });
                ui.add_space(8.0);
                if let Some(kind) = add_kind {
                    let n = next_widget_n(&self.design.widgets, kind);
                    self.design.widgets.push(new_design_widget(kind, n));
                    self.builder_sel = Some(self.design.widgets.len() - 1);
                }
                if remove_sel {
                    if let Some(i) = self.builder_sel.take() {
                        if i < self.design.widgets.len() {
                            self.design.widgets.remove(i);
                        }
                    }
                }
                ui.horizontal_wrapped(|ui| {
                    let idle = matches!(self.kernel.as_ref().map(|k| k.state), Some(State::Idle));
                    ui.add_enabled_ui(idle, |ui| {
                        if button(ui, "Run app", Kind::Primary)
                            .on_hover_text("Run the generated Python on the local kernel")
                            .clicked()
                        {
                            run_app = true;
                        }
                    });
                    if button(ui, "Save .nsapp", Kind::Quiet)
                        .on_hover_text("Save the design as plain-text JSON")
                        .clicked()
                    {
                        save_nsapp = true;
                    }
                    if button(ui, "Open .nsapp", Kind::Quiet).clicked() {
                        open_nsapp = true;
                    }
                    if button(ui, "Save .py", Kind::Quiet)
                        .on_hover_text("Save the generated plain Python script")
                        .clicked()
                    {
                        save_py = true;
                    }
                    if button(ui, "Export folder", Kind::Quiet)
                        .on_hover_text("Local-only share: app.nsapp, app.py and README in a folder")
                        .clicked()
                    {
                        export_dir = true;
                    }
                    if button(ui, "Export .nsappinstall", Kind::Quiet)
                        .on_hover_text("Local-only share: one plain-text install file for USB or Git")
                        .clicked()
                    {
                        export_inst = true;
                    }
                });
                if let Some(note) = &self.builder_note {
                    ui.add_space(4.0);
                    note_box(ui, note, warm(), ink_soft());
                }
            });
        if close {
            self.builder_open = false;
        }
        if run_app {
            let py = design_to_py(&self.design);
            let dir = self.workspace.join(".numspace");
            let _ = std::fs::create_dir_all(&dir);
            let path = dir.join("last_app.py");
            match std::fs::write(&path, &py) {
                Ok(_) => {
                    self.push_console(ConsoleKind::Rule, format!("run app {}", self.design.name));
                    if let Some(k) = &mut self.kernel {
                        k.run_file(&path);
                    }
                    self.builder_note = Some("Ran the app on the local kernel.".into());
                }
                Err(e) => self.builder_note = Some(format!("Could not write app: {e}")),
            }
        }
        if save_nsapp {
            let name = safe_name(&self.design.name, "app");
            if let Some(path) = rfd::FileDialog::new()
                .set_directory(&self.workspace)
                .add_filter("NumSpace app", &["nsapp"])
                .set_file_name(format!("{name}.nsapp"))
                .save_file()
            {
                let path = if path.extension().is_none() {
                    path.with_extension("nsapp")
                } else {
                    path
                };
                let text = serde_json::to_string_pretty(&self.design).unwrap_or_default();
                match std::fs::write(&path, text) {
                    Ok(_) => self.builder_note = Some(format!("Saved {}", path.display())),
                    Err(e) => self.builder_note = Some(format!("Could not save: {e}")),
                }
            }
        }
        if open_nsapp {
            if let Some(path) = rfd::FileDialog::new()
                .set_directory(&self.workspace)
                .add_filter("NumSpace app", &["nsapp"])
                .pick_file()
            {
                let design = std::fs::read_to_string(&path)
                    .ok()
                    .and_then(|s| serde_json::from_str::<AppDesign>(&s).ok());
                match design {
                    Some(d) => {
                        self.design = d;
                        self.builder_sel = None;
                        self.builder_note = Some(format!("Opened {}", path.display()));
                    }
                    None => self.builder_note = Some("Could not read that .nsapp file.".into()),
                }
            }
        }
        if save_py {
            let name = safe_name(&self.design.name, "app");
            if let Some(path) = rfd::FileDialog::new()
                .set_directory(&self.workspace)
                .add_filter("Python", &["py"])
                .set_file_name(format!("{name}.py"))
                .save_file()
            {
                let path = if path.extension().is_none() {
                    path.with_extension("py")
                } else {
                    path
                };
                let py = design_to_py(&self.design);
                match std::fs::write(&path, py) {
                    Ok(_) => self.builder_note = Some(format!("Saved {}", path.display())),
                    Err(e) => self.builder_note = Some(format!("Could not save: {e}")),
                }
            }
        }
        let nsapp = serde_json::to_string_pretty(&self.design).unwrap_or_default();
        let py = design_to_py(&self.design);
        let readme = export_readme(&self.design);
        if export_dir {
            let name = safe_name(&self.design.name, "app");
            if let Some(folder) = rfd::FileDialog::new()
                .set_directory(&self.workspace)
                .pick_folder()
            {
                let dest = folder.join(&name);
                let res = (|| -> std::io::Result<()> {
                    std::fs::create_dir_all(&dest)?;
                    std::fs::write(dest.join("app.nsapp"), &nsapp)?;
                    std::fs::write(dest.join("app.py"), &py)?;
                    std::fs::write(dest.join("README.txt"), &readme)?;
                    Ok(())
                })();
                match res {
                    Ok(_) => self.builder_note = Some(format!("Exported app folder {}", dest.display())),
                    Err(e) => self.builder_note = Some(format!("Could not export: {e}")),
                }
            }
        }
        if export_inst {
            let name = safe_name(&self.design.name, "app");
            if let Some(path) = rfd::FileDialog::new()
                .set_directory(&self.workspace)
                .add_filter("NumSpace app install", &["nsappinstall"])
                .set_file_name(format!("{name}.nsappinstall"))
                .save_file()
            {
                let path = if path.extension().is_none() {
                    path.with_extension("nsappinstall")
                } else {
                    path
                };
                let pkg = serde_json::json!({
                    "format": "nsappinstall",
                    "version": 1,
                    "name": self.design.name,
                    "files": {"app.nsapp": nsapp, "app.py": py, "README.txt": readme}
                });
                let text = serde_json::to_string_pretty(&pkg).unwrap_or_default();
                match std::fs::write(&path, text) {
                    Ok(_) => self.builder_note = Some(format!("Exported {} (plain text, local only)", path.display())),
                    Err(e) => self.builder_note = Some(format!("Could not export: {e}")),
                }
            }
        }
    }

    fn toast_overlay(&mut self, ctx: &egui::Context) {
        let Some(t) = self.toast.clone() else { return };
        if Instant::now() >= t.expires_at {
            self.toast = None;
            return;
        }
        let mut dismiss = false;
        let mut undo = false;
        egui::Area::new(egui::Id::new("toast"))
            .anchor(Align2::CENTER_BOTTOM, [0.0, -SP64])
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                Frame::new()
                    .fill(raised())
                    .stroke(Stroke::new(1.0, border_strong()))
                    .corner_radius(CornerRadius::same(R_CONTROL))
                    .inner_margin(margin(SP16, SP12, SP8, SP8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = SP8;
                            let (bg, fg, word) = match t.kind {
                                ToastKind::Success => (green_bg(), green_fg(), "OK"),
                                ToastKind::Info => (well(), ink_soft(), "INFO"),
                                ToastKind::Danger => (red_bg(), red_fg(), "ERROR"),
                            };
                            badge(ui, word, bg, fg);
                            ui.label(RichText::new(&t.text).font(sans(TS_SM)).color(ink()));
                            if t.undo_console.is_some() {
                                if link_button(ui, "Undo").clicked() {
                                    undo = true;
                                }
                            }
                            if button(ui, "Dismiss", Kind::Ghost).clicked() {
                                dismiss = true;
                            }
                        });
                    });
            });
        if undo {
            if let Some(t) = self.toast.take() {
                if let Some(entries) = t.undo_console {
                    self.console = entries;
                    self.notify("Console restored", ToastKind::Success);
                }
            }
        } else if dismiss {
            self.toast = None;
        }
    }

    fn palette_items(&self) -> Vec<PaletteItem> {
        let mut items = vec![
            PaletteItem { group: "Run", label: "Run file".into(), hint: "Run the active file in the kernel".into(), shortcut: "F5", action: PaletteAction::Run },
            PaletteItem { group: "Run", label: "Run selection".into(), hint: "Run the selected lines".into(), shortcut: "", action: PaletteAction::RunSelection },
            PaletteItem { group: "Run", label: "Run line at cursor".into(), hint: "Run the line under the caret".into(), shortcut: "", action: PaletteAction::RunLine },
            PaletteItem { group: "Run", label: "Stop and restart kernel".into(), hint: "Interrupt the running cell and restart".into(), shortcut: "Shift+F5", action: PaletteAction::Stop },
            PaletteItem { group: "Run", label: "Restart kernel".into(), hint: "Clear all variables in the live session".into(), shortcut: "", action: PaletteAction::Restart },
            PaletteItem { group: "File", label: "Save".into(), hint: "Write the active file to disk".into(), shortcut: "Ctrl+S", action: PaletteAction::Save },
            PaletteItem { group: "File", label: "New file".into(), hint: "Open an empty editor tab".into(), shortcut: "Ctrl+N", action: PaletteAction::NewTab },
            PaletteItem { group: "File", label: "Write environment lockfile".into(), hint: "Record installed package versions".into(), shortcut: "", action: PaletteAction::WriteLockfile },
            PaletteItem { group: "Edit", label: "Find and replace".into(), hint: "Search inside the active file".into(), shortcut: "Ctrl+F", action: PaletteAction::Find },
            PaletteItem { group: "Edit", label: "Clear console".into(), hint: "Clear output. Undo is available in the toast".into(), shortcut: "", action: PaletteAction::ClearConsole },
            PaletteItem { group: "Edit", label: "Focus console input".into(), hint: "Move the caret to the Command Window prompt".into(), shortcut: "", action: PaletteAction::FocusConsole },
            PaletteItem { group: "View", label: "Toggle theme".into(), hint: if is_light() { "Switch to the dark theme" } else { "Switch to the light theme" }.into(), shortcut: "", action: PaletteAction::ToggleTheme },
            PaletteItem { group: "View", label: "Live notebook".into(), hint: "Show the workspace as live cells".into(), shortcut: "", action: PaletteAction::ToggleLive },
            PaletteItem { group: "View", label: "App Builder".into(), hint: "Design a small app from widgets".into(), shortcut: "", action: PaletteAction::Builder },
            PaletteItem { group: "View", label: "Toolboxes".into(), hint: "Install Python packages for toolbox functions".into(), shortcut: "", action: PaletteAction::Toolboxes },
            PaletteItem { group: "View", label: "Function reference".into(), hint: "Look up helper signatures and examples".into(), shortcut: "", action: PaletteAction::Reference },
            PaletteItem { group: "View", label: "Egress Monitor".into(), hint: "Review package hosts and network attempts".into(), shortcut: "", action: PaletteAction::Egress },
        ];
        for (name, hint) in HELPER_CATALOG {
            items.push(PaletteItem {
                group: "Helpers",
                label: (*name).to_owned(),
                hint: (*hint).to_owned(),
                shortcut: "",
                action: PaletteAction::Helper((*name).to_owned()),
            });
        }
        for f in &self.workspace_files {
            items.push(PaletteItem {
                group: "Files",
                label: f.label.clone(),
                hint: f.rel.clone(),
                shortcut: "",
                action: PaletteAction::OpenFile(f.path.clone()),
            });
        }
        items
    }

    fn run_palette_action(&mut self, action: PaletteAction, ctx: &egui::Context) {
        self.show_palette = false;
        match action {
            PaletteAction::Run => self.run_current(),
            PaletteAction::Save => self.save_current(),
            PaletteAction::RunSelection => self.run_selection(),
            PaletteAction::RunLine => self.run_line_at_cursor(),
            PaletteAction::Stop => self.stop_current(),
            PaletteAction::Restart => self.ask_restart("Restart clears all variables in the live session."),
            PaletteAction::ToggleTheme => self.set_light(!is_light(), ctx),
            PaletteAction::ToggleLive => {
                self.live_mode = !self.live_mode;
                if self.live_mode {
                    self.request_doc();
                }
            }
            PaletteAction::Builder => self.builder_open = true,
            PaletteAction::Toolboxes => {
                self.show_toolboxes = true;
                self.toolbox_loading = true;
                self.request_toolboxes();
            }
            PaletteAction::Reference => {
                self.show_ref = true;
                self.ref_loading = true;
                self.request_reference();
            }
            PaletteAction::Egress => self.open_egress(),
            PaletteAction::FocusConsole => {
                ctx.memory_mut(|m| m.request_focus(egui::Id::new("console_input")));
            }
            PaletteAction::ClearConsole => self.clear_console_with_undo(),
            PaletteAction::Find => self.open_find(),
            PaletteAction::NewTab => self.new_tab(),
            PaletteAction::WriteLockfile => {
                if let Some(k) = &mut self.kernel {
                    k.write_lockfile();
                }
            }
            PaletteAction::OpenFile(path) => self.open_workspace_file(path),
            PaletteAction::Helper(name) => {
                self.console_input = name;
                ctx.memory_mut(|m| m.request_focus(egui::Id::new("console_input")));
            }
        }
    }

    fn palette_dialog(&mut self, ctx: &egui::Context) {
        if !self.show_palette {
            return;
        }
        let items = self.palette_items();
        let q = self.palette_query.trim().to_lowercase();
        let filtered: Vec<PaletteItem> = items
            .into_iter()
            .filter(|it| {
                q.is_empty()
                    || it.label.to_lowercase().contains(&q)
                    || it.hint.to_lowercase().contains(&q)
                    || it.group.to_lowercase().contains(&q)
            })
            .collect();
        if self.palette_last_query != q {
            self.palette_last_query = q.clone();
            self.palette_index = 0;
        }
        if self.palette_index >= filtered.len() {
            self.palette_index = filtered.len().saturating_sub(1);
        }
        let mut chosen: Option<PaletteAction> = None;
        let (down, up, enter) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::ArrowDown),
                i.key_pressed(egui::Key::ArrowUp),
                i.key_pressed(egui::Key::Enter),
            )
        });
        if down && !filtered.is_empty() {
            self.palette_index = (self.palette_index + 1) % filtered.len();
        }
        if up && !filtered.is_empty() {
            self.palette_index = if self.palette_index == 0 {
                filtered.len() - 1
            } else {
                self.palette_index - 1
            };
        }
        if enter && !filtered.is_empty() {
            chosen = Some(filtered[self.palette_index].action.clone());
        }
        let input_id = egui::Id::new("palette_input");
        egui::Window::new("command_palette")
            .anchor(Align2::CENTER_TOP, [0.0, SP64])
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .fixed_size(dialog_size(ctx.content_rect().size(), 680.0, 600.0))
            .frame(modal_frame())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Command palette").font(mono_strong(TS_SM)).color(ink()));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        kbd(ui, "Esc");
                    });
                });
                ui.add_space(SP8);
                input_frame(ui, |ui| {
                    let edit = ui.add(
                        egui::TextEdit::singleline(&mut self.palette_query)
                            .id(input_id)
                            .frame(egui::Frame::NONE)
                            .hint_text(RichText::new("Search files, helpers and actions").color(muted()))
                            .font(sans(TS_BASE))
                            .desired_width(f32::INFINITY),
                    );
                    if self.palette_focus {
                        edit.request_focus();
                        self.palette_focus = false;
                    }
                });
                ui.add_space(SP8);
                if filtered.is_empty() {
                    note_box(ui, &format!("No command matches \"{}\".", self.palette_query.trim()), well(), ink_soft());
                } else {
                    let mut last_group = "";
                    ScrollArea::vertical()
                        .id_salt("palette_list")
                        .max_height(400.0)
                        .show(ui, |ui| {
                            for (i, it) in filtered.iter().enumerate() {
                                if it.group != last_group {
                                    last_group = it.group;
                                    ui.add_space(SP8);
                                    section_label(ui, it.group);
                                    ui.add_space(SP4);
                                }
                                if palette_row(ui, &it.label, &it.hint, it.shortcut, i == self.palette_index).clicked() {
                                    chosen = Some(it.action.clone());
                                }
                            }
                        });
                }
                ui.add_space(SP8);
                rule(ui);
                ui.add_space(SP4);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = SP4;
                    kbd(ui, "Up");
                    kbd(ui, "Down");
                    ui.label(RichText::new("move").font(sans(TS_SM)).color(muted()));
                    ui.add_space(SP8);
                    kbd(ui, "Enter");
                    ui.label(RichText::new("run").font(sans(TS_SM)).color(muted()));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(format!("{} results", filtered.len())).font(mono(TS_XS)).color(muted()));
                    });
                });
            });
        if let Some(action) = chosen {
            self.run_palette_action(action, ctx);
        }
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        self.palette_dialog(ctx);
        if self.show_palette {
            return;
        }
        if let Some(args) = self.pending_pip.clone() {
            let is_pkg = args.first().map(|s| s == "__pkg__").unwrap_or(false);
            let shown = if is_pkg {
                let name = args.get(1).map(|s| s.as_str()).unwrap_or("");
                let ver = args.get(2).map(|s| s.as_str()).unwrap_or("");
                if ver.is_empty() {
                    format!("install {name} (latest pinned, SHA-256 checked)")
                } else {
                    format!("install {name}=={ver} (pinned, SHA-256 checked)")
                }
            } else {
                format!("pip {}", args.join(" "))
            };
            let mut decision: Option<bool> = None;
            egui::Modal::new(egui::Id::new("pip_confirm"))
                .frame(modal_frame())
                .show(ctx, |ui| {
                    ui.set_max_width(440f32);
                    let title = if is_pkg { "Install package?" } else { "Install with pip?" };
                    ui.label(RichText::new(title).font(heading(TS_LG)).color(ink()));
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("pip uses the network to download packages. NumSpace sends no telemetry.")
                            .font(sans(TS_BASE))
                            .color(ink_soft()),
                    );
                    ui.add_space(10.0);
                    ui.label(RichText::new(&shown).font(mono(TS_SM)).color(blue_fg()));
                    ui.add_space(20.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if button(ui, "Install", Kind::Primary).clicked() {
                            decision = Some(true);
                        }
                        ui.add_space(8.0);
                        if button(ui, "Cancel", Kind::Quiet).clicked() {
                            decision = Some(false);
                        }
                    });
                });
            if let Some(ok) = decision {
                self.pending_pip = None;
                if ok {
                    self.push_console(ConsoleKind::Echo, format!(">>> {shown}"));
                    if let Some(k) = &mut self.kernel {
                        if is_pkg {
                            let name = args.get(1).cloned().unwrap_or_default();
                            let ver = args.get(2).cloned().unwrap_or_default();
                            k.install_pkg(&name, &ver);
                        } else {
                            k.pip(&args);
                        }
                    }
                }
            }
        }

        if let Some(reason) = self.restart_ask.clone() {
            let mut decision: Option<bool> = None;
            egui::Modal::new(egui::Id::new("restart_confirm"))
                .frame(modal_frame())
                .show(ctx, |ui| {
                    ui.set_max_width(440f32);
                    ui.label(RichText::new("Restart kernel?").font(heading(TS_LG)).color(ink()));
                    ui.add_space(8.0);
                    ui.label(RichText::new(&reason).font(sans(TS_BASE)).color(ink_soft()));
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("All variables in the live session will be cleared. Files on disk stay as they are.")
                            .font(sans(TS_SM))
                            .color(muted()),
                    );
                    ui.add_space(20.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if button(ui, "Restart", Kind::Primary).clicked() {
                            decision = Some(true);
                        }
                        ui.add_space(8.0);
                        if button(ui, "Cancel", Kind::Quiet).clicked() {
                            decision = Some(false);
                        }
                    });
                });
            if let Some(ok) = decision {
                self.restart_ask = None;
                if ok {
                    self.restart_kernel(ctx, "Kernel restarted. Variables are cleared.");
                }
            }
        }

        if self.show_completion && !self.completions.is_empty() {
            let mut close = false;
            let mut insert: Option<String> = None;
            let (down, up, enter) = ctx.input(|i| {
                (
                    i.key_pressed(egui::Key::ArrowDown),
                    i.key_pressed(egui::Key::ArrowUp),
                    i.key_pressed(egui::Key::Enter),
                )
            });
            let n = self.completions.len();
            if n > 0 {
                if down {
                    self.completion_index = (self.completion_index + 1) % n;
                }
                if up {
                    self.completion_index = if self.completion_index == 0 {
                        n - 1
                    } else {
                        self.completion_index - 1
                    };
                }
                if enter {
                    insert = Some(self.completions[self.completion_index].name.clone());
                    close = true;
                }
            }
            let at = self.completion_pos.unwrap_or(pos2(200.0, 200.0));
            egui::Window::new("completions")
                .anchor(Align2::LEFT_TOP, [at.x, at.y])
                .title_bar(false)
                .resizable(false)
                .collapsible(false)
                .frame(modal_frame())
                .show(ctx, |ui| {
                    if !self.completion_sig.is_empty() {
                        ui.label(RichText::new(&self.completion_sig).font(mono(TS_XS)).color(blue_fg()));
                        ui.separator();
                    }
                    ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                        for (ci, c) in self.completions.iter().enumerate() {
                            let label = if c.detail.is_empty() {
                                c.name.clone()
                            } else {
                                format!("{}  {}", c.name, c.detail)
                            };
                            if ui
                                .selectable_label(ci == self.completion_index, &label)
                                .clicked()
                            {
                                insert = Some(c.name.clone());
                                close = true;
                            }
                        }
                    });
                    if ui.button("Close").clicked() {
                        close = true;
                    }
                });
            if let Some(name) = insert {
                // insert at cursor
                let code = &mut self.tabs[self.active].code;
                let chars: Vec<char> = code.chars().collect();
                let cursor = self.caret.min(chars.len());
                let mut start = cursor;
                while start > 0 {
                    let ch = chars[start - 1];
                    if ch.is_alphanumeric() || ch == '_' {
                        start -= 1;
                    } else {
                        break;
                    }
                }
                let mut s: String = chars[..start].iter().collect();
                s.push_str(&name);
                s.push_str(&chars[cursor..].iter().collect::<String>());
                self.tabs[self.active].code = s;
                self.tabs[self.active].dirty = true;
            }
            if close {
                self.show_completion = false;
            }
        }

        if let Some(mut ed) = self.var_editor.take() {
            let mut apply = false;
            let mut close = false;
            let title = if ed.shape.is_empty() {
                format!("{}  scalar  {}", ed.name, ed.kind)
            } else {
                let shape: Vec<String> = ed.shape.iter().map(|n| n.to_string()).collect();
                format!("{}  {}  {}", ed.name, shape.join("x"), ed.kind)
            };
            egui::Modal::new(egui::Id::new("var_editor"))
                .frame(modal_frame())
                .show(ctx, |ui| {
                    ui.set_max_width(640f32);
                    ui.label(RichText::new(&ed.name).font(heading(TS_LG)).color(ink()));
                    ui.label(RichText::new(&title).font(mono(TS_XS)).color(muted()));
                    ui.add_space(8.0);
                    if ed.editable {
                        ScrollArea::both().max_height(400.0).show(ui, |ui| {
                            egui::Grid::new("var_grid").striped(true).show(ui, |ui| {
                                for row in ed.rows.iter_mut() {
                                    for cell in row.iter_mut() {
                                        ui.add(
                                            egui::TextEdit::singleline(cell)
                                                .desired_width(84.0)
                                                .font(mono(TS_SM)),
                                        );
                                    }
                                    ui.end_row();
                                }
                            });
                        });
                        if let Some(err) = &ed.error {
                            ui.add_space(6.0);
                            note_box(ui, err, red_bg(), red_fg());
                        }
                        ui.add_space(12.0);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if button(ui, "Apply", Kind::Primary).clicked() {
                                apply = true;
                            }
                            ui.add_space(8.0);
                            if button(ui, "Cancel", Kind::Quiet).clicked() {
                                close = true;
                            }
                        });
                    } else {
                        let msg = if ed.truncated {
                            "More than 10,000 values. This array opens read-only."
                        } else {
                            "This type opens read-only."
                        };
                        note_box(ui, msg, warm(), ink_soft());
                        ui.add_space(8.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(&ed.preview).font(mono(TS_SM)).color(ink_soft()),
                            )
                            .wrap(),
                        );
                        ui.add_space(12.0);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if button(ui, "Close", Kind::Quiet).clicked() {
                                close = true;
                            }
                        });
                    }
                });
            if apply {
                let mut values: Vec<Vec<f64>> = Vec::new();
                let mut ok = true;
                for row in &ed.rows {
                    let mut r = Vec::new();
                    for cell in row {
                        match cell.trim().parse::<f64>() {
                            Ok(v) => r.push(v),
                            Err(_) => ok = false,
                        }
                    }
                    values.push(r);
                }
                if !ok {
                    ed.error = Some("All cells must be numbers.".into());
                    self.var_editor = Some(ed);
                } else {
                    match self.kernel.as_ref().map(|k| k.state) {
                        Some(State::Idle) => {
                            if let Some(k) = &mut self.kernel {
                                k.set_var(&ed.name, &values, &ed.shape);
                            }
                        }
                        _ => {
                            ed.error = Some("The kernel is busy. Try again.".into());
                            self.var_editor = Some(ed);
                        }
                    }
                }
            } else if !close {
                self.var_editor = Some(ed);
            }
        }

        if let Some(name) = self.table_view.clone() {
            let mut close = false;
            let v = self.vars.iter().find(|x| x.name == name).cloned();
            egui::Modal::new(egui::Id::new("table_view"))
                .frame(modal_frame())
                .show(ctx, |ui| {
                    ui.set_max_width(560f32);
                    if let Some(v) = &v {
                        ui.label(RichText::new(&v.name).font(heading(TS_LG)).color(ink()));
                        ui.add_space(8.0);
                        if v.columns.is_empty() {
                            ui.label("No table data.");
                        } else {
                            ScrollArea::both().max_height(320.0).show(ui, |ui| {
                                egui::Grid::new("tv")
                                    .striped(true)
                                    .min_col_width(76.0)
                                    .show(ui, |ui| {
                                    for (ci, c) in v.columns.iter().enumerate() {
                                        ui.vertical(|ui| {
                                            ui.label(RichText::new(c).font(mono(TS_XS)).color(ink()));
                                            if let Some(sp) = v.column_sparks.get(ci) {
                                                if sp.len() >= 2 {
                                                    let (rect, _) = ui.allocate_exact_size(
                                                        vec2(70.0, 18.0),
                                                        Sense::hover(),
                                                    );
                                                    draw_sparkline(ui, rect, sp);
                                                }
                                            }
                                        });
                                    }
                                    ui.end_row();
                                    // Numbers read as numbers: right-aligned, fixed-width cells.
                                    for row in &v.rows {
                                        for cell in row {
                                            let numeric = cell.trim().parse::<f64>().is_ok();
                                            let text = RichText::new(cell)
                                                .font(mono(TS_SM))
                                                .color(ink_soft());
                                            if numeric {
                                                ui.with_layout(
                                                    Layout::right_to_left(Align::Center),
                                                    |ui| {
                                                        ui.label(text);
                                                    },
                                                );
                                            } else {
                                                ui.label(text);
                                            }
                                        }
                                        ui.end_row();
                                    }
                                });
                            });
                        }
                    }
                    ui.add_space(12.0);
                    if button(ui, "Close", Kind::Quiet).clicked() {
                        close = true;
                    }
                });
            if close {
                self.table_view = None;
            }
        }

        if self.pending_tab_close {
            let mut decision: Option<bool> = None;
            egui::Modal::new(egui::Id::new("tab_discard_confirm"))
                .frame(modal_frame())
                .show(ctx, |ui| {
                    ui.set_max_width(440f32);
                    ui.label(
                        RichText::new("Discard unsaved changes?")
                            .font(heading(TS_LG))
                            .color(ink()),
                    );
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("This tab has edits that have not been saved. They will be lost.")
                            .font(sans(TS_BASE))
                            .color(ink_soft()),
                    );
                    ui.add_space(20.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if button(ui, "Discard", Kind::Primary).clicked() {
                            decision = Some(true);
                        }
                        ui.add_space(8.0);
                        if button(ui, "Cancel", Kind::Quiet).clicked() {
                            decision = Some(false);
                        }
                    });
                });
            if let Some(ok) = decision {
                self.pending_tab_close = false;
                if ok {
                    self.tabs.remove(self.active);
                    if self.active >= self.tabs.len() {
                        self.active = self.tabs.len() - 1;
                    }
                }
            }
        }
        if let Some(target) = self.confirm_discard.clone() {
            let mut decision: Option<bool> = None;
            egui::Modal::new(egui::Id::new("discard_confirm"))
                .frame(modal_frame())
                .show(ctx, |ui| {
                    ui.set_max_width(440f32);
                    ui.label(
                        RichText::new("Discard unsaved changes?")
                            .font(heading(TS_LG))
                            .color(ink()),
                    );
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("Your edits have not been saved. They will be lost.")
                            .font(sans(TS_BASE))
                            .color(ink_soft()),
                    );
                    ui.add_space(20.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if button(ui, "Discard", Kind::Primary).clicked() {
                            decision = Some(true);
                        }
                        ui.add_space(8.0);
                        if button(ui, "Cancel", Kind::Quiet).clicked() {
                            decision = Some(false);
                        }
                    });
                });
            if let Some(ok) = decision {
                self.confirm_discard = None;
                if ok {
                    match target {
                        Some(path) => self.load_file(path),
                        None => {
                            self.tabs[self.active].dirty = false;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    }
                }
            }
        }
        if self.show_egress {
            let mut close = false;
            let mut save = false;
            egui::Window::new("egress_monitor")
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .title_bar(false)
                .resizable(true)
                .collapsible(false)
                .min_width(540.0)
                .frame(modal_frame())
                .show(ctx, |ui| {
                    ui.label(RichText::new("Egress Monitor").font(heading(TS_LG)).color(ink()));
                    ui.label(
                        RichText::new("Only whitelisted package hosts can be contacted. Every attempt is logged.")
                            .font(sans(TS_SM))
                            .color(muted()),
                    );
                    ui.add_space(8.0);
                    ui.label(RichText::new("WHITELIST (one host per line)").font(mono(TS_2XS)).color(muted()));
                    ui.add(
                        egui::TextEdit::multiline(&mut self.egress_allow)
                            .desired_rows(3)
                            .desired_width(f32::INFINITY)
                            .font(mono(TS_SM)),
                    );
                    if button(ui, "Save whitelist", Kind::Quiet).clicked() {
                        save = true;
                    }
                    if let Some(n) = &self.egress_note {
                        note_box(ui, n, green_bg(), green_fg());
                    }
                    ui.add_space(8.0);
                    ui.label(RichText::new("LOG").font(mono(TS_2XS)).color(muted()));
                    ScrollArea::vertical()
                        .id_salt("egress_log")
                        .max_height(240.0)
                        .show(ui, |ui| {
                            if self.egress.is_empty() {
                                ui.label(RichText::new("No connections yet.").font(sans(TS_SM)).color(muted()));
                            }
                            for e in &self.egress {
                                let (bg, fg, word) = if e.allowed {
                                    (green_bg(), green_fg(), "ALLOW")
                                } else {
                                    (red_bg(), red_fg(), "BLOCK")
                                };
                                ui.horizontal(|ui| {
                                    badge(ui, word, bg, fg);
                                    ui.label(
                                        RichText::new(format!(
                                            "{}  {}  ({})",
                                            e.host, e.action, e.reason
                                        ))
                                        .font(mono(TS_XS))
                                        .color(ink_soft()),
                                    );
                                });
                            }
                        });
                    ui.add_space(12.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if button(ui, "Close", Kind::Quiet).clicked() {
                            close = true;
                        }
                    });
                });
            if save {
                let dir = self.workspace.join(".numspace");
                let _ = std::fs::create_dir_all(&dir);
                let text = self
                    .egress_allow
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n");
                match std::fs::write(dir.join("egress.txt"), text) {
                    Ok(_) => self.egress_note = Some("Whitelist saved. It applies to the next download.".into()),
                    Err(e) => self.egress_note = Some(format!("Could not save whitelist: {e}")),
                }
            }
            if close {
                self.show_egress = false;
            }
        }

        if self.builder_open {
            self.builder_dialog(ctx);
        }

        self.toolboxes_dialog(ctx);

        self.reference_dialog(ctx);
    }

    fn toolboxes_dialog(&mut self, ctx: &egui::Context) {
        if !self.show_toolboxes {
            return;
        }
        let items = self.toolboxes.clone();
        if self.toolbox_selected.is_none() {
            self.toolbox_selected = items.first().map(|t| t.id.clone());
        }
        let selected = self.toolbox_selected.clone();
        let ready = matches!(self.kernel.as_ref().map(|k| k.state), Some(State::Idle));
        let mut close = false;
        let mut refresh = false;
        let mut install_box: Option<String> = None;
        let mut install_pkg: Option<String> = None;

        egui::Window::new("toolboxes")
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .fixed_size(dialog_size(ctx.content_rect().size(), 860.0, 680.0))
            .frame(modal_frame())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Toolboxes").font(heading(TS_LG)).color(ink()));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if button(ui, "Refresh", Kind::Quiet).clicked() {
                            refresh = true;
                        }
                    });
                });
                ui.label(
                    RichText::new(
                        "Python equivalents of MATLAB toolboxes. Each package installs on demand from approved hosts. Every wheel is SHA-256 checked and cached.",
                    )
                    .font(sans(TS_SM))
                    .color(muted()),
                );
                ui.add_space(SP12);
                if items.is_empty() {
                    if self.toolbox_loading {
                        note_box(ui, "Loading the toolbox catalogue…", well(), ink_soft());
                    } else {
                        note_box(
                            ui,
                            "No toolbox catalogue is loaded. Press Refresh to request it from the kernel.",
                            well(),
                            ink_soft(),
                        );
                    }
                } else {
                    ui.horizontal_top(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(232.0);
                            ScrollArea::vertical()
                                .id_salt("toolbox_list")
                                .max_height(420.0)
                                .show(ui, |ui| {
                                    for t in &items {
                                        let meta = if t.total() > 0 && t.installed() == t.total() {
                                            "ready".to_owned()
                                        } else {
                                            format!("{}/{}", t.installed(), t.total())
                                        };
                                        let active = selected.as_deref() == Some(t.id.as_str());
                                        if list_row(ui, &t.name, &meta, active).clicked() {
                                            self.toolbox_selected = Some(t.id.clone());
                                        }
                                    }
                                });
                        });
                        ui.add_space(SP16);
                        ui.separator();
                        ui.add_space(SP16);
                        ui.vertical(|ui| {
                            ui.set_width(ui.available_width());
                            if let Some(t) = items
                                .iter()
                                .find(|t| Some(t.id.as_str()) == selected.as_deref())
                            {
                                let done = t.total() > 0 && t.installed() == t.total();
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(&t.name).font(heading(TS_LG)).color(ink()));
                                    ui.add_space(SP8);
                                    if done {
                                        badge(ui, "installed", green_bg(), green_fg());
                                    } else {
                                        badge(
                                            ui,
                                            &format!("{}/{} packages", t.installed(), t.total()),
                                            warm(),
                                            ink_soft(),
                                        );
                                    }
                                });
                                ui.add_space(SP4);
                                ui.label(
                                    RichText::new(&t.note).font(sans(TS_SM)).color(ink_soft()),
                                );
                                ui.add_space(SP12);
                                if !t.functions.is_empty() {
                                    section_label(ui, "MATLAB FUNCTIONS");
                                    ui.add_space(SP4);
                                    ui.label(
                                        RichText::new(t.functions.join(", "))
                                            .font(mono(TS_SM))
                                            .color(ink_soft()),
                                    );
                                    ui.add_space(SP12);
                                }
                                section_label(ui, "PACKAGES");
                                ui.add_space(SP4);
                                ScrollArea::vertical()
                                    .id_salt("toolbox_packages")
                                    .max_height(220.0)
                                    .show(ui, |ui| {
                                        for p in &t.packages {
                                            Frame::new()
                                                .fill(well())
                                                .stroke(Stroke::new(1.0, border()))
                                                .corner_radius(CornerRadius::same(R_CONTROL))
                                                .inner_margin(margin(SP12, SP8, SP8, SP8))
                                                .show(ui, |ui| {
                                                    ui.set_width(ui.available_width());
                                                    ui.horizontal(|ui| {
                                                        ui.label(
                                                            RichText::new(&p.name)
                                                                .font(mono(TS_SM))
                                                                .color(ink()),
                                                        );
                                                        if p.installed() {
                                                            ui.label(
                                                                RichText::new(format!(
                                                                    "v{}",
                                                                    p.version
                                                                ))
                                                                .font(mono(TS_XS))
                                                                .color(green_fg()),
                                                            );
                                                        } else {
                                                            ui.label(
                                                                RichText::new("not installed")
                                                                    .font(mono(TS_XS))
                                                                    .color(muted()),
                                                            );
                                                        }
                                                        if p.cached {
                                                            ui.label(
                                                                RichText::new("cached")
                                                                    .font(mono(TS_XS))
                                                                    .color(muted()),
                                                            );
                                                        }
                                                        if !p.installed() {
                                                            ui.with_layout(
                                                                Layout::right_to_left(
                                                                    Align::Center,
                                                                ),
                                                                |ui| {
                                                                    if link_button(ui, "Install")
                                                                        .clicked()
                                                                    {
                                                                        install_pkg = Some(
                                                                            p.name.clone(),
                                                                        );
                                                                    }
                                                                },
                                                            );
                                                        }
                                                    });
                                                });
                                            ui.add_space(SP4);
                                        }
                                    });
                                ui.add_space(SP12);
                                if !ready {
                                    ui.label(
                                        RichText::new(
                                            "Start the kernel to install packages.",
                                        )
                                        .font(sans(TS_SM))
                                        .color(muted()),
                                    );
                                    ui.add_space(SP4);
                                }
                                ui.horizontal(|ui| {
                                    let label = if done { "Installed" } else { "Install" };
                                    ui.add_enabled_ui(ready && !done, |ui| {
                                        if button(ui, label, Kind::Primary).clicked() {
                                            install_box = Some(t.id.clone());
                                        }
                                    });
                                    if !done {
                                        ui.label(
                                            RichText::new(
                                                "Packages install from the approved host list.",
                                            )
                                            .font(sans(TS_XS))
                                            .color(muted()),
                                        );
                                    }
                                });
                            }
                        });
                    });
                }
                ui.add_space(SP16);
                rule(ui);
                ui.add_space(SP8);
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if button(ui, "Close", Kind::Quiet).clicked() {
                            close = true;
                        }
                    });
                });
            });

        if let Some(id) = install_box {
            if let Some(k) = &mut self.kernel {
                k.install_toolbox(&id);
            }
        }
        if let Some(name) = install_pkg {
            if let Some(k) = &mut self.kernel {
                k.install_pkg(&name, "");
            }
        }
        if refresh {
            self.toolbox_loading = true;
            self.request_toolboxes();
        }
        if close {
            self.show_toolboxes = false;
        }
    }

    fn reference_dialog(&mut self, ctx: &egui::Context) {
        if !self.show_ref {
            return;
        }
        let all = self.ref_items.clone();
        let q = self.ref_filter.trim().to_lowercase();
        let filtered: Vec<RefItem> = all
            .into_iter()
            .filter(|it| {
                q.is_empty()
                    || it.name.to_lowercase().contains(&q)
                    || it.signature.to_lowercase().contains(&q)
                    || it.matlab.to_lowercase().contains(&q)
                    || it.doc.to_lowercase().contains(&q)
                    || it.note.to_lowercase().contains(&q)
            })
            .collect();
        let keep = self
            .ref_selected
            .as_ref()
            .map(|n| filtered.iter().any(|i| &i.name == n))
            .unwrap_or(false);
        if !keep {
            self.ref_selected = filtered.first().map(|i| i.name.clone());
        }
        let selected = self.ref_selected.clone();
        let mut close = false;
        let mut insert = false;
        let loading = self.ref_loading;

        egui::Window::new("function_reference")
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .fixed_size(dialog_size(ctx.content_rect().size(), 900.0, 660.0))
            .frame(modal_frame())
            .show(ctx, |ui| {
                ui.label(RichText::new("Reference").font(heading(TS_LG)).color(ink()));
                ui.label(
                    RichText::new(
                        "Signatures, examples, and MATLAB notes for the helpers. Select a name, then Insert it at the prompt.",
                    )
                    .font(sans(TS_SM))
                    .color(muted()),
                );
                ui.add_space(SP12);
                if loading && filtered.is_empty() {
                    note_box(ui, "Loading the helper reference…", well(), ink_soft());
                } else {
                    ui.horizontal_top(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(252.0);
                            text_input(ui, &mut self.ref_filter, "Filter helpers");
                            ui.add_space(SP8);
                            if filtered.is_empty() {
                                note_box(
                                    ui,
                                    "No helper matches the filter.",
                                    well(),
                                    ink_soft(),
                                );
                            } else {
                                ScrollArea::vertical()
                                    .id_salt("ref_list")
                                    .max_height(400.0)
                                    .show(ui, |ui| {
                                        for item in &filtered {
                                            let active =
                                                selected.as_deref() == Some(item.name.as_str());
                                            if list_row(ui, &item.name, &item.matlab, active)
                                                .clicked()
                                            {
                                                self.ref_selected = Some(item.name.clone());
                                            }
                                        }
                                    });
                            }
                        });
                        ui.add_space(SP16);
                        ui.separator();
                        ui.add_space(SP16);
                        ui.vertical(|ui| {
                            ui.set_width(ui.available_width());
                            if let Some(item) = filtered
                                .iter()
                                .find(|i| Some(i.name.as_str()) == selected.as_deref())
                            {
                                ui.label(
                                    RichText::new(&item.signature)
                                        .font(mono_medium(TS_MD))
                                        .color(ink()),
                                );
                                ui.add_space(SP4);
                                if !item.doc.is_empty() {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&item.doc)
                                                .font(sans(TS_SM))
                                                .color(ink_soft()),
                                        )
                                        .wrap(),
                                    );
                                }
                                if !item.matlab.is_empty() {
                                    ui.add_space(SP12);
                                    section_label(ui, "MATLAB EQUIVALENT");
                                    ui.add_space(SP4);
                                    ui.label(
                                        RichText::new(&item.matlab)
                                            .font(mono(TS_SM))
                                            .color(accent_text()),
                                    );
                                }
                                if !item.example.is_empty() {
                                    ui.add_space(SP12);
                                    section_label(ui, "PYTHON EXAMPLE");
                                    ui.add_space(SP4);
                                    Frame::new()
                                        .fill(well())
                                        .stroke(Stroke::new(1.0, border()))
                                        .corner_radius(CornerRadius::same(R_CONTROL))
                                        .inner_margin(margin(SP12, SP12, SP8, SP8))
                                        .show(ui, |ui| {
                                            ui.set_width(ui.available_width());
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(&item.example)
                                                        .font(mono(TS_SM))
                                                        .color(ink()),
                                                )
                                                .wrap(),
                                            );
                                        });
                                }
                                if !item.note.is_empty() {
                                    ui.add_space(SP12);
                                    section_label(ui, "NOTE");
                                    ui.add_space(SP4);
                                    note_box(ui, &item.note, warm(), ink_soft());
                                }
                            }
                        });
                    });
                }
                ui.add_space(SP16);
                rule(ui);
                ui.add_space(SP8);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Insert puts the helper name at the Command Window prompt.")
                            .font(sans(TS_XS))
                            .color(muted()),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let can_insert = selected.is_some();
                        ui.add_enabled_ui(can_insert, |ui| {
                            if button(ui, "Insert", Kind::Primary).clicked() {
                                insert = true;
                            }
                        });
                        ui.add_space(SP8);
                        if button(ui, "Close", Kind::Quiet).clicked() {
                            close = true;
                        }
                    });
                });
            });

        if insert {
            if let Some(name) = self.ref_selected.clone() {
                self.console_input = name;
                ctx.memory_mut(|m| m.request_focus(egui::Id::new("console_input")));
            }
            self.show_ref = false;
        } else if close {
            self.show_ref = false;
        }
    }

}

fn safe_name(name: &str, fallback: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
        .collect();
    let s = s.trim_matches('_').to_owned();
    if s.is_empty() {
        fallback.to_owned()
    } else if s.chars().next().map_or(false, |c| c.is_ascii_digit()) {
        format!("_{s}")
    } else {
        s
    }
}

fn export_readme(d: &AppDesign) -> String {
    format!(
        "NumSpace app: {}\n\nLocal-only share. Copy this folder or the .nsappinstall file to USB or Git.\nOpen app.py in NumSpace, or open app.nsapp in the App Builder.\nNo account, no cloud, no telemetry.\n",
        d.name
    )
}

fn python_str(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

fn design_to_py(d: &AppDesign) -> String {
    let mut out = format!(
        "# NumSpace app: {}\nimport numpy as np\n\n",
        if d.name.is_empty() { "app" } else { &d.name }
    );
    let mut callbacks = String::new();
    for w in &d.widgets {
        let var = safe_name(&w.name, "w");
        match w.kind.as_str() {
            "slider" => {
                let step = if w.step > 0.0 { w.step } else { (w.max - w.min) / 100.0 };
                out.push_str(&format!(
                    "{} = slider({}, {}, {}, {}, {})\n",
                    var,
                    python_str(&w.name),
                    w.min,
                    w.max,
                    w.value,
                    step
                ));
            }
            "dropdown" => {
                let opts: Vec<String> = w
                    .options
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(python_str)
                    .collect();
                let first = w
                    .options
                    .split(',')
                    .map(str::trim)
                    .find(|s| !s.is_empty())
                    .unwrap_or("");
                out.push_str(&format!(
                    "{} = dropdown({}, [{}], {})\n",
                    var,
                    python_str(&w.name),
                    opts.join(", "),
                    python_str(first)
                ));
            }
            "button" => {
                let label = if w.label.is_empty() { &w.name } else { &w.label };
                out.push_str(&format!(
                    "{} = button({}, {})\n",
                    var,
                    python_str(&w.name),
                    python_str(label)
                ));
            }
            "text" => {
                let label = if w.label.is_empty() { &w.name } else { &w.label };
                out.push_str(&format!("disp({})\n", python_str(label)));
            }
            "plot" => out.push_str("plot(linspace(0, 1, 100))\n"),
            _ => {}
        }
        if !w.callback.trim().is_empty() {
            if w.kind == "button" {
                let body: String = w
                    .callback
                    .trim()
                    .lines()
                    .map(|l| format!("    {l}\n"))
                    .collect();
                callbacks.push_str(&format!("if {var}:\n{body}"));
            } else {
                callbacks.push_str(&format!("# {} callback\n{}\n", w.name, w.callback.trim()));
            }
        }
    }
    if !callbacks.is_empty() {
        out.push('\n');
        out.push_str(&callbacks);
    }
    out
}

fn next_widget_n(widgets: &[DesignWidget], kind: &str) -> usize {
    let k = kind.to_lowercase();
    let mut n = widgets.len();
    while widgets.iter().any(|w| w.name == format!("{k}_{}", n + 1)) {
        n += 1;
    }
    n
}

fn new_design_widget(kind: &str, n: usize) -> DesignWidget {
    let k = kind.to_lowercase();
    let name = format!("{}_{}", k, n + 1);
    let label = match k.as_str() {
        "button" => "Run".to_string(),
        "text" => "Text".to_string(),
        "plot" => "Plot".to_string(),
        _ => name.clone(),
    };
    DesignWidget {
        kind: k,
        name,
        label,
        x: 20.0 + (n % 5) as f32 * 18.0,
        y: 20.0 + (n % 7) as f32 * 42.0,
        min: 0.0,
        max: 10.0,
        step: 0.1,
        value: 1.0,
        options: "a, b, c".into(),
        callback: String::new(),
    }
}

fn live_task_code(w: &CellWidget) -> String {
    match w.kind.as_str() {
        "slider" => {
            let step = if w.step > 0.0 { w.step } else { (w.max - w.min) / 100.0 };
            format!(
                "{} = slider({}, {}, {}, {}, {})",
                w.name,
                python_str(&w.name),
                w.min,
                w.max,
                w.value,
                step
            )
        }
        "dropdown" => format!(
            "{} = dropdown({}, [{}], {})",
            w.name,
            python_str(&w.name),
            w.options
                .iter()
                .map(|o| python_str(o))
                .collect::<Vec<_>>()
                .join(", "),
            python_str(&w.choice)
        ),
        "button" => format!(
            "{} = button({}, {})",
            w.name,
            python_str(&w.name),
            python_str(&w.label)
        ),
        _ => String::new(),
    }
}

fn cell_from_doc(c: DocCell) -> LiveCell {
    LiveCell {
        header: c.header,
        kind: c.kind,
        source: c.source,
        text: c.text,
        widgets: c.widgets,
        output: String::new(),
        error: String::new(),
        tex: None,
    }
}

fn texture_from_png(ctx: &egui::Context, name: &str, path: &str) -> Result<TextureHandle, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let img = image::load_from_memory(&bytes)
        .map_err(|e| e.to_string())?
        .to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let color = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    Ok(ctx.load_texture(name.to_owned(), color, TextureOptions::LINEAR))
}

fn render_markdown(ui: &mut Ui, text: &str) {
    let mut in_math = false;
    let mut in_code = false;
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code {
            Frame::new()
                .fill(surface())
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::symmetric(8, 3))
                .show(ui, |ui| {
                    ui.label(RichText::new(line).font(mono(TS_SM)).color(ink_soft()));
                });
            continue;
        }
        if trimmed.starts_with("$$") {
            let rest = &trimmed[2..];
            if let Some(end) = rest.find("$$") {
                math_line(ui, &rest[..end]);
            } else {
                in_math = true;
                if !rest.trim().is_empty() {
                    math_line(ui, rest);
                }
            }
            continue;
        }
        if in_math {
            if let Some(end) = trimmed.find("$$") {
                if !trimmed[..end].trim().is_empty() {
                    math_line(ui, &trimmed[..end]);
                }
                in_math = false;
            } else {
                math_line(ui, line);
            }
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("### ") {
            ui.label(RichText::new(rest).font(heading(TS_MD)).color(ink()));
        } else if let Some(rest) = trimmed.strip_prefix("## ") {
            ui.label(RichText::new(rest).font(heading(TS_MD)).color(ink()));
        } else if let Some(rest) = trimmed.strip_prefix("# ") {
            ui.label(RichText::new(rest).font(heading(TS_LG)).color(ink()));
        } else if let Some(rest) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            ui.horizontal(|ui| {
                ui.label(RichText::new("•").color(accent()));
                inline_label(ui, rest);
            });
        } else if trimmed.is_empty() {
            ui.add_space(4.0);
        } else {
            inline_label(ui, line);
        }
    }
}

fn math_line(ui: &mut Ui, text: &str) {
    Frame::new()
        .fill(blue_bg())
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("LATEX").font(mono(TS_2XS)).color(blue_fg()));
                ui.label(
                    RichText::new(text.trim())
                        .font(mono(TS_SM))
                        .color(blue_fg()),
                );
            });
        });
}

fn inline_label(ui: &mut Ui, text: &str) {
    if !text.contains('$') {
        ui.label(RichText::new(text).font(sans(TS_BASE)).color(ink_soft()));
        return;
    }
    ui.horizontal_wrapped(|ui| {
        for (i, part) in text.split('$').enumerate() {
            if part.is_empty() {
                continue;
            }
            if i % 2 == 1 {
                ui.label(
                    RichText::new(part)
                        .font(mono(TS_SM))
                        .color(blue_fg()),
                );
            } else {
                ui.label(RichText::new(part).font(sans(TS_BASE)).color(ink_soft()));
            }
        }
    });
}

fn load_egress_allow(workspace: &Path) -> String {
    std::fs::read_to_string(workspace.join(".numspace/egress.txt"))
        .unwrap_or_else(|_| "pypi.org\nfiles.pythonhosted.org\npypi.python.org\n".into())
}

fn console_line(ui: &mut Ui, kind: ConsoleKind, text: &str, line: Option<u32>) -> egui::Response {
    match kind {
        ConsoleKind::Rule => {
            ui.add_space(8.0);
            let r = ui.label(RichText::new(text).font(mono(TS_XS)).color(muted()));
            ui.add_space(2.0);
            r
        }
        ConsoleKind::Error => {
            let frame = Frame::new()
                .fill(red_bg())
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(text).font(mono(TS_SM)).color(red_fg()));
                });
            let resp = frame.response;
            if line.is_some() {
                let id = resp.id;
                ui.interact(resp.rect, id, Sense::click())
            } else {
                resp
            }
        }
        ConsoleKind::Warning => {
            ui.label(RichText::new(text).font(mono(TS_SM)).color(yellow_fg()))
        }
        ConsoleKind::Echo => {
            ui.label(RichText::new(text).font(mono(TS_SM)).color(muted()))
        }
        ConsoleKind::Stderr => {
            ui.label(RichText::new(text).font(mono(TS_SM)).color(muted()))
        }
        ConsoleKind::Stdout => {
            ui.label(RichText::new(text).font(mono(TS_SM)).color(ink_soft()))
        }
        ConsoleKind::Info => {
            ui.label(RichText::new(text).font(sans(TS_SM)).color(muted()))
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll_jobs(&ctx);
        self.poll_kernel(&ctx);
        self.handle_shortcuts(&ctx);
        let dirty = self.tabs[self.active].dirty;
        if ctx.input(|i| i.viewport().close_requested()) && dirty {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            if self.confirm_discard.is_none() {
                self.confirm_discard = Some(None);
            }
        }

        let well = |l: f32, r: f32| Frame::new().fill(canvas()).inner_margin(margin(l, r, SP8, SP8));
        egui::Panel::top("menubar")
            .frame(Frame::new().fill(surface()).inner_margin(margin(SP12, SP12, SP4, SP4)))
            .show(ui, |ui| self.menu_bar(ui));
        egui::Panel::top("toolbar")
            .frame(Frame::new().fill(surface()).inner_margin(margin(SP12, SP12, SP8, SP8)))
            .show(ui, |ui| self.toolbar(ui));
        egui::Panel::bottom("status")
            .frame(Frame::new().fill(surface()).inner_margin(margin(SP12, SP12, SP4, SP4)))
            .show(ui, |ui| self.status_bar(ui));
        let [w_sidebar, h_console, w_editor, w_side] = self.layout;
        let sidebar = egui::Panel::left("sidebar")
            .resizable(true)
            .default_size(w_sidebar)
            .size_range(188.0..=280.0)
            .frame(
                Frame::new()
                    .fill(surface())
                    .stroke(Stroke::new(1.0, border()))
                    .inner_margin(margin(SP12, SP12, SP12, SP12)),
            )
            .show(ui, |ui| self.sidebar_pane(ui));
        let console = egui::Panel::bottom("console")
            .resizable(true)
            .default_size(h_console)
            .size_range(128.0..=420.0)
            .frame(well(SP12, SP12))
            .show(ui, |ui| self.console_pane(ui));
        let editor = egui::Panel::left("editor")
            .resizable(true)
            .default_size(w_editor)
            .size_range(320.0..=760.0)
            .frame(well(SP12, SP4))
            .show(ui, |ui| self.editor_pane(ui));
        let side = egui::Panel::right("side")
            .resizable(true)
            .default_size(w_side)
            .size_range(256.0..=420.0)
            .frame(well(SP4, SP12))
            .show(ui, |ui| self.side_pane(ui));
        egui::CentralPanel::default()
            .frame(well(SP4, SP4))
            .show(ui, |ui| self.plot_pane(ui));

        // Panel sizes are per workspace, saved half a second after a drag ends.
        let now = [
            sidebar.response.rect.width(),
            console.response.rect.height(),
            editor.response.rect.width(),
            side.response.rect.width(),
        ];
        if now != self.layout {
            self.layout = now;
            self.layout_dirty_at = Some(Instant::now());
        } else if let Some(t) = self.layout_dirty_at {
            if t.elapsed() >= Duration::from_millis(500) {
                self.layout_dirty_at = None;
                let dir = self.workspace.join(".numspace");
                let _ = std::fs::create_dir_all(&dir);
                let text = format!("{} {} {} {}\n", now[0], now[1], now[2], now[3]);
                let _ = std::fs::write(dir.join("layout.txt"), text);
            }
        }

        self.toast_overlay(&ctx);
        self.dialogs(&ctx);

        let busy = self.venv_rx.is_some()
            || self.kernel.as_ref().map_or(false, |k| k.state == State::Running);
        ctx.request_repaint_after(Duration::from_millis(if busy { 33 } else { 400 }));
    }
}

/// Dialog size in points. It always stays inside the app window, so a
/// centred dialog cannot push its content off the screen.
fn dialog_size(available: Vec2, w: f32, h: f32) -> Vec2 {
    Vec2::new(
        w.min(available.x - 80.0).max(320.0),
        h.min(available.y - 80.0).max(260.0),
    )
}

fn same_file(a: &Path, b: &Path) -> bool {
    a.canonicalize().unwrap_or_else(|_| a.to_path_buf()) == b.canonicalize().unwrap_or_else(|_| b.to_path_buf())
}

/// A click on a data file puts a ready reader call in the console prompt.
fn open_command(rel: &str) -> String {
    let ext = rel.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    let reader = match ext.as_str() {
        "csv" => "read_csv",
        "json" => "read_json",
        "xml" => "read_xml",
        "pq" | "parquet" => "read_parquet",
        "h5" | "hdf5" => "read_hdf5",
        "png" => "read_images",
        _ => return format!("\"{rel}\""),
    };
    format!("{reader}(\"{rel}\")")
}

fn compact_workspace(workspace: &Path) -> String {
    let full = workspace.to_string_lossy().replace('\\', "/");
    let parts: Vec<&str> = full.split('/').filter(|p| !p.is_empty()).collect();
    if parts.len() > 2 {
        format!("…/{}/{}", parts[parts.len() - 2], parts[parts.len() - 1])
    } else {
        full
    }
}

fn active_relative_path(workspace: &Path, tab: &Tab) -> String {
    match &tab.path {
        Some(path) => path
            .strip_prefix(workspace)
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| tab.name.clone()),
        None => tab.name.clone(),
    }
}

fn default_workspace() -> PathBuf {
    if let Some(dir) = std::env::var_os("NUMSPACE_WORKSPACE") {
        return PathBuf::from(dir);
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    // Dev builds run from the repo root. A packaged app must not write into its
    // install folder (Program Files) or Documents (Controlled Folder Access),
    // so keep user files in LocalAppData.
    if cwd.join("Cargo.toml").is_file() && cwd.join("samples").is_dir() {
        return cwd;
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("APPDATA").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
        .unwrap_or_else(|| cwd.clone());
    base.join("NumSpace").join("workspace")
}

fn copy_samples_if_missing(workspace: &Path) {
    let dest = workspace.join("samples");
    if dest.exists() {
        return;
    }
    let mut src: Option<PathBuf> = None;
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let c = dir.join("samples");
            if c.is_dir() {
                src = Some(c);
            }
            let c = dir.join("../samples");
            if src.is_none() && c.is_dir() {
                src = Some(c);
            }
        }
    }
    let Some(src) = src else { return };
    let _ = copy_dir(&src, &dest);
}

fn copy_dir(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if from.is_dir() {
            copy_dir(&from, &to)?;
        } else {
            std::fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_design_saves_as_plain_text_and_python() {
        let mut d = AppDesign::default();
        d.name = "demo".into();
        let mut w = new_design_widget("Slider", 0);
        w.name = "amp".into();
        w.label = "Amplitude".into();
        w.min = 0.1;
        w.max = 3.0;
        w.value = 1.5;
        w.callback = "plot(linspace(0, amp, 20))".into();
        d.widgets.push(w);
        d.widgets.push(new_design_widget("Dropdown", 1));
        let mut b = new_design_widget("Button", 2);
        b.name = "go".into();
        b.callback = "disp('clicked')".into();
        d.widgets.push(b);
        d.widgets.push(new_design_widget("Plot", 3));
        let nsapp = serde_json::to_string(&d).unwrap();
        let back: AppDesign = serde_json::from_str(&nsapp).unwrap();
        assert_eq!(back.widgets.len(), 4);
        assert_eq!(back.widgets[0].name, "amp");
        let py = design_to_py(&back);
        assert!(py.contains("amp = slider(\"amp\", 0.1, 3, 1.5, 0.1)"), "{py}");
        assert!(py.contains("dropdown(\"dropdown_2\""), "{py}");
        assert!(py.contains("plot(linspace(0, amp, 20))"), "{py}");
        assert!(py.contains("if go:\n    disp('clicked')"), "{py}");
        assert!(py.contains("plot(linspace(0, 1, 100))"), "{py}");
    }

    #[test]
    fn workspace_paths_compact_to_the_last_two_parts() {
        assert_eq!(compact_workspace(Path::new("/a/b/c")), "…/b/c");
        assert_eq!(compact_workspace(Path::new("ws")), "ws");
    }

    #[test]
    fn data_files_get_a_reader_call() {
        assert_eq!(open_command("samples/a.csv"), "read_csv(\"samples/a.csv\")");
        assert_eq!(open_command("p.png"), "read_images(\"p.png\")");
        assert_eq!(open_command("x.mat"), "\"x.mat\"");
    }

    #[test]
    fn dialogs_fit_inside_the_app_window() {
        assert_eq!(
            dialog_size(vec2(1000.0, 700.0), 980.0, 760.0),
            vec2(920.0, 620.0)
        );
        assert_eq!(
            dialog_size(vec2(400.0, 300.0), 980.0, 760.0),
            vec2(320.0, 260.0)
        );
    }

    #[test]
    fn widget_names_stay_unique_and_valid() {
        let mut ws = vec![
            new_design_widget("Slider", 0),
            new_design_widget("Slider", 1),
        ];
        ws.remove(0);
        let n = next_widget_n(&ws, "Slider");
        assert_eq!(new_design_widget("Slider", n).name, "slider_3");
        assert_eq!(safe_name("1x", "w"), "_1x");
    }
}

fn load_icon() -> egui::IconData {
    let bytes = include_bytes!("../../../assets/numspace-icon.png");
    let img = image::load_from_memory(bytes)
        .expect("icon png")
        .to_rgba8();
    let (width, height) = img.dimensions();
    egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(load_icon())
            .with_inner_size([1380.0, 880.0])
            .with_min_inner_size([1180.0, 720.0])
            .with_title("NumSpace"),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "NumSpace",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}
