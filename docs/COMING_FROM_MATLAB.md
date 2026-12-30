# Coming from MATLAB

NumSpace gives you plain Python with MATLAB-style helpers. Indices are 0-based.
This guide maps the daily MATLAB workflow to NumSpace so you can move an analysis without
learning a new window shape.

## Quick map

| MATLAB | NumSpace |
|---|---|
| `zeros(m,n)` | `zeros(m, n)` |
| `ones(m,n)` | `ones(m, n)` |
| `eye(n)` | `eye(n)` |
| `rand`, `randn` | `rand`, `randn` |
| `linspace(a,b,n)`, `logspace(a,b,n)` | `linspace(a, b, n)`, `logspace(a, b, n)` |
| `a:b:c` | `arange(a, c + step, step)` |
| `magic(n)`, `diag`, `triu`, `tril` | same names |
| `size(a)`, `numel(a)` | `size(a)`, `numel(a)` |
| `sum`, `mean`, `median`, `std`, `var`, `min`, `max` | same names |
| `abs`, `sqrt`, `exp`, `log`, `sin`, `cos` | same names |
| `inv`, `det`, `eig`, `norm`, `qr`, `svd`, `lu`, `\` | `inv`, `det`, `eig`, `norm`, `qr`, `svd`, `lu`, `solve` |
| `fft`, `ifft` | `fft`, `ifft` |
| `filter`/`filtfilt` (butterworth) | `butter`, `filtfilt` (SciPy, on demand) |
| `ode45` | `ode45(f, tspan, y0, n=100)` |
| `interp1`, `polyfit`, `polyval` | same names |
| `plot(x,y)`, `hold on` | `plot(x, y)`, `hold(True)` |
| `subplot(r,c,i)`, `xlabel`, `ylabel`, `title`, `legend`, `grid` | same names |
| `figure`, `clf`, `hist`, `bar`, `imshow`, `savefig` | same names |
| `xlim`, `ylim` | same names |
| `disp(x)` | `disp(x)` |
| `readtable` | `read_csv`, `read_excel` |
| `save` / `load` (`.mat`) | `save_mat` / `read_mat` |
| `readmatrix` (CSV) | `np.loadtxt` or `read_csv` |
| Parquet | `read_parquet` / `save_parquet` (pandas + pyarrow, on demand) |
| HDF5 | `read_hdf5` / `save_hdf5` (h5py, on demand; nested dicts round-trip) |
| `.mat` ⇄ Parquet ⇄ HDF5 | `convert_file(src, dst)` |
| JSON / XML | `read_json`, `read_xml` |
| image sequence | `read_images('folder/*.png')` |
| large CSV / tall table | `datastore('big.csv')` (dask, on demand) or `stream_csv('big.csv')` |

## Window shape

One window has the editor on the left, the Plot pane in the middle, the Variables and Packages
panels on the right, and the Command Window and status bar below.

- **Run** (F5) saves and runs the whole file in the shared live session.
- **Run sel** runs the selected code; **Run line** runs the line at the cursor.
- **Stop** restarts the kernel; variables are cleared.
- Figures draw in the Plot pane. Drag to pan, scroll to zoom, double-click to reset.
- Errors show the file and line; click an error to jump the editor there.

## Command Window

- The Command Window has a `>>` prompt, one line per Enter. Up and Down arrows walk back through
  earlier lines.
- A bare expression prints its value and stores it in `ans`, like MATLAB. A trailing `;` stores
  `ans` and prints nothing. An assignment does not change `ans`.
- `print(...)` keeps its usual behaviour. A run file does not echo bare expressions.

## Variables pane and variable editor

- Run a script or a console line. Session variables appear in the Variables pane.
- Numeric variables show summary statistics (`min`, `max`, `mean`, `std`) and a sparkline.
- **Plot** draws the variable in the Plot pane.
- **Code** puts an editable assignment such as `x = np.array([...], dtype=float64)` into the
  Command Window; edit it and press Enter to replace the value.
- Click a numeric variable to open it in a grid. Change cells and press Apply to write the value
  back to the live session. Strings, bools and complex values open read-only. Arrays over 10,000
  values open read-only.
- **Table** shows a small preview of arrays and DataFrames. Categorical, datetime and duration
  columns show as text, missing values show as `—`, and numeric column headers carry a sparkline.
- A `datastore(...)` variable (dask on demand) shows as a tall collection with its partition count,
  columns, a short preview and a table head. The whole file is not loaded.

## Searching and help

The top-bar search box searches the editor and the helper reference.

- Type part of a helper name or its one-line description (for example `polyfit`) and press Enter.
  Matching helpers and session functions show with signatures and a short note. Click a result to
  put its name into the Command Window.
- If the text is in the current file, Enter also jumps the editor to that line.

## Packages, privacy, and offline work

- The base app carries only the window, the kernel, `numpyspace`, and NumPy.
- The Packages panel installs one library at a time. Enter a name and an optional exact version.
  Each install asks first, downloads only from approved hosts, checks the SHA-256, records the
  package in `.numspace/packages.lock`, and caches the file in `.numspace/wheels/`.
- After the first install, NumSpace installs from the cache with no network (`--no-index`).
- **Egress Monitor** (top bar): shows the approved host list (`.numspace/egress.txt`) and a live
  log of every allowed and blocked connection. Only pip download/install paths are gated.
- **Write lockfile** in Packages writes `.numspace/environment.lock` with the exact version and
  SHA-256 of each cached wheel.
- Optional air-gap bundle: `python packaging/build_offline_bundle.py <workspace> <folder>` copies
  the cached wheels and lockfile and writes `install_offline.py`, which checks every SHA-256 and
  installs offline on another machine. It also copies `environment.lock` when present.
- No account, licence server, or telemetry.

## Live view, controls, and app builder

- Press **Live** in the top bar to open the rich view of the current file. Cells start with `# %%`.
  A cell with `# %% [markdown]` shows formatted text: `#` headings, `-` bullets, fenced code,
  and LaTeX in `$...$` or `$$...$$` (shown in a math style).
- Each code cell is editable in place. **Run cell** runs it in the shared session. Output text,
  errors, and figures show inside the cell.
- Live controls are plain `numpyspace` calls in a cell:
  `amp = slider("amp", 0.1, 3.0, 1.0, 0.1)`, `mode = dropdown("mode", ["a", "b"])`,
  `run = button("run", "Go")`. In Live view they show as a slider, a dropdown, and a button.
  Tuning a control or pressing the button re-runs that cell with the new values.
- Each control cell shows a **Live Task** block with the generated widget code. It updates as you
  tune the values.
- In a plain script run (F5 or the editor), the same calls return their defaults (`1.0`, `"a"`,
  `False`), so the file stays runnable Python.
- Press **Builder** for the app builder: add Slider, Dropdown, Button, Plot, or Text from the
  palette, drag widgets on the canvas, edit name, label, range, options, and the callback code in
  the property grid. The generated Python block updates as you edit. **Run app** runs it on the
  local kernel.
- Save the design as plain-text `.nsapp` or as a `.py` script. **Export folder** writes
  `app.nsapp`, `app.py`, and `README.txt`. **Export .nsappinstall** writes the same files into one
  plain-text file. Both are local-only shares for USB or Git: no account, no cloud, no telemetry.

## Toolboxes and the Function Reference

- Press **Toolboxes** in the top bar. The catalogue lists seven MATLAB equivalents and the Python
  packages behind them: Signal (`scipy`), Image (`scikit-image`, `opencv-python`, `Pillow`),
  Control (`control`), Statistics and ML (`scipy`, `scikit-learn`, `statsmodels`), Symbolic
  (`sympy`), Wavelets (`PyWavelets`), and Optimisation and curve fitting (`scipy`, `lmfit`).
- The catalogue is plain data in the kernel, so it opens offline. Each package shows its installed
  version or *not installed*, and *cached* when its wheel is on disk.
- **Install** installs one package. **Install <name> toolbox** installs every missing package. Both
  use the same path as the Packages panel: approved hosts only, a pinned wheel, a SHA-256 check, a
  cache in `.numspace/wheels/`, and an entry in `.numspace/packages.lock`. Later installs work
  offline from the cache.
- Deep learning (PyTorch, TensorFlow) is not in this release. Install it from the Packages panel if
  you want it.
- Press **Reference** in the top bar for the function reference. Each helper shows its Python
  signature, its MATLAB form, a Python example, and a short compare note. Type in the filter box to
  narrow the list. Click a name to put it into the Command Window.

## MATLAB habits that need care

- Arrays use 0-based indexing: `a[0]`, `a[1, 2]`. There is no `end` keyword; use `a[-1]` for the
  last element.
- `plot` overwrites the axes by default; call `hold(True)` to keep earlier lines on the figure.
- `std` and `var` use `ddof=1`, like MATLAB.
- `.m` files do not run. Translate the code to Python; the helper names above keep it short.
- Slicing is Python slicing: `a[1:3]` stops before index 3, and `a[0:5:2]` uses `start:stop:step`.
- `a * b` is element-wise multiplication. Use `matmul(a, b)` or `a @ b` for matrix multiplication.
- Division `/` is true division. Use `//` for integer floor division.

## Themes and accessibility

- Toggle Light/Dark in the top bar. The choice is saved in the workspace `.numspace/theme.txt`.
- Escape closes open dialogs and editors.
- Keyboard shortcuts: F5 run, Ctrl+Enter run, Ctrl+S save, Ctrl+O open, Ctrl+Space completion.
