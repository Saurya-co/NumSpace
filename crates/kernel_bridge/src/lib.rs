//! Spawns the Python kernel and exchanges JSON lines over stdin/stdout.

use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub struct PythonSpec {
    pub program: String,
    pub version: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VarInfo {
    pub name: String,
    pub shape: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub preview: String,
    #[serde(default)]
    pub columns: Vec<String>,
    #[serde(default)]
    pub rows: Vec<Vec<String>>,
    #[serde(default)]
    pub stats: String,
    #[serde(default)]
    pub spark: Vec<f64>,
    #[serde(default)]
    pub column_sparks: Vec<Vec<f64>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EgressEntry {
    #[serde(default)]
    pub allowed: bool,
    #[serde(default)]
    pub host: String,
    #[serde(default)]
    pub action: String,
    #[serde(default)]
    pub reason: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HelpItem {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub signature: String,
    #[serde(default)]
    pub doc: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CellWidget {
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub min: f64,
    #[serde(default)]
    pub max: f64,
    #[serde(default)]
    pub step: f64,
    #[serde(default)]
    pub value: f64,
    #[serde(default)]
    pub options: Vec<String>,
    #[serde(default)]
    pub choice: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DocCell {
    #[serde(default)]
    pub index: usize,
    #[serde(default)]
    pub header: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub widgets: Vec<CellWidget>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VarData {
    pub name: String,
    #[serde(rename = "var_type")]
    pub kind: String,
    #[serde(default)]
    pub shape: Vec<usize>,
    #[serde(default)]
    pub rows: Vec<Vec<f64>>,
    #[serde(default)]
    pub editable: bool,
    #[serde(default)]
    pub truncated: bool,
    #[serde(default)]
    pub preview: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Completion {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub detail: String,
    #[serde(default)]
    pub doc: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PkgInfo {
    pub name: String,
    pub version: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ToolboxPackage {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub cached: bool,
}

impl ToolboxPackage {
    pub fn installed(&self) -> bool {
        !self.version.is_empty()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ToolboxInfo {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub functions: Vec<String>,
    #[serde(default)]
    pub packages: Vec<ToolboxPackage>,
}

impl ToolboxInfo {
    pub fn total(&self) -> usize {
        self.packages.len()
    }

    pub fn installed(&self) -> usize {
        self.packages.iter().filter(|p| p.installed()).count()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RefItem {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub signature: String,
    #[serde(default)]
    pub doc: String,
    #[serde(default)]
    pub matlab: String,
    #[serde(default)]
    pub example: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug)]
pub enum Event {
    Ready { python: String, version: String },
    Stdout(String),
    Stderr(String),
    Warning(String),
    Error { file: Option<String>, line: Option<u32>, text: String },
    Figure { run_id: u64, path: String, width: u32, height: u32, xlim: [f64; 2], ylim: [f64; 2] },
    Vars(Vec<VarInfo>),
    Var(VarData),
    Completions { items: Vec<Completion>, signature: String },
    Packages(Vec<PkgInfo>),
    Egress(EgressEntry),
    Code(String),
    Doc(Vec<DocCell>),
    Help { query: String, items: Vec<HelpItem> },
    Toolboxes(Vec<ToolboxInfo>),
    Reference(Vec<RefItem>),
    Lockfile { path: String, packages: u32 },
    Done { elapsed_ms: f64, peak_rss_mb: f64 },
    Pong,
    Dead(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Idle,
    Running,
    Dead,
}

pub struct KernelBridge {
    spec: PythonSpec,
    pythonpath: PathBuf,
    workspace: PathBuf,
    child: Option<Child>,
    stdin: Option<ChildStdin>,
    generation: u64,
    events_tx: Sender<(u64, Event)>,
    events_rx: Receiver<(u64, Event)>,
    pub state: State,
    pub unresponsive: bool,
    last_ping: Instant,
    ping_sent: Option<Instant>,
    pub last_error: Option<String>,
}

impl KernelBridge {
    pub fn spawn(spec: &PythonSpec, pythonpath: &Path, workspace: &Path) -> Result<Self, String> {
        let (events_tx, events_rx) = channel();
        let mut bridge = Self {
            spec: spec.clone(),
            pythonpath: pythonpath.to_path_buf(),
            workspace: workspace.to_path_buf(),
            child: None,
            stdin: None,
            generation: 0,
            events_tx,
            events_rx,
            state: State::Dead,
            unresponsive: false,
            last_ping: Instant::now(),
            ping_sent: None,
            last_error: None,
        };
        bridge.start()?;
        Ok(bridge)
    }

    fn start(&mut self) -> Result<(), String> {
        self.generation += 1;
        let generation = self.generation;
        let mut cmd = Command::new(&self.spec.program);
        cmd.args(["-u", "-m", "numspace_kernel"])
            .env("PYTHONPATH", &self.pythonpath)
            .env("PYTHONIOENCODING", "utf-8")
            .env("MPLBACKEND", "Agg")
            .current_dir(&self.workspace)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Could not start Python ({}): {e}", self.spec.program))?;
        self.stdin = child.stdin.take();
        if let Some(out) = child.stdout.take() {
            let tx = self.events_tx.clone();
            std::thread::spawn(move || {
                for line in BufReader::new(out).lines() {
                    let Ok(line) = line else { break };
                    if let Some(ev) = parse_event(&line) {
                        let _ = tx.send((generation, ev));
                    }
                }
                let _ = tx.send((generation, Event::Dead("Python kernel stopped.".into())));
            });
        }
        if let Some(err) = child.stderr.take() {
            let tx = self.events_tx.clone();
            std::thread::spawn(move || {
                for line in BufReader::new(err).lines() {
                    let Ok(line) = line else { break };
                    let line = line.trim_end();
                    if !line.is_empty() {
                        let _ = tx.send((generation, Event::Stderr(line.to_owned())));
                    }
                }
            });
        }
        self.child = Some(child);
        self.state = State::Running;
        self.unresponsive = false;
        self.ping_sent = None;
        self.last_ping = Instant::now();
        self.last_error = None;
        Ok(())
    }

    /// Collect new events. Stale events from an old kernel are dropped.
    pub fn poll(&mut self) -> Vec<Event> {
        let mut out = Vec::new();
        while let Ok((gen, ev)) = self.events_rx.try_recv() {
            if gen != self.generation {
                continue;
            }
            match &ev {
                Event::Ready { .. } | Event::Done { .. } => {
                    self.state = State::Idle;
                    self.ping_sent = None;
                    self.last_ping = Instant::now();
                    self.unresponsive = false;
                }
                Event::Pong => {
                    self.ping_sent = None;
                    self.unresponsive = false;
                }
                Event::Dead(msg) => {
                    self.state = State::Dead;
                    self.unresponsive = false;
                    self.last_error = Some(msg.clone());
                }
                _ => {}
            }
            out.push(ev);
        }
        out
    }

    /// Ping the idle kernel. No pong inside 2 s marks it unresponsive.
    pub fn tick(&mut self) {
        if self.state != State::Idle {
            return;
        }
        match self.ping_sent {
            None => {
                if self.last_ping.elapsed() > Duration::from_secs(4) {
                    self.ping_sent = Some(Instant::now());
                    self.send(&serde_json::json!({ "type": "ping" }));
                }
            }
            Some(sent) => {
                if sent.elapsed() > Duration::from_secs(2) {
                    self.unresponsive = true;
                }
            }
        }
    }

    pub fn send(&mut self, msg: &serde_json::Value) {
        let Some(stdin) = self.stdin.as_mut() else {
            self.state = State::Dead;
            self.last_error = Some("No connection to the Python kernel.".into());
            return;
        };
        let mut line = msg.to_string();
        line.push('\n');
        if stdin
            .write_all(line.as_bytes())
            .and_then(|_| stdin.flush())
            .is_err()
        {
            self.state = State::Dead;
            self.last_error = Some("Lost connection to the Python kernel.".into());
        }
    }

    fn busy(&mut self) {
        self.state = State::Running;
        self.ping_sent = None;
    }

    pub fn run_file(&mut self, path: &Path) {
        self.busy();
        let msg = serde_json::json!({ "type": "run_file", "path": path.to_string_lossy() });
        self.send(&msg);
    }

    pub fn run_line(&mut self, text: &str) {
        self.busy();
        let msg = serde_json::json!({ "type": "run_line", "text": text });
        self.send(&msg);
    }

    pub fn run_selection(&mut self, text: &str, filename: &str) {
        self.busy();
        let msg = serde_json::json!({ "type": "run_line", "text": text, "filename": filename });
        self.send(&msg);
    }

    pub fn zoom(&mut self, xlim: [f64; 2], ylim: [f64; 2]) {
        self.busy();
        let msg = serde_json::json!({ "type": "zoom", "xlim": xlim, "ylim": ylim });
        self.send(&msg);
    }

    pub fn complete(&mut self, code: &str, line: u32, column: u32) {
        let msg = serde_json::json!({ "type": "complete", "code": code, "line": line, "column": column });
        self.send(&msg);
    }

    pub fn list_packages(&mut self) {
        let msg = serde_json::json!({ "type": "list_packages" });
        self.send(&msg);
    }

    pub fn get_var(&mut self, name: &str) {
        let msg = serde_json::json!({ "type": "get_var", "name": name });
        self.send(&msg);
    }

    pub fn install_pkg(&mut self, name: &str, version: &str) {
        self.busy();
        let msg = serde_json::json!({
            "type": "install_pkg",
            "name": name,
            "version": version
        });
        self.send(&msg);
    }

    pub fn plot_var(&mut self, name: &str) {
        self.busy();
        let msg = serde_json::json!({ "type": "plot_var", "name": name });
        self.send(&msg);
    }

    pub fn var_code(&mut self, name: &str) {
        let msg = serde_json::json!({ "type": "var_code", "name": name });
        self.send(&msg);
    }

    pub fn parse_doc(&mut self, code: &str) {
        let msg = serde_json::json!({ "type": "parse_doc", "code": code });
        self.send(&msg);
    }

    pub fn run_cell(&mut self, source: &str, widgets: &serde_json::Value) {
        self.busy();
        let msg = serde_json::json!({
            "type": "run_cell",
            "source": source,
            "widgets": widgets
        });
        self.send(&msg);
    }

    pub fn lookup(&mut self, query: &str) {
        let msg = serde_json::json!({ "type": "lookup", "query": query });
        self.send(&msg);
    }

    pub fn list_toolboxes(&mut self) {
        let msg = serde_json::json!({ "type": "list_toolboxes" });
        self.send(&msg);
    }

    pub fn install_toolbox(&mut self, id: &str) {
        self.busy();
        let msg = serde_json::json!({ "type": "install_toolbox", "id": id });
        self.send(&msg);
    }

    pub fn reference(&mut self, query: &str) {
        let msg = serde_json::json!({ "type": "reference", "query": query });
        self.send(&msg);
    }

    pub fn write_lockfile(&mut self) {
        let msg = serde_json::json!({ "type": "write_lockfile" });
        self.send(&msg);
    }

    pub fn set_var(&mut self, name: &str, values: &[Vec<f64>], shape: &[usize]) {
        let msg = serde_json::json!({
            "type": "set_var",
            "name": name,
            "values": values,
            "shape": shape
        });
        self.send(&msg);
    }

    pub fn pip(&mut self, args: &[String]) {
        self.busy();
        let msg = serde_json::json!({ "type": "pip", "args": args });
        self.send(&msg);
    }

    /// Kill the kernel process and start a fresh one (clears variables).
    pub fn restart(&mut self) -> Result<(), String> {
        self.kill_child();
        self.state = State::Running;
        self.start()
    }

    fn kill_child(&mut self) {
        self.stdin = None;
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for KernelBridge {
    fn drop(&mut self) {
        if self.state == State::Idle {
            self.send(&serde_json::json!({ "type": "shutdown" }));
        }
        self.kill_child();
    }
}

fn s(v: &serde_json::Value, key: &str) -> String {
    v.get(key).and_then(|x| x.as_str()).unwrap_or("").to_owned()
}

fn parse_f64_pair(v: &serde_json::Value, key: &str) -> Option<[f64; 2]> {
    let arr = v.get(key)?.as_array()?;
    if arr.len() < 2 {
        return None;
    }
    Some([arr[0].as_f64()?, arr[1].as_f64()?])
}

fn parse_event(line: &str) -> Option<Event> {
    let v: serde_json::Value = serde_json::from_str(line).ok()?;
    let kind = v.get("type")?.as_str()?;
    Some(match kind {
        "ready" => Event::Ready { python: s(&v, "python"), version: s(&v, "version") },
        "stdout" => Event::Stdout(s(&v, "text")),
        "stderr" => Event::Stderr(s(&v, "text")),
        "warning" => Event::Warning(s(&v, "text")),
        "error" => Event::Error {
            file: v.get("file").and_then(|x| x.as_str()).map(str::to_owned),
            line: v.get("line").and_then(|x| x.as_u64()).map(|x| x as u32),
            text: s(&v, "text"),
        },
        "figure" => Event::Figure {
            run_id: v.get("run_id").and_then(|x| x.as_u64()).unwrap_or(0),
            path: s(&v, "path"),
            width: v.get("width").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
            height: v.get("height").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
            xlim: parse_f64_pair(&v, "xlim").unwrap_or([0.0, 1.0]),
            ylim: parse_f64_pair(&v, "ylim").unwrap_or([0.0, 1.0]),
        },
        "completions" => Event::Completions {
            items: serde_json::from_value(v.get("items").cloned().unwrap_or_default()).unwrap_or_default(),
            signature: s(&v, "signature"),
        },
        "packages" => Event::Packages(serde_json::from_value(v.get("packages").cloned().unwrap_or_default()).unwrap_or_default()),
        "egress" => Event::Egress(serde_json::from_value(v.clone()).ok()?),
        "code" => Event::Code(s(&v, "text")),
        "doc" => Event::Doc(serde_json::from_value(v.get("cells").cloned().unwrap_or_default()).unwrap_or_default()),
        "help" => Event::Help {
            query: s(&v, "query"),
            items: serde_json::from_value(v.get("items").cloned().unwrap_or_default()).unwrap_or_default(),
        },
        "toolboxes" => Event::Toolboxes(
            serde_json::from_value(v.get("toolboxes").cloned().unwrap_or_default()).unwrap_or_default(),
        ),
        "reference" => Event::Reference(
            serde_json::from_value(v.get("items").cloned().unwrap_or_default()).unwrap_or_default(),
        ),
        "lockfile" => Event::Lockfile {
            path: s(&v, "path"),
            packages: v.get("packages").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
        },
        "vars" => Event::Vars(serde_json::from_value(v.get("vars").cloned().unwrap_or_default()).unwrap_or_default()),
        "var" => Event::Var(serde_json::from_value(v.clone()).ok()?),
        "done" => Event::Done {
            elapsed_ms: v.get("elapsed_ms").and_then(|x| x.as_f64()).unwrap_or(0.0),
            peak_rss_mb: v.get("peak_rss_mb").and_then(|x| x.as_f64()).unwrap_or(0.0),
        },
        "pong" => Event::Pong,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::thread::sleep;

    fn find_python() -> Option<String> {
        for name in ["python", "python3", "py"] {
            let mut cmd = Command::new(name);
            cmd.args(["-c", "print(1)"]);
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x0800_0000);
            }
            if let Ok(out) = cmd.output() {
                if out.status.success() {
                    return Some(name.to_owned());
                }
            }
        }
        None
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ns_bridge_test_{tag}_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(dir.join("pythonpath/numspace_kernel")).unwrap();
        fs::create_dir_all(dir.join("ws")).unwrap();
        fs::write(dir.join("pythonpath/numspace_kernel/__init__.py"), "").unwrap();
        dir
    }

    fn write_stub(root: &Path, body: &str) {
        fs::write(root.join("pythonpath/numspace_kernel/__main__.py"), body).unwrap();
    }

    const STATEFUL_STUB: &str = r#"import json, os, sys
def send(m):
    sys.stdout.write(json.dumps(m) + "\n")
    sys.stdout.flush()
send({"type": "ready", "python": sys.executable, "version": "3"})
late = open(os.path.join(os.getcwd(), "late.txt")).read().strip()
send({"type": "stdout", "text": late})
for line in sys.stdin:
    m = json.loads(line)
    t = m.get("type")
    if t == "run_line":
        send({"type": "done", "elapsed_ms": 1.0, "peak_rss_mb": 1.0})
    elif t == "ping":
        send({"type": "pong"})
    elif t == "shutdown":
        break
"#;

    const SILENT_STUB: &str = r#"import json, sys
def send(m):
    sys.stdout.write(json.dumps(m) + "\n")
    sys.stdout.flush()
send({"type": "ready", "python": sys.executable, "version": "3"})
for line in sys.stdin:
    m = json.loads(line)
    if m.get("type") == "shutdown":
        break
"#;

    #[test]
    fn state_machine_generation_and_timeout() {
        let Some(python) = find_python() else {
            eprintln!("skipped: no python on PATH");
            return;
        };
        let spec = PythonSpec { program: python, version: "3".into() };

        // Done returns to Idle, and stale events from the old generation are dropped.
        let root = temp_dir("state");
        write_stub(&root, STATEFUL_STUB);
        fs::write(root.join("ws/late.txt"), "old").unwrap();
        let mut bridge =
            KernelBridge::spawn(&spec, &root.join("pythonpath"), &root.join("ws")).unwrap();
        sleep(Duration::from_millis(600));
        fs::write(root.join("ws/late.txt"), "new").unwrap();
        bridge.restart().unwrap();
        sleep(Duration::from_millis(600));
        let events = bridge.poll();
        let stdout_texts: Vec<String> = events
            .iter()
            .filter_map(|e| match e {
                Event::Stdout(t) => Some(t.clone()),
                _ => None,
            })
            .collect();
        assert!(
            stdout_texts.iter().all(|t| t != "old"),
            "stale event kept: {stdout_texts:?}"
        );
        assert!(
            stdout_texts.iter().any(|t| t == "new"),
            "new event missing: {stdout_texts:?}"
        );
        assert_eq!(bridge.state, State::Idle);
        bridge.run_line("1");
        assert_eq!(bridge.state, State::Running);
        sleep(Duration::from_millis(300));
        let events = bridge.poll();
        assert!(events.iter().any(|e| matches!(e, Event::Done { .. })));
        assert_eq!(bridge.state, State::Idle);

        // A silent stub becomes unresponsive after the ping timeout.
        let root2 = temp_dir("silent");
        write_stub(&root2, SILENT_STUB);
        let mut silent =
            KernelBridge::spawn(&spec, &root2.join("pythonpath"), &root2.join("ws")).unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut saw_ready = false;
        while Instant::now() < deadline {
            for ev in silent.poll() {
                if matches!(ev, Event::Ready { .. }) {
                    saw_ready = true;
                }
            }
            silent.tick();
            if saw_ready && silent.unresponsive {
                break;
            }
            sleep(Duration::from_millis(100));
        }
        assert!(saw_ready, "stub did not become ready");
        assert!(silent.unresponsive, "silent stub was not marked unresponsive");

        drop(bridge);
        drop(silent);
        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_dir_all(&root2);
    }
}
