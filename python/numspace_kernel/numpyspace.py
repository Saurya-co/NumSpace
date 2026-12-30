"""MATLAB-style helpers for NumSpace. 0-based indices, plain Python."""
import numpy as np


def _mpl_agg():
    # Loaded on first plot so the kernel starts without matplotlib installed.
    import matplotlib as m
    m.use("Agg")


def _shape(shape):
    return tuple(shape[0]) if len(shape) == 1 and isinstance(shape[0], (tuple, list)) else tuple(shape)


def zeros(*shape, dtype=float):
    return np.zeros(_shape(shape), dtype)


def ones(*shape, dtype=float):
    return np.ones(_shape(shape), dtype)


def eye(n, m=None, dtype=float):
    return np.eye(n, m, dtype=dtype)


def rand(*shape):
    return np.random.rand(*_shape(shape))


def randn(*shape):
    return np.random.randn(*_shape(shape))


def linspace(a, b, n=100):
    return np.linspace(a, b, n)


def logspace(a, b, n=50):
    return np.logspace(a, b, n)


def arange(*args):
    return np.arange(*args)


def meshgrid(x, y=None, indexing="xy"):
    return np.meshgrid(x, y, indexing=indexing)


def reshape(a, *shape):
    return np.reshape(a, _shape(shape))


def diag(v, k=0):
    return np.diag(v, k=k)


def triu(a, k=0):
    return np.triu(a, k)


def tril(a, k=0):
    return np.tril(a, k)


def magic(n):
    """Magic square like MATLAB magic(n)."""
    n = int(n)
    if n < 1:
        raise ValueError("n must be a positive integer")
    if n == 2:
        raise ValueError("magic(2) does not exist")
    if n % 2 == 1:
        m = np.zeros((n, n), dtype=int)
        i, j = 0, n // 2
        for k in range(1, n * n + 1):
            m[i, j] = k
            ni, nj = (i - 1) % n, (j + 1) % n
            if m[ni, nj]:
                i = (i + 1) % n
            else:
                i, j = ni, nj
        return m
    if n % 4 == 0:
        m = np.arange(1, n * n + 1).reshape(n, n)
        for i in range(n):
            for j in range(n):
                if i % 4 == j % 4 or (i % 4 + j % 4) == 3:
                    m[i, j] = n * n + 1 - m[i, j]
        return m
    # Singly even (4k+2): Strachey method.
    half = n // 2
    a = magic(half)
    sq = np.block([[a, a + 2 * half * half], [a + 3 * half * half, a + half * half]])
    k = (n - 2) // 4

    def vswap(c):
        top = sq[:half, c].copy()
        sq[:half, c] = sq[half:, c]
        sq[half:, c] = top

    # Leftmost k columns of A swap with D; rightmost k-1 columns of C swap with B.
    for c in range(k):
        vswap(c)
    for c in range(n - (k - 1), n):
        vswap(c)
    # Middle cell of the leftmost column and the central cell.
    mid = half // 2
    sq[mid, 0], sq[mid + half, 0] = sq[mid + half, 0], sq[mid, 0]
    sq[mid, mid], sq[mid + half, mid] = sq[mid + half, mid], sq[mid, mid]
    return sq


def size(a):
    return np.shape(a)


def numel(a):
    return np.size(a)


def sum(a, axis=None):
    return np.sum(a, axis=axis)


def mean(a, axis=None):
    return np.mean(a, axis=axis)


def median(a, axis=None):
    return np.median(a, axis=axis)


def std(a, axis=None, ddof=1):
    return np.std(a, axis=axis, ddof=ddof)


def var(a, axis=None, ddof=1):
    return np.var(a, axis=axis, ddof=ddof)


def min(a, b=None, axis=None):
    return np.min(a, axis=axis) if b is None else np.minimum(a, b)


def max(a, b=None, axis=None):
    return np.max(a, axis=axis) if b is None else np.maximum(a, b)


def sort(a, axis=-1):
    return np.sort(a, axis=axis)


def find(cond):
    return np.flatnonzero(cond)


def any(a, axis=None):
    return np.any(a, axis=axis)


def all(a, axis=None):
    return np.all(a, axis=axis)


def isnan(a):
    return np.isnan(a)


def unique(a):
    return np.unique(a)


def cumsum(a, axis=None):
    return np.cumsum(a, axis=axis)


def diff(a, axis=-1):
    return np.diff(a, axis=axis)


def abs(a):
    return np.abs(a)


def sqrt(a):
    return np.sqrt(a)


def exp(a):
    return np.exp(a)


def log(a):
    return np.log(a)


def sin(a):
    return np.sin(a)


def cos(a):
    return np.cos(a)


def inv(a):
    return np.linalg.inv(a)


def det(a):
    return np.linalg.det(a)


def solve(a, b):
    return np.linalg.solve(a, b)


def eig(a):
    return np.linalg.eig(a)


def norm(a, ord=None, axis=None):
    return np.linalg.norm(a, ord=ord, axis=axis)


def qr(a):
    return np.linalg.qr(a)


def svd(a):
    return np.linalg.svd(a)


def lu(a):
    from scipy.linalg import lu as _lu
    return _lu(a)


def transpose(a):
    return np.transpose(a)


def dot(a, b):
    return np.dot(a, b)


def matmul(a, b):
    return np.matmul(a, b)


def fft(a):
    return np.fft.fft(a)


def ifft(a):
    return np.fft.ifft(a)


def butter(order, wn, btype="low"):
    from scipy.signal import butter as _butter
    return _butter(order, wn, btype=btype)


def filtfilt(b, a, x):
    from scipy.signal import filtfilt as _filtfilt
    return _filtfilt(b, a, x)


def ode45(f, tspan, y0, n=100):
    from scipy.integrate import solve_ivp
    t_eval = np.linspace(tspan[0], tspan[1], n)
    r = solve_ivp(f, tspan, y0, t_eval=t_eval)
    return r.t, r.y


def interp1(x, y, xi, method="linear"):
    return np.interp(xi, x, y)


def polyfit(x, y, deg):
    return np.polyfit(x, y, deg)


def polyval(p, x):
    return np.polyval(p, x)


def datastore(path, **kw):
    """Lazy datastore over a local CSV or Parquet file using dask (on demand)."""
    try:
        import dask.dataframe as dd
    except ImportError as e:
        raise ImportError("datastore needs dask. Install it from Packages (on demand).") from e
    if str(path).lower().endswith((".parquet", ".pq")):
        return dd.read_parquet(path, **kw)
    return dd.read_csv(path, **kw)


def read_json(path, **kw):
    """Read a local JSON file into Python data."""
    import json
    with open(path, encoding="utf-8") as f:
        return json.load(f, **kw)


def read_xml(path):
    """Read a local XML file into a nested dict (tag, attrib, text, children)."""
    import xml.etree.ElementTree as ET

    def conv(el):
        out = {"tag": el.tag}
        if el.attrib:
            out["attrib"] = dict(el.attrib)
        text = (el.text or "").strip()
        if text:
            out["text"] = text
        kids = [conv(c) for c in el]
        if kids:
            out["children"] = kids
        return out

    return conv(ET.parse(path).getroot())


def read_images(pattern):
    """Read a local image folder or glob pattern into an (N, ...) stack."""
    import glob
    import os
    if os.path.isdir(pattern):
        files = sorted(glob.glob(os.path.join(pattern, "*")))
    else:
        files = sorted(glob.glob(pattern))
    files = [f for f in files
             if f.lower().endswith((".png", ".jpg", ".jpeg", ".bmp", ".tif", ".tiff"))]
    if not files:
        raise FileNotFoundError(f"No images match {pattern}")
    return np.stack([imread(f) for f in files])


def stream_csv(path, chunksize=10000, **kw):
    """Yield a DataFrame per chunk from a local CSV file."""
    import pandas as pd
    return pd.read_csv(path, chunksize=chunksize, **kw)


def convert_file(src, dst):
    """Convert between local .mat, .parquet/.pq and .h5/.hdf5 files."""
    import os

    def kind(p):
        e = os.path.splitext(str(p))[1].lower()
        if e == ".mat":
            return "mat"
        if e in (".pq", ".parquet"):
            return "parquet"
        if e in (".h5", ".hdf5"):
            return "hdf5"
        raise ValueError(f"Unknown format: {p}")

    sk, dk = kind(src), kind(dst)
    if sk == "mat":
        data = read_mat(src)
    elif sk == "parquet":
        df = read_parquet(src)
        data = {str(c): df[c].to_numpy() for c in df.columns}
    else:
        data = read_hdf5(src)
    if dk == "mat":
        save_mat(dst, **{str(k): np.asarray(v) for k, v in data.items()})
    elif dk == "parquet":
        import pandas as pd
        cols = {}
        for k, v in data.items():
            a = np.asarray(v)
            if a.ndim > 1 and a.shape[0] != 1:
                for j in range(a.shape[1]):
                    cols[f"{k}_{j}"] = a[:, j]
            else:
                cols[str(k)] = a.ravel()
        pd.DataFrame(cols).to_parquet(dst, index=False)
    else:
        save_hdf5(dst, **data)
    return dst


def read_csv(path, **kw):
    import pandas as pd
    return pd.read_csv(path, **kw)


def read_excel(path, sheet_name=0, **kw):
    import pandas as pd
    return pd.read_excel(path, sheet_name=sheet_name, **kw)


def read_hdf5(path, key=None):
    import h5py

    def conv(v):
        if hasattr(v, "keys"):
            return {k: conv(v[k]) for k in v.keys()}
        return np.array(v)

    with h5py.File(path, "r") as f:
        return conv(f[key] if key else f)


def save_hdf5(path, **vars):
    import h5py

    def put(g, name, val):
        if isinstance(val, dict):
            sub = g.create_group(name)
            for k, v in val.items():
                put(sub, str(k), v)
        elif hasattr(val, "columns"):
            g.create_dataset(name, data=val.to_numpy())
        else:
            g.create_dataset(name, data=np.asarray(val))

    with h5py.File(path, "w") as f:
        for name, val in vars.items():
            put(f, name, val)


def read_parquet(path, **kw):
    import pandas as pd
    return pd.read_parquet(path, **kw)


def save_parquet(path, data, **kw):
    if hasattr(data, "to_parquet"):
        data.to_parquet(path, index=False, **kw)
        return
    import pandas as pd
    if isinstance(data, dict):
        pd.DataFrame(data).to_parquet(path, index=False, **kw)
        return
    a = np.asarray(data)
    if a.ndim == 1:
        a = a.reshape(-1, 1)
    pd.DataFrame(a, columns=[f"c{i}" for i in range(a.shape[1])]).to_parquet(path, index=False, **kw)


def read_mat(path):
    from scipy.io import loadmat
    d = loadmat(path)
    return {k: v for k, v in d.items() if not k.startswith("__")}


def save_mat(path, **vars):
    from scipy.io import savemat
    savemat(path, vars)


def save(path, a):
    np.save(path, a)


def save_csv(path, data):
    """Save a DataFrame or array to a CSV file. Arrays get a simple header row."""
    if hasattr(data, "to_csv"):
        data.to_csv(path, index=False)
        return
    a = np.asarray(data)
    if a.ndim == 1:
        a = a.reshape(-1, 1)
    header = ",".join(f"c{i}" for i in range(a.shape[1]))
    np.savetxt(path, a, delimiter=",", fmt="%.10g", header=header, comments="")


def to_csv(data, path):
    save_csv(path, data)


def imread(path):
    _mpl_agg()
    from matplotlib.image import imread as _imread
    return _imread(path)


def rgb2gray(img):
    return img[..., :3] @ np.array([0.2989, 0.5870, 0.1140])


def _plt():
    _mpl_agg()
    import matplotlib.pyplot as plt
    return plt


_HOLD = True


def hold(state=True):
    """hold(True) keeps the current axes for the next plot. hold(False) clears them."""
    global _HOLD
    _HOLD = bool(state)


def figure(*args, **kw):
    return _plt().figure(*args, **kw)


def clf():
    _plt().clf()


def subplot(*args, **kw):
    return _plt().subplot(*args, **kw)


def plot(*args, **kw):
    plt = _plt()
    if not _HOLD and plt.get_fignums():
        plt.gca().cla()
    return plt.plot(*args, **kw)


def hist(a, bins=10, **kw):
    return _plt().hist(a, bins=bins, **kw)


def bar(x, y=None, **kw):
    return _plt().bar(x, y, **kw) if y is not None else _plt().bar(x, **kw)


def xlabel(label, **kw):
    return _plt().xlabel(label, **kw)


def ylabel(label, **kw):
    return _plt().ylabel(label, **kw)


def title(label, **kw):
    return _plt().title(label, **kw)


def legend(*args, **kw):
    return _plt().legend(*args, **kw)


def grid(on=True, **kw):
    return _plt().grid(on, **kw)


def xlim(*args):
    return _plt().xlim(*args)


def ylim(*args):
    return _plt().ylim(*args)


def imshow(*args, **kw):
    return _plt().imshow(*args, **kw)


def savefig(path, **kw):
    _plt().gcf().savefig(path, **kw)


def disp(*args, sep=" "):
    print(*args, sep=sep)


_WIDGET_VALUES = {}


def slider(name, lo=0.0, hi=1.0, value=None, step=None, label=None):
    """Live control: slider value for name. Returns the default when run as a script."""
    return _WIDGET_VALUES.get(name, lo if value is None else value)


def dropdown(name, options=None, value=None, label=None):
    """Live control: selected option for name. Returns the default when run as a script."""
    options = list(options or [])
    if name in _WIDGET_VALUES:
        return _WIDGET_VALUES[name]
    if value is not None:
        return value
    return options[0] if options else None


def button(name, label=None):
    """Live control: True when the button is pressed in Live view."""
    return bool(_WIDGET_VALUES.get(name, False))


# MATLAB name, one example, and a short compare note for the Function Reference pane.
_REFERENCE = {
    "zeros": {"matlab": "zeros(n) / zeros(m,n)", "example": "z = zeros(2, 3)",
              "note": "Shape is a tuple in NumPy: zeros(2, 3) makes a 2x3 array."},
    "ones": {"matlab": "ones(n)", "example": "o = ones(3, 3)", "note": "Same call shape as zeros."},
    "eye": {"matlab": "eye(n)", "example": "I = eye(3)", "note": "eye(3, 4) makes a rectangular matrix."},
    "linspace": {"matlab": "linspace(a,b,n)", "example": "x = linspace(0, 2*np.pi, 200)",
                  "note": "Includes both ends, like MATLAB."},
    "meshgrid": {"matlab": "[X,Y] = meshgrid(x,y)", "example": "X, Y = meshgrid(x, y)",
                  "note": "Returns a tuple of arrays."},
    "magic": {"matlab": "magic(n)", "example": "m = magic(4)", "note": "Same size and sums as MATLAB."},
    "size": {"matlab": "size(a)", "example": "size(a)", "note": "Returns a tuple, not two outputs."},
    "numel": {"matlab": "numel(a)", "example": "numel(a)", "note": "Same as a.size."},
    "std": {"matlab": "std(a)", "example": "std(x)", "note": "Default ddof=1, like MATLAB."},
    "mean": {"matlab": "mean(a, dim)", "example": "mean(a, axis=0)", "note": "Dim is axis, 0-based."},
    "find": {"matlab": "find(cond)", "example": "idx = find(x > 0)", "note": "0-based indices."},
    "plot": {"matlab": "plot(X,Y,LineSpec)", "example": "plot(x, y, 'o-')",
              "note": "Line spec strings match MATLAB. Lines are kept by default; hold(False) makes the next plot replace them."},
    "figure": {"matlab": "figure", "example": "figure(figsize=(6, 4))", "note": "Size is in inches at 100 dpi."},
    "hold": {"matlab": "hold on / hold off", "example": "hold(True)", "note": "hold(True) keeps lines (the default); hold(False) clears the axes on the next plot."},
    "subplot": {"matlab": "subplot(m,n,p)", "example": "subplot(1, 2, 1)", "note": "Same row, column, index order as MATLAB."},
    "xlim": {"matlab": "xlim([a b])", "example": "xlim(0, 10)", "note": "Two arguments, or one list."},
    "savefig": {"matlab": "saveas(fig,file)", "example": "savefig('fit.png')", "note": "The format comes from the file extension."},
    "datastore": {"matlab": "datastore(file) / tall(A)", "example": "ds = datastore('big.csv')",
                  "note": "Needs dask (on demand). Lazy table; the Variables pane shows a preview."},
    "read_json": {"matlab": "jsondecode(fileread(file))", "example": "j = read_json('data.json')",
                  "note": "Returns plain Python data from a local file."},
    "read_xml": {"matlab": "xmlread(file)", "example": "x = read_xml('data.xml')",
                 "note": "Returns a nested dict of tag, text, attributes and children."},
    "read_images": {"matlab": "imageDatastore(folder)", "example": "imgs = read_images('frames/*.png')",
                    "note": "Returns an (N, ...) array in sorted file order."},
    "stream_csv": {"matlab": "tabularTextDatastore(file)",
                   "example": "for chunk in stream_csv('big.csv', chunksize=10000): ...",
                   "note": "Yields one DataFrame per chunk from a local file."},
    "convert_file": {"matlab": "writetable / load", "example": "convert_file('in.mat', 'out.parquet')",
                     "note": "Copies data between .mat, .parquet and .hdf5."},
    "read_csv": {"matlab": "readtable(file)", "example": "d = read_csv('data.csv')",
                  "note": "Returns a pandas DataFrame, not a table."},
    "read_mat": {"matlab": "load(file)", "example": "m = read_mat('data.mat')", "note": "Returns a dict of arrays."},
    "save_mat": {"matlab": "save(file,'-struct',s)", "example": "save_mat('out.mat', gain=g)", "note": "Pass variables as keywords."},
    "read_parquet": {"matlab": "readtable(file)", "example": "read_parquet('data.parquet')",
                      "note": "Needs pyarrow, installed on demand."},
    "read_hdf5": {"matlab": "h5read(file,ds)", "example": "read_hdf5('data.h5')", "note": "Groups come back as nested dicts."},
    "fft": {"matlab": "fft(x)", "example": "X = fft(x)", "note": "Use np.fft.fftfreq for the frequency axis."},
    "butter": {"matlab": "butter(n,Wn)", "example": "b, a = butter(4, 20/(fs/2))",
                "note": "Needs scipy (Signal toolbox). Wn is normalised to the Nyquist rate."},
    "filtfilt": {"matlab": "filtfilt(b,a,x)", "example": "y = filtfilt(b, a, x)", "note": "Zero-phase filter from scipy.signal."},
    "ode45": {"matlab": "ode45(f,tspan,y0)", "example": "t, y = ode45(f, [0, 10], [1.0])",
               "note": "Uses scipy.integrate.solve_ivp; returns time and states."},
    "polyfit": {"matlab": "polyfit(x,y,n)", "example": "p = polyfit(x, y, 1)",
                 "note": "Coefficients are highest power first, like MATLAB."},
    "interp1": {"matlab": "interp1(x,v,xq)", "example": "interp1(x, y, 0.5)", "note": "Linear only in the base app."},
    "inv": {"matlab": "inv(A)", "example": "inv(A)", "note": "Prefer solve(A, b) for linear systems."},
    "solve": {"matlab": "A\\b", "example": "x = solve(A, b)", "note": "The backslash operator is solve."},
    "eig": {"matlab": "[V,D] = eig(A)", "example": "w, v = eig(A)", "note": "Returns values then vectors."},
    "svd": {"matlab": "svd(A)", "example": "u, s, vt = svd(A)", "note": "Reduced SVD by default."},
    "imread": {"matlab": "imread(file)", "example": "img = imread('photo.png')", "note": "Returns floats in 0..1."},
    "rgb2gray": {"matlab": "rgb2gray(img)", "example": "g = rgb2gray(img)", "note": "Uses the same luma weights."},
    "disp": {"matlab": "disp(x)", "example": "disp('done')", "note": "Plain print to the Command Window."},
    "save_csv": {"matlab": "writematrix(A,file)", "example": "save_csv('out.csv', a)", "note": "Accepts an array or a DataFrame."},
    "slider": {"matlab": "uislider", "example": 'amp = slider("amp", 0.1, 3.0, 1.0, 0.1)',
                "note": "Live view control; a plain script gets the default."},
    "dropdown": {"matlab": "uidropdown", "example": 'mode = dropdown("mode", ["a", "b"])',
                  "note": "Live view control; a plain script gets the first option."},
    "button": {"matlab": "uibutton", "example": 'go = button("go", "Run")',
                "note": "Live view control; a plain script gets False."},
}


__all__ = [
    "np", "zeros", "ones", "eye", "rand", "randn", "linspace", "logspace", "arange",
    "meshgrid", "reshape", "diag", "triu", "tril", "magic", "size", "numel", "sum",
    "mean", "median", "std", "var", "min", "max", "sort", "find", "any", "all",
    "isnan", "unique", "cumsum", "diff", "abs", "sqrt", "exp", "log", "sin", "cos",
    "inv", "det", "solve", "eig", "norm", "qr", "svd", "lu", "transpose", "dot",
    "matmul", "fft", "ifft", "butter", "filtfilt", "ode45", "interp1", "polyfit",
    "polyval", "datastore", "read_json", "read_xml", "read_images", "stream_csv",
    "convert_file", "read_csv", "read_excel", "read_hdf5", "save_hdf5", "read_parquet",
    "save_parquet", "read_mat", "save_mat", "save", "save_csv", "to_csv", "imread",
    "rgb2gray", "hold",
    "figure", "clf", "subplot", "plot", "hist", "bar", "xlabel", "ylabel", "title",
    "legend", "grid", "xlim", "ylim", "imshow", "savefig", "disp",
    "slider", "dropdown", "button",
]
