"""NumSpace kernel. One JSON object per line on stdin/stdout."""
import ast
import contextlib
import ctypes
import hashlib
import io
import json
import os
import re
import subprocess
import sys
import tempfile
import threading
import time
import traceback
import types
import warnings
from urllib.parse import urlparse

_out = sys.stdout
_send_lock = threading.Lock()


def send(msg):
    with _send_lock:
        # ASCII JSON so Windows pipes never mangle non-ASCII text (for example the missing-value mark).
        _out.write(json.dumps(msg, ensure_ascii=True) + "\n")
        _out.flush()


DEFAULT_ALLOW = ["pypi.org", "files.pythonhosted.org", "pypi.python.org"]


def _egress_allow():
    path = os.path.join(os.getcwd(), ".numspace", "egress.txt")
    try:
        with open(path, encoding="utf-8") as f:
            allow = [ln.strip().lower() for ln in f if ln.strip() and not ln.startswith("#")]
        if allow:
            return allow
    except OSError:
        pass
    return list(DEFAULT_ALLOW)


def _egress_hosts(args):
    urls, skip = [], False
    for i, a in enumerate(args):
        if skip:
            skip = False
            continue
        if a in ("-i", "--index-url", "--extra-index-url", "-f", "--find-links"):
            if i + 1 < len(args):
                urls.append(args[i + 1])
            skip = True
        elif a.startswith(("--index-url=", "--extra-index-url=", "--find-links=")):
            urls.append(a.split("=", 1)[1])
        elif "://" in a:
            urls.append(a)
    hosts = []
    for u in urls:
        h = (urlparse(u).hostname or "").lower()
        if h and h not in hosts:
            hosts.append(h)
    return hosts or ["pypi.org"]


def egress_check(args):
    """Allow only whitelisted package hosts; log every attempt for the Egress Monitor."""
    allow = _egress_allow()
    action = ("pip " + " ".join(args))[:160]
    # ponytail: gates the app's pip path only; an OS firewall would cover script sockets.
    for a in args:
        if a in ("-r", "--requirement") or a.startswith("--requirement=") or (a.startswith("-r") and not a.startswith("--")):
            send({"type": "egress", "allowed": False, "host": "requirements file",
                  "action": action, "reason": "requirements files can hold any URL"})
            return False, "a requirements file (-r/--requirement)"
    for host in _egress_hosts(args):
        if host in allow:
            send({"type": "egress", "allowed": True, "host": host,
                  "action": action, "reason": "whitelisted"})
        else:
            send({"type": "egress", "allowed": False, "host": host,
                  "action": action, "reason": "not in .numspace/egress.txt"})
            return False, host
    return True, None


def _done(session, start):
    session.busy = False
    send({"type": "done", "elapsed_ms": round((time.perf_counter() - start) * 1000, 1),
          "peak_rss_mb": round(_peak_rss() / 1e6, 1)})


class Session:
    def __init__(self):
        self.globals = {}
        self.baseline = set()
        self.figures = {}
        self._fig_data = {}
        self.busy = False
        self.active_fig = None
        self.active_run_id = 0
        self._next_id = 1
        self.reset()

    def reset(self):
        g = {}
        from . import numpyspace
        sys.modules.setdefault("numpyspace", numpyspace)
        for name in numpyspace.__all__:
            g[name] = getattr(numpyspace, name)
        g["__name__"] = "__main__"
        self.globals = g
        self.baseline = set(g)
        self.figures = {}
        self._fig_data = {}
        self.active_fig = None
        numpyspace._WIDGET_VALUES.clear()
        outdir = os.path.join(tempfile.gettempdir(), "numspace_figures")
        prefix = f"fig_{os.getpid()}_"
        try:
            for fn in os.listdir(outdir):
                if fn.startswith(prefix):
                    os.remove(os.path.join(outdir, fn))
        except OSError:
            pass

    def new_run_id(self):
        run_id = self._next_id
        self._next_id += 1
        return run_id

    def run(self, source, filename, echo=False):
        run_id = self.new_run_id()
        self.active_run_id = run_id
        buf_out, buf_err = io.StringIO(), io.StringIO()
        start = time.perf_counter()
        err = None
        old_stdin = sys.stdin
        sys.stdin = io.StringIO("")
        bare, suppress = None, False
        if echo:
            try:
                tree = ast.parse(source)
                if len(tree.body) == 1 and isinstance(tree.body[0], ast.Expr):
                    bare = tree.body[0].value
                    suppress = source.rstrip().endswith(";")
            except SyntaxError:
                bare = None
        try:
            with warnings.catch_warnings(record=True) as caught:
                warnings.simplefilter("always")
                with contextlib.redirect_stdout(buf_out), contextlib.redirect_stderr(buf_err):
                    try:
                        if bare is not None:
                            expr = ast.Expression(body=bare)
                            ast.fix_missing_locations(expr)
                            val = eval(compile(expr, filename, "eval"), self.globals)
                            if val is not None:
                                self.globals["ans"] = val
                                if not suppress:
                                    buf_out.write(repr(val) + "\n")
                        else:
                            code = compile(source, filename, "exec")
                            exec(code, self.globals)
                    except BaseException:
                        err = self._error(filename)
        finally:
            sys.stdin = old_stdin
        elapsed = (time.perf_counter() - start) * 1000
        if buf_out.getvalue():
            send({"type": "stdout", "text": buf_out.getvalue()})
        if buf_err.getvalue():
            send({"type": "stderr", "text": buf_err.getvalue()})
        for w in caught:
            send({"type": "warning", "text": warnings.formatwarning(
                w.message, w.category, w.filename, w.lineno, None).strip()})
        if err:
            send(err)
        self._emit_figures(run_id)
        send({"type": "vars", "vars": self._vars()})
        self.busy = False
        send({"type": "done", "elapsed_ms": round(elapsed, 1),
              "peak_rss_mb": round(_peak_rss() / 1e6, 1)})

    def _error(self, filename):
        tb = traceback.extract_tb(sys.exc_info()[2])
        line, where = None, filename
        user = [f for f in tb if f.filename == filename]
        if not user:
            user = [f for f in tb if f.filename not in _KERNEL_FILES]
        if user:
            where, line = user[-1].filename, user[-1].lineno
        last = traceback.format_exception_only(sys.exc_info()[0], sys.exc_info()[1])[-1].strip()
        return {"type": "error", "file": where, "line": line, "text": last}

    def _emit_figures(self, run_id):
        if "matplotlib.pyplot" not in sys.modules:
            return
        plt = sys.modules["matplotlib.pyplot"]
        outdir = os.path.join(tempfile.gettempdir(), "numspace_figures")
        os.makedirs(outdir, exist_ok=True)
        for num in plt.get_fignums():
            fig = plt.figure(num)
            if not fig.axes:
                continue
            path = os.path.join(outdir, f"fig_{os.getpid()}_{num}_{run_id}.png")
            fig.savefig(path, dpi=100)
            with open(path, "rb") as f:
                data = f.read()
            if self._fig_data.get(num) == data:
                continue
            self._fig_data[num] = data
            self.active_fig = num
            ax = fig.axes[0]
            w, h = (int(round(v)) for v in fig.get_size_inches() * 100)
            meta = {"type": "figure", "run_id": run_id, "path": path, "width": w, "height": h,
                    "xlim": [float(v) for v in ax.get_xlim()],
                    "ylim": [float(v) for v in ax.get_ylim()]}
            self.figures[run_id] = meta
            send(meta)

    def set_limits(self, xlim, ylim):
        if "matplotlib.pyplot" not in sys.modules:
            return
        plt = sys.modules["matplotlib.pyplot"]
        nums = plt.get_fignums()
        if not nums:
            return
        num = self.active_fig if self.active_fig in nums else nums[-1]
        fig = plt.figure(num)
        for ax in fig.axes:
            if xlim:
                ax.set_xlim(float(xlim[0]), float(xlim[1]))
            if ylim:
                ax.set_ylim(float(ylim[0]), float(ylim[1]))
        self.active_fig = num
        self._fig_data.pop(num, None)
        self._emit_figures(self.active_run_id or self.new_run_id())

    def _vars(self):
        out = []
        for name, val in self.globals.items():
            if name.startswith("_") or name in self.baseline:
                continue
            if isinstance(val, (types.ModuleType, types.FunctionType, type)):
                continue
            if _is_tall(val):
                ncols = len(val.columns) if hasattr(val, "columns") else "?"
                shape = f"tall ({getattr(val, 'npartitions', '?')} partitions, {ncols} cols)"
                cols = [str(c) for c in list(getattr(val, "columns", []))[:8]]
                preview = f"tall datastore: columns {', '.join(cols)}"
            else:
                shape = getattr(val, "shape", None)
                if shape is None:
                    shape = str(len(val)) if hasattr(val, "__len__") else "scalar"
                else:
                    shape = "x".join(str(s) for s in shape) if shape else "scalar"
                try:
                    preview = repr(val).replace("\n", " ")[:120]
                except Exception:
                    preview = "<unprintable>"
            columns, rows = self._table(val)
            column_sparks = _column_sparks(val)
            stats, spark = _summary(val)
            out.append({"name": name, "shape": shape, "type": type(val).__name__,
                        "preview": preview, "columns": columns, "rows": rows,
                        "column_sparks": column_sparks,
                        "stats": stats, "spark": spark})
        return out

    @staticmethod
    def _grid(val):
        """Rows and shape for a real numeric 1D/2D value, else None."""
        import numpy as np
        if isinstance(val, (bool, np.bool_)):
            return None
        if isinstance(val, (complex, np.complexfloating)):
            return None
        if isinstance(val, (int, float, np.integer, np.floating)):
            return [[val]], []
        if isinstance(val, np.ndarray):
            if val.ndim not in (1, 2) or val.dtype.kind not in "iuf":
                return None
            arr = val
        elif isinstance(val, (list, tuple)) and val:
            try:
                arr = np.asarray(val)
            except Exception:
                return None
            if arr.ndim not in (1, 2) or arr.dtype.kind not in "iuf":
                return None
        else:
            return None
        if arr.ndim == 1:
            return [[v] for v in arr.tolist()], [int(arr.shape[0])]
        return arr.tolist(), [int(v) for v in arr.shape]

    def get_var(self, name):
        exists = name in self.globals
        val = self.globals.get(name)
        try:
            preview = repr(val).replace("\n", " ")[:120]
        except Exception:
            preview = "<unprintable>"
        grid = self._grid(val) if exists else None
        rows, shape, editable, truncated = [], [], False, False
        if grid is not None:
            all_rows, shape = grid
            if sum(len(r) for r in all_rows) <= 10000:
                rows, editable = all_rows, True
            else:
                truncated = True
        send({"type": "var", "name": name,
              "var_type": type(val).__name__ if exists else "",
              "shape": shape, "rows": rows, "editable": editable,
              "truncated": truncated, "preview": preview})

    def set_var(self, name, values, shape):
        import numpy as np
        if name not in self.globals:
            return
        old = self.globals[name]
        flat = [x for row in values for x in row]
        if not flat:
            return
        try:
            arr = np.array(flat, dtype=float)
            if shape and len(shape) == 2:
                arr = arr.reshape(int(shape[0]), int(shape[1]))
            elif shape and len(shape) == 1:
                arr = arr.reshape(int(shape[0]))
            if isinstance(old, np.ndarray):
                arr = arr.reshape(old.shape)
                if old.dtype.kind in "iu" and np.all(np.equal(np.mod(arr, 1), 0)):
                    arr = arr.astype(old.dtype)
                elif old.dtype.kind == "f":
                    arr = arr.astype(old.dtype)
                self.globals[name] = arr
            elif isinstance(old, (list, tuple)):
                data = arr.tolist()
                if isinstance(old, tuple):
                    data = tuple(tuple(r) for r in data) if arr.ndim == 2 else tuple(data)
                self.globals[name] = data
            elif isinstance(old, (int, float, np.integer, np.floating)):
                v = arr.ravel()[0]
                if isinstance(old, (int, np.integer)) and float(v).is_integer():
                    self.globals[name] = int(v)
                else:
                    self.globals[name] = float(v)
            else:
                self.globals[name] = arr
        except Exception:
            return
        send({"type": "vars", "vars": self._vars()})

    def plot_var(self, name):
        """Plot a variable from the Variables pane into the figure pane."""
        if name not in self.globals:
            send({"type": "error", "file": None, "line": None, "text": f"No variable {name}."})
            return
        val = self.globals[name]
        import numpy as np
        from . import numpyspace
        try:
            plt = numpyspace._plt()
            plt.figure()
            plt.clf()
            if hasattr(val, "columns"):
                for c in list(val.columns)[:5]:
                    plt.plot(val[c].to_numpy(), label=str(c))
                plt.legend()
            else:
                a = np.asarray(val, dtype=float)
                if a.ndim <= 1 or 1 in a.shape:
                    plt.plot(a.ravel())
                elif a.ndim == 2:
                    plt.imshow(a, aspect="auto")
                else:
                    plt.plot(a.ravel())
        except Exception as e:
            send({"type": "error", "file": None, "line": None, "text": str(e)})
            return
        run_id = self.new_run_id()
        self.active_run_id = run_id
        self._emit_figures(run_id)

    def var_code(self, name):
        """Return an assignment line for a variable, for edit-as-code."""
        if name not in self.globals:
            return
        val = self.globals[name]
        try:
            import numpy as np
            if isinstance(val, np.ndarray):
                text = f"{name} = np.array({val.tolist()!r})"
                if val.dtype.kind in "iuf":
                    text = f"{name} = np.array({val.tolist()!r}, dtype={val.dtype})"
            else:
                text = f"{name} = {val!r}"
        except Exception:
            text = f"{name} = {val!r}"
        send({"type": "code", "text": text[:16000]})

    @staticmethod
    def _table(val, max_rows=20, max_cols=10):
        """Small table for the variable viewer: header plus up to max_rows rows."""
        try:
            if _is_tall(val) and hasattr(val, "head"):
                val = val.head(max_rows)
            if type(val).__name__ == "DataFrame":
                cols = [str(c) for c in list(val.columns)[:max_cols]]
                rows = [[_fmt_cell(v) for v in r[:max_cols]]
                        for r in val.head(max_rows).itertuples(index=False, name=None)]
                return cols, rows
            if isinstance(val, _np.ndarray) and val.ndim >= 1 and val.dtype.kind not in "UO":
                if val.ndim == 1:
                    return ["value"], [[_fmt_cell(v)] for v in val[:max_rows]]
                if val.ndim == 2:
                    cols = [str(i) for i in range(min(val.shape[1], max_cols))]
                    rows = [[_fmt_cell(v) for v in r[:max_cols]] for r in val[:max_rows]]
                    return cols, rows
            if isinstance(val, (list, tuple)) and val and all(isinstance(x, (int, float, bool, _np.number)) for x in val[:10]):
                return ["value"], [[_fmt_cell(v)] for v in val[:max_rows]]
        except Exception:
            pass
        return [], []


def _numeric_values(val):
    try:
        import numpy as np
        if isinstance(val, (bool, np.bool_, complex, np.complexfloating)):
            return None
        if isinstance(val, (int, float, np.integer, np.floating)):
            return np.array([float(val)])
        if isinstance(val, np.ndarray):
            if val.ndim == 0 or val.dtype.kind not in "iuf":
                return None
            arr = val
        elif isinstance(val, (list, tuple)) and val:
            arr = np.asarray(val)
            if arr.dtype.kind not in "iuf":
                return None
        else:
            return None
        return arr.ravel()
    except Exception:
        return None


def _is_tall(val):
    """True for lazy dask-style collections (DataFrame or array)."""
    return hasattr(val, "npartitions") and hasattr(val, "compute")


def _spark(finite):
    import numpy as np
    n = finite.size
    if n <= 40:
        return [round(float(x), 6) for x in finite]
    edges = np.linspace(0, n, 41).astype(int)
    return [round(float(finite[edges[i]:edges[i + 1]].mean()), 6) for i in range(40)]


def _sample(arr, limit=100000):
    """Strided view of at most about `limit` values, so big arrays are not copied whole."""
    step = max(1, arr.size // limit)
    return arr[::step]


def _summary(val):
    """Summary statistics and a 40-point sparkline for numeric values."""
    import numpy as np
    arr = _numeric_values(val)
    if arr is None or arr.size == 0:
        return "", []
    sample = _sample(arr).astype(float, copy=False)
    finite = sample[np.isfinite(sample)]
    if finite.size == 0:
        return "", []
    stats = (f"min {finite.min():.4g}  max {finite.max():.4g}  "
             f"mean {finite.mean():.4g}  std {finite.std():.4g}")
    return stats, _spark(finite)


def _column_sparks(val, max_cols=10):
    """Small per-column sparklines for table headers."""
    try:
        import numpy as np
        if _is_tall(val) and hasattr(val, "head"):
            val = val.head(200)
        out = []
        if type(val).__name__ == "DataFrame":
            for c in list(val.columns)[:max_cols]:
                arr = _numeric_values(val[c].to_numpy())
                if arr is None:
                    out.append([])
                else:
                    arr = _sample(arr)
                    finite = arr[np.isfinite(arr)]
                    out.append(_spark(finite) if finite.size else [])
            return out
        if isinstance(val, _np.ndarray) and val.ndim == 2:
            for j in range(min(val.shape[1], max_cols)):
                if val[:, j].dtype.kind in "iuf":
                    arr = np.asarray(val[:200, j], dtype=float).ravel()
                    finite = arr[np.isfinite(arr)]
                    out.append(_spark(finite) if finite.size else [])
                else:
                    out.append([])
            return out
    except Exception:
        pass
    return []


def _fmt_cell(v):
    try:
        if v is None:
            return "—"
        import pandas as pd
        if pd.isna(v):
            return "—"
    except Exception:
        pass
    return _fmt(v)


def _fmt(v):
    try:
        return np_format(v)
    except Exception:
        return str(v)


def np_format(v):
    import numpy as np
    if isinstance(v, float):
        return f"{v:.6g}"
    if isinstance(v, np.floating):
        return f"{float(v):.6g}"
    return str(v)


try:
    import numpy as _np
except Exception:  # numpy is optional for the kernel start
    _np = None


_KERNEL_FILES = {os.path.abspath(f) for f in (__file__,)}
try:
    from . import numpyspace as _ns
    _KERNEL_FILES.add(os.path.abspath(_ns.__file__))
except Exception:
    pass


def _peak_rss():
    if os.name == "nt":
        try:
            class PMC(ctypes.Structure):
                _fields_ = [("cb", ctypes.c_ulong), ("PageFaultCount", ctypes.c_ulong),
                            ("PeakWorkingSetSize", ctypes.c_size_t),
                            ("WorkingSetSize", ctypes.c_size_t),
                            ("QuotaPeakPagedPoolUsage", ctypes.c_size_t),
                            ("QuotaPagedPoolUsage", ctypes.c_size_t),
                            ("QuotaPeakNonPagedPoolUsage", ctypes.c_size_t),
                            ("QuotaNonPagedPoolUsage", ctypes.c_size_t),
                            ("PagefileUsage", ctypes.c_size_t),
                            ("PeakPagefileUsage", ctypes.c_size_t)]
            pmc = PMC()
            pmc.cb = ctypes.sizeof(PMC)
            h = ctypes.windll.kernel32.GetCurrentProcess()
            ctypes.windll.psapi.GetProcessMemoryInfo(
                ctypes.c_void_p(h), ctypes.byref(pmc), pmc.cb)
            return pmc.PeakWorkingSetSize
        except Exception:
            pass
    import resource
    return resource.getrusage(resource.RUSAGE_SELF).ru_maxrss * 1024


def _pip_run(args):
    """Run pip, relay its output to the window, return the exit code."""
    proc = subprocess.Popen([sys.executable, "-m", "pip", *args],
                            stdin=subprocess.DEVNULL,
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    for line in proc.stdout:
        send({"type": "stdout", "text": line})
    return proc.wait()


def run_pip(args, session):
    start = time.perf_counter()
    if args and args[0] in ("install", "download", "wheel"):
        ok, host = egress_check(args)
        if not ok:
            send({"type": "error", "file": None, "line": None,
                  "text": f"Blocked: {host} is not an approved package index. "
                          "Add it to .numspace/egress.txt to allow it."})
            _done(session, start)
            return
    code = _pip_run(args)
    if code:
        send({"type": "stderr", "text": f"pip exited with code {code}\n"})
    _done(session, start)


def _lock_path():
    return os.path.join(os.getcwd(), ".numspace", "packages.lock")


def _load_lock():
    try:
        with open(_lock_path(), encoding="utf-8") as f:
            data = json.load(f)
        return data if isinstance(data, list) else []
    except Exception:
        return []


def _save_lock(entries):
    os.makedirs(os.path.dirname(_lock_path()), exist_ok=True)
    with open(_lock_path(), "w", encoding="utf-8") as f:
        json.dump(sorted(entries, key=lambda e: e["name"].lower()), f, indent=2)


def _sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def write_lockfile():
    """Write .numspace/environment.lock with exact versions and verified checksums."""
    cache = os.path.join(os.getcwd(), ".numspace", "wheels")
    pkgs = []
    for e in _load_lock():
        fname = e.get("file", "")
        path = os.path.join(cache, fname)
        if not fname or not os.path.isfile(path):
            continue
        sha = _sha256(path)
        if e.get("sha256") and sha != e["sha256"]:
            send({"type": "error", "file": None, "line": None,
                  "text": f"Cached wheel changed: {fname}"})
            continue
        pkgs.append({"name": e.get("name", ""), "version": e.get("version", ""),
                     "sha256": sha, "file": fname})
    lock_path = os.path.join(os.getcwd(), ".numspace", "environment.lock")
    os.makedirs(os.path.dirname(lock_path), exist_ok=True)
    data = {"format": "numspace-lock", "version": 1,
            "python": sys.version.split()[0], "packages": pkgs}
    with open(lock_path, "w", encoding="utf-8") as f:
        json.dump(data, f, indent=2, sort_keys=True)
    send({"type": "lockfile", "path": lock_path, "packages": len(pkgs)})


def _file_version(filename):
    base = os.path.basename(filename)
    for ext in (".whl", ".tar.gz", ".zip", ".tar.bz2"):
        if base.endswith(ext):
            base = base[:-len(ext)]
            break
    parts = base.split("-")
    return parts[1] if len(parts) > 1 else base


# 1:1 Python equivalents for MATLAB toolboxes. No account: only pip, pinned and checked.
TOOLBOXES = [
    {"id": "signal", "name": "Signal", "note": "Filter design, filtering, and spectral analysis.",
     "functions": ["butter", "filtfilt", "fft", "ifft", "freqz"],
     "packages": ["scipy"]},
    {"id": "image", "name": "Image", "note": "Read, resize, filter and display images.",
     "functions": ["imread", "imshow", "rgb2gray", "imresize", "edge"],
     "packages": ["scikit-image", "opencv-python", "Pillow"]},
    {"id": "control", "name": "Control systems", "note": "Transfer functions, state space, step and frequency response.",
     "functions": ["tf", "ss", "step", "bode", "nyquist"],
     "packages": ["control"]},
    {"id": "stats", "name": "Statistics and ML", "note": "Tests, regression, and machine learning.",
     "functions": ["ttest", "regress", "fitlm", "fitrlinear", "kmeans"],
     "packages": ["scipy", "scikit-learn", "statsmodels"]},
    {"id": "symbolic", "name": "Symbolic maths", "note": "Symbolic variables, calculus and algebra.",
     "functions": ["syms", "diff", "int", "solve", "simplify"],
     "packages": ["sympy"]},
    {"id": "wavelets", "name": "Wavelets", "note": "Discrete and continuous wavelet transforms.",
     "functions": ["wavedec", "waverec", "cwt", "dwt"],
     "packages": ["PyWavelets"]},
    {"id": "optim", "name": "Optimisation and curve fitting", "note": "Minimise functions and fit curves with bounds.",
     "functions": ["fminsearch", "fmincon", "lsqcurvefit"],
     "packages": ["scipy", "lmfit"]},
]


def _pkg_version(name):
    from importlib import metadata
    try:
        return metadata.version(name)
    except Exception:
        return ""


def toolbox_status():
    """Catalogue plus installed version and offline-cache state for each package."""
    cache = os.path.join(os.getcwd(), ".numspace", "wheels")
    lock = {e.get("name", "").lower(): e for e in _load_lock()}
    out = []
    for t in TOOLBOXES:
        pkgs = []
        for name in t["packages"]:
            entry = lock.get(name.lower())
            cached = bool(entry and os.path.isfile(os.path.join(cache, entry.get("file", ""))))
            pkgs.append({"name": name, "version": _pkg_version(name), "cached": cached})
        out.append({"id": t["id"], "name": t["name"], "note": t["note"],
                    "functions": t["functions"], "packages": pkgs})
    return out


def reference(query=""):
    """Signatures, examples and MATLAB notes for the helpers, for the Reference pane."""
    import inspect
    from . import numpyspace
    q = (query or "").strip().lower()
    items = []
    for name in numpyspace.__all__:
        fn = getattr(numpyspace, name, None)
        if not callable(fn):
            continue
        meta = numpyspace._REFERENCE.get(name, {})
        doc = (inspect.getdoc(fn) or "").splitlines()[0] if inspect.getdoc(fn) else ""
        hay = " ".join([name, str(meta.get("matlab", "")), str(meta.get("example", "")), doc]).lower()
        if q and q not in hay:
            continue
        try:
            sig = f"{name}{inspect.signature(fn)}"
        except Exception:
            sig = name
        items.append({"name": name, "signature": sig, "doc": doc,
                      "matlab": meta.get("matlab", ""), "example": meta.get("example", ""),
                      "note": meta.get("note", "")})
    items.sort(key=lambda x: x["name"].lower())
    return items


def run_install(name, version, session):
    """Download one pinned package, check its SHA-256, cache it, then install offline."""
    start = time.perf_counter()
    _install(name, version)
    _done(session, start)


def run_toolbox(tid, session):
    """Install every missing package of one toolbox, one pinned package at a time."""
    start = time.perf_counter()
    box = next((t for t in TOOLBOXES if t["id"] == tid), None)
    if not box:
        send({"type": "error", "file": None, "line": None, "text": f"Unknown toolbox {tid}."})
        _done(session, start)
        return
    missing = [p for p in box["packages"] if not _pkg_version(p)]
    if not missing:
        send({"type": "stdout", "text": f"{box['name']} toolbox is already installed.\n"})
    for name in missing:
        _install(name, "")
    send({"type": "toolboxes", "toolboxes": toolbox_status()})
    _done(session, start)


def _norm_name(name):
    return re.sub(r"[-_.]+", "_", name.lower())


def _matches_pkg(name, fname):
    """True when a wheel or sdist filename belongs to package `name`."""
    low = fname.lower()
    norm = _norm_name(name)
    if low.endswith(".whl"):
        return _norm_name(low.split("-", 1)[0]) == norm
    return _norm_name(low).startswith(norm + "_")


def _install(name, version):
    """Download, SHA-256 check, cache, then install one package offline. True on success."""
    if not re.fullmatch(r"[A-Za-z0-9_.-]+", name or ""):
        send({"type": "error", "file": None, "line": None, "text": "Bad package name."})
        return False
    cache = os.path.join(os.getcwd(), ".numspace", "wheels")
    os.makedirs(cache, exist_ok=True)
    lock = _load_lock()
    entry = next((e for e in lock
                  if e.get("name", "").lower() == name.lower()
                  and (not version or e.get("version") == version)), None)
    target = None
    if entry:
        cand = os.path.join(cache, entry.get("file", ""))
        if os.path.isfile(cand) and _sha256(cand) == entry.get("sha256"):
            target = cand
    if target is None:
        spec = f"{name}=={version}" if version else name
        ok, host = egress_check(["download", spec])
        if not ok:
            send({"type": "error", "file": None, "line": None,
                  "text": f"Blocked: {host} is not an approved package index."})
            return False
        if _pip_run(["download", "--no-deps", "--dest", cache, spec]):
            send({"type": "stderr", "text": "pip download failed\n"})
            return False
        files = [os.path.join(cache, f) for f in os.listdir(cache)
                 if _matches_pkg(name, f)]
        files.sort(key=os.path.getmtime)
        if not files:
            send({"type": "error", "file": None, "line": None,
                  "text": f"No file downloaded for {name}."})
            return False
        target = files[-1]
        fname = os.path.basename(target)
        entry = {"name": name, "version": version or _file_version(fname),
                 "sha256": _sha256(target), "file": fname}
        lock = [e for e in lock if e.get("name", "").lower() != name.lower()] + [entry]
        _save_lock(lock)
    # ponytail: installs the pinned package from cache; deps come from base or cache.
    if _pip_run(["install", "--no-index", "--find-links", cache, target]):
        send({"type": "stderr", "text": "pip install failed\n"})
        return False
    send({"type": "stdout", "text":
          f"Installed {entry['name']} {entry['version']} (sha256 {entry['sha256'][:12]}...)\n"})
    return True


def lookup(session, query):
    """Search numpyspace helpers and session callables for the Desktop Search box."""
    import inspect
    from . import numpyspace
    q = (query or "").strip().lower()
    seen, items = {}, []
    sources = [(n, getattr(numpyspace, n)) for n in numpyspace.__all__
               if callable(getattr(numpyspace, n))]
    sources += [(n, v) for n, v in session.globals.items()
                if callable(v) and not n.startswith("_")]
    for name, fn in sources:
        if name in seen:
            continue
        seen[name] = True
        try:
            doc = (inspect.getdoc(fn) or "").splitlines()
        except Exception:
            doc = []
        summary = doc[0] if doc else ""
        if q and q not in name.lower() and q not in summary.lower():
            continue
        try:
            sig = f"{name}{inspect.signature(fn)}"
        except Exception:
            sig = name
        items.append({"name": name, "signature": sig, "doc": summary})
    items.sort(key=lambda x: x["name"].lower())
    send({"type": "help", "query": query, "items": items[:30]})


def list_packages():
    from importlib import metadata
    out = []
    try:
        for d in metadata.distributions():
            name = d.metadata.get("Name") if d.metadata else None
            if name:
                out.append({"name": name, "version": d.version or ""})
    except Exception:
        pass
    out.sort(key=lambda p: p["name"].lower())
    return out


def completions(session, code, line, column):
    import re
    from inspect import signature as _sig

    items, signature = [], ""
    lines = code.split("\n")
    before = lines[line - 1][:column] if 0 < line <= len(lines) else ""
    # Session helper and variable signatures (plot, ode45, read_csv, ...).
    call = re.search(r"([A-Za-z_][A-Za-z0-9_]*)\s*\([^()]*$", before)
    if call:
        target = session.globals.get(call.group(1))
        if callable(target):
            try:
                signature = f"{call.group(1)}{_sig(target)}"
            except Exception:
                pass
    try:
        import jedi
        script = jedi.Script(code=code)
        if not signature:
            try:
                sigs = script.get_signatures(line, column)
                if sigs:
                    signature = sigs[0].to_string()
            except Exception:
                pass
        for c in script.complete(line, column)[:40]:
            detail = c.description or c.type or ""
            try:
                sigs = c.get_signatures()
                if sigs:
                    detail = sigs[0].to_string()
            except Exception:
                pass
            try:
                doc = (c.docstring() or "").strip().splitlines()[0][:100]
            except Exception:
                doc = ""
            items.append({"name": c.name, "type": c.type or "",
                          "detail": detail, "doc": doc})
    except Exception:
        pass
    word = re.search(r"[A-Za-z_][A-Za-z0-9_]*$", before)
    prefix = word.group(0) if word else ""
    is_attr = bool(word) and word.start() > 0 and before[word.start() - 1] == "."
    if not is_attr:
        if not prefix and not items:
            import builtins
            import keyword
            for n in sorted(set(session.globals) | set(dir(builtins)) | set(keyword.kwlist)):
                if not n.startswith("_"):
                    items.append({"name": n, "type": "word", "detail": "", "doc": ""})
        else:
            have = {i["name"] for i in items}
            for name in sorted(session.globals):
                if name in have or name.startswith("_") or not name.startswith(prefix):
                    continue
                val = session.globals[name]
                kind = type(val).__name__
                detail = kind
                if callable(val):
                    try:
                        detail = f"{name}{_sig(val)}"
                    except Exception:
                        pass
                items.insert(0, {"name": name, "type": "session",
                                 "detail": detail, "doc": ""})
    return items[:50], signature


def _lit(node, default=None):
    try:
        return ast.literal_eval(node)
    except Exception:
        return default


def _widgets(source):
    """Find slider/dropdown/button calls in a cell for the Live view."""
    try:
        tree = ast.parse(source)
    except SyntaxError:
        return []

    def arg(call, pos, name=None, default=None):
        if len(call.args) > pos:
            return _lit(call.args[pos], default)
        for kw in call.keywords:
            if kw.arg == name:
                return _lit(kw.value, default)
        return default

    found = []
    for node in ast.walk(tree):
        if not isinstance(node, ast.Call) or not isinstance(node.func, ast.Name):
            continue
        kind = node.func.id
        if kind not in ("slider", "dropdown", "button"):
            continue
        name = arg(node, 0, "name")
        if not isinstance(name, str) or not name:
            continue
        w = {"kind": kind, "name": name, "min": 0.0, "max": 0.0, "step": 0.0,
             "value": 0.0, "options": [], "choice": "", "label": str(name)}
        if kind == "slider":
            try:
                lo, hi = float(arg(node, 1, "lo", 0.0)), float(arg(node, 2, "hi", 1.0))
            except Exception:
                lo, hi = 0.0, 1.0
            val = arg(node, 3, "value")
            step = arg(node, 4, "step")
            try:
                val = float(lo if val is None else val)
                step = float((hi - lo) / 100.0 if step is None else step)
            except Exception:
                val, step = lo, (hi - lo) / 100.0
            w.update({"min": lo, "max": hi, "value": val, "step": step,
                      "label": str(arg(node, 5, "label") or name)})
        elif kind == "dropdown":
            opts = arg(node, 1, "options", []) or []
            opts = [str(o) for o in opts] if isinstance(opts, (list, tuple)) else []
            val = arg(node, 2, "value")
            choice = str(val) if val is not None and str(val) in opts else (opts[0] if opts else "")
            w.update({"options": opts, "choice": choice,
                      "label": str(arg(node, 3, "label") or name)})
        else:
            w.update({"label": str(arg(node, 1, "label") or name)})
        found.append(w)
    return found


def parse_doc(code):
    """Split a script on `# %%` lines into cells; markdown cells become text."""
    raw = []
    for line in (code or "").splitlines(keepends=True):
        if line.lstrip().startswith("# %%"):
            kind = "markdown" if "markdown" in line.lower() else "code"
            raw.append({"header": line.rstrip("\r\n"), "kind": kind, "source": ""})
        else:
            if not raw:
                raw.append({"header": "", "kind": "code", "source": ""})
            raw[-1]["source"] += line
    cells = []
    for i, c in enumerate(raw):
        text, widgets = "", []
        if c["kind"] == "markdown":
            body = []
            for ln in c["source"].splitlines():
                s = ln.lstrip()
                if s.startswith("# "):
                    body.append(s[2:])
                elif s == "#":
                    body.append("")
                else:
                    body.append(ln)
            text = "\n".join(body).strip("\n")
        else:
            widgets = _widgets(c["source"])
        cells.append({"index": i, "header": c["header"], "kind": c["kind"],
                      "source": c["source"], "text": text, "widgets": widgets})
    return cells


def start_job(session, msg):
    session.busy = True
    kind = msg.get("type")
    try:
        from . import numpyspace
        if kind in ("run_file", "run_line"):
            numpyspace._WIDGET_VALUES.clear()
        if kind == "run_file":
            path = msg["path"]
            try:
                with open(path, encoding="utf-8") as f:
                    src = f.read()
            except Exception as e:
                send({"type": "error", "file": path, "line": None, "text": str(e)})
                session.busy = False
                send({"type": "done", "elapsed_ms": 0,
                      "peak_rss_mb": round(_peak_rss() / 1e6, 1)})
                return
            session.run(src, path)
        elif kind == "run_line":
            session.run(msg.get("text", ""), msg.get("filename") or "<console>", echo=True)
        elif kind == "run_cell":
            numpyspace._WIDGET_VALUES.update(msg.get("widgets") or {})
            session.run(msg.get("source", ""), msg.get("filename") or "<cell>")
        elif kind == "pip":
            run_pip(msg.get("args", []), session)
        elif kind == "install_pkg":
            run_install(msg.get("name", ""), msg.get("version", ""), session)
        elif kind == "install_toolbox":
            run_toolbox(msg.get("id", ""), session)
    except BaseException as e:
        send({"type": "error", "file": None, "line": None, "text": str(e)})
        session.busy = False
        send({"type": "done", "elapsed_ms": 0,
              "peak_rss_mb": round(_peak_rss() / 1e6, 1)})
    finally:
        session.busy = False


def main():
    global _out
    session = Session()
    send({"type": "ready", "python": sys.executable, "version": sys.version.split()[0]})
    for raw in sys.stdin:
        raw = raw.strip()
        if not raw:
            continue
        try:
            msg = json.loads(raw)
        except Exception:
            send({"type": "error", "file": None, "line": None, "text": f"bad message: {raw[:80]}"})
            continue
        kind = msg.get("type")
        try:
            if kind in ("run_file", "run_line", "run_cell", "pip", "install_pkg", "install_toolbox"):
                start_job(session, msg)
            elif kind == "parse_doc":
                send({"type": "doc", "cells": parse_doc(msg.get("code", ""))})
            elif kind == "plot_var":
                if not session.busy:
                    start = time.perf_counter()
                    session.plot_var(msg.get("name", ""))
                    _done(session, start)
            elif kind == "var_code":
                session.var_code(msg.get("name", ""))
            elif kind == "lookup":
                lookup(session, msg.get("query", ""))
            elif kind == "list_toolboxes":
                send({"type": "toolboxes", "toolboxes": toolbox_status()})
            elif kind == "write_lockfile":
                write_lockfile()
            elif kind == "reference":
                send({"type": "reference", "items": reference(msg.get("query", ""))})
            elif kind == "zoom":
                if not session.busy:
                    session.set_limits(msg.get("xlim"), msg.get("ylim"))
                    send({"type": "done", "elapsed_ms": 0, "peak_rss_mb": round(_peak_rss() / 1e6, 1)})
            elif kind == "complete":
                items, sig = completions(session, msg.get("code", ""),
                                         int(msg.get("line", 1)), int(msg.get("column", 0)))
                send({"type": "completions", "items": items, "signature": sig})
            elif kind == "list_packages":
                send({"type": "packages", "packages": list_packages()})
            elif kind == "restart":
                session.reset()
                send({"type": "ready", "python": sys.executable, "version": sys.version.split()[0]})
            elif kind == "shutdown":
                break
            elif kind == "get_vars":
                send({"type": "vars", "vars": session._vars()})
            elif kind == "get_var":
                session.get_var(msg.get("name", ""))
            elif kind == "set_var":
                session.set_var(msg.get("name", ""), msg.get("values") or [],
                                msg.get("shape") or [])
            elif kind == "get_figure":
                fig = session.figures.get(msg.get("run_id"))
                if fig:
                    send(fig)
            elif kind == "ping":
                send({"type": "pong"})
        except Exception as e:
            send({"type": "error", "file": None, "line": None, "text": str(e)})


if __name__ == "__main__":
    main()
