"""One runnable check for the kernel and the v1 acceptance list.

Run with an interpreter that has numpy, scipy, matplotlib, pandas:
    python python/numspace_kernel/test_kernel.py
"""
import json
import os
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))


def spawn(cwd=None, env_extra=None):
    env = dict(os.environ)
    env["PYTHONPATH"] = os.path.join(ROOT, "python")
    if env_extra:
        env.update(env_extra)
    p = subprocess.Popen([sys.executable, "-m", "numspace_kernel"],
                         stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                         stderr=subprocess.PIPE, text=True, env=env, cwd=cwd)
    return p


def read(p):
    line = p.stdout.readline()
    assert line, "kernel closed: " + p.stderr.read()
    return json.loads(line)


def send(p, msg):
    p.stdin.write(json.dumps(msg) + "\n")
    p.stdin.flush()


def req(p, msg):
    send(p, msg)
    out = []
    while True:
        m = read(p)
        if m["type"] == "pong":
            continue
        out.append(m)
        if m["type"] == "done":
            return out


def main():
    sys.path.insert(0, os.path.join(ROOT, "python"))
    from numspace_kernel.__main__ import _matches_pkg
    assert _matches_pkg("zope.interface", "zope_interface-7.0.1-cp312-cp312-win_amd64.whl")
    assert not _matches_pkg("foo", "foo_bar-1.0-py3-none-any.whl")
    work = tempfile.mkdtemp(prefix="ns_test_")
    with open(os.path.join(work, "data.csv"), "w") as f:
        f.write("t,distance\n0,1.0\n1,2.0\n2,\n3,4.0\n4,5.0\n")
    import numpy as np
    from scipy.io import savemat
    savemat(os.path.join(work, "data.mat"), {"gain": np.array([[2.0, 0.0], [0.0, 2.0]])})

    p = spawn(cwd=work)
    try:
        assert read(p)["type"] == "ready"

        # 1. Load CSV and .mat
        src1 = 'd = read_csv("data.csv")\nm = read_mat("data.mat")\nprint(len(d))\n'
        open(os.path.join(work, "load.py"), "w").write(src1)
        msgs = req(p, {"type": "run_file", "path": os.path.join(work, "load.py")})
        types = [m["type"] for m in msgs]
        assert "error" not in types, msgs
        assert any(m["type"] == "stdout" and m["text"] == "5\n" for m in msgs)
        var_names = {v["name"] for v in msgs[-2]["vars"]}
        assert {"d", "m"} <= var_names, var_names

        # 2. Clean and plot
        msgs = req(p, {"type": "run_line", "text":
                       'd = d.dropna()\nd["distance"] = d["distance"] * 100\ny = d["distance"].to_numpy()\nt = d["t"].to_numpy()\n'
                       'figure(figsize=(6,4))\nplot(t, y, "o-")\n'})
        figs = [m for m in msgs if m["type"] == "figure"]
        assert figs and os.path.exists(figs[0]["path"]), msgs
        assert figs[0]["width"] == 600 and figs[0]["height"] == 400, figs

        # 3. Fit line on the same figure
        msgs = req(p, {"type": "run_line", "text":
                       'p = np.polyfit(t, y, 1)\nplot(t, np.polyval(p, t), "--")\n'
                       'print(round(float(p[0]), 1))\n'})
        assert not any(m["type"] == "error" for m in msgs), msgs
        figs = [m for m in msgs if m["type"] == "figure"]
        assert figs and os.path.exists(figs[0]["path"])
        assert any(m["type"] == "stdout" and m["text"] == "100.0\n" for m in msgs), msgs

        # 4. FFT and filter
        msgs = req(p, {"type": "run_line", "text":
                       'fs = 1000.0\nt2 = arange(0, 1, 1/fs)\n'
                       's = sin(2*np.pi*5*t2) + 0.5*randn(t2.size)\n'
                       'b, a = butter(4, 20/(fs/2))\nc = filtfilt(b, a, s)\n'
                       'figure()\nplot(t2, c)\nplot(np.fft.fftfreq(s.size, 1/fs), np.abs(fft(s)))\n'})
        assert not any(m["type"] == "error" for m in msgs), msgs
        assert any(m["type"] == "figure" for m in msgs)
        assert any(v["name"] == "c" for v in msgs[-2]["vars"])

        # 5. Save figure and variable
        fig_path = os.path.join(work, "fit.png")
        npy_path = os.path.join(work, "p.npy")
        msgs = req(p, {"type": "run_line", "text":
                       f'figure()\nplot(t, y)\nsavefig(r"{fig_path}")\nsave(r"{npy_path}", p)\n'})
        assert not any(m["type"] == "error" for m in msgs), msgs
        assert os.path.exists(fig_path) and os.path.exists(npy_path)
        assert np.load(npy_path).shape == (2,)

        # v3 Command Window: bare expression echoes and stores ans
        msgs = req(p, {"type": "run_line", "text": "2 + 3"})
        assert any(m["type"] == "stdout" and m["text"] == "5\n" for m in msgs), msgs
        var_rows = {v["name"]: v for v in msgs[-2]["vars"]}
        assert var_rows["ans"]["preview"] == "5", var_rows.get("ans")
        req(p, {"type": "run_line", "text": "ans = 0"})
        msgs = req(p, {"type": "run_line", "text": "y = 7"})
        assert not any(m["type"] == "stdout" for m in msgs), msgs
        var_rows = {v["name"]: v for v in msgs[-2]["vars"]}
        assert var_rows["ans"]["preview"] == "0", var_rows.get("ans")
        msgs = req(p, {"type": "run_line", "text": "2 + 3;"})
        assert not any(m["type"] == "stdout" for m in msgs), msgs
        var_rows = {v["name"]: v for v in msgs[-2]["vars"]}
        assert var_rows["ans"]["preview"] == "5", var_rows.get("ans")
        # a file does not echo values
        echo_file = os.path.join(work, "echo.py")
        open(echo_file, "w").write("2 + 3\n")
        msgs = req(p, {"type": "run_file", "path": echo_file})
        assert not any(m["type"] == "stdout" for m in msgs), msgs

        # v3 variable editor: get_var and set_var
        req(p, {"type": "run_line", "text": "mat = np.array([[1, 2], [3, 4]])\nname = 'abc'\n"})
        send(p, {"type": "get_var", "name": "mat"})
        got = read(p)
        while got["type"] == "pong":
            got = read(p)
        assert got["type"] == "var" and got["editable"], got
        assert got["shape"] == [2, 2] and got["rows"] == [[1, 2], [3, 4]], got
        send(p, {"type": "set_var", "name": "mat", "values": [[1, 2], [3, 9]],
                 "shape": [2, 2]})
        upd = read(p)
        while upd["type"] == "pong":
            upd = read(p)
        assert upd["type"] == "vars" and any(v["name"] == "mat" for v in upd["vars"]), upd
        msgs = req(p, {"type": "run_line", "text": "print(mat[1, 1])"})
        assert any(m["type"] == "stdout" and m["text"] == "9\n" for m in msgs), msgs
        send(p, {"type": "get_var", "name": "name"})
        got = read(p)
        while got["type"] == "pong":
            got = read(p)
        assert got["type"] == "var" and not got["editable"], got
        # 1D array shows as one column
        req(p, {"type": "run_line", "text": "vec = np.array([4, 5, 6])"})
        send(p, {"type": "get_var", "name": "vec"})
        got = read(p)
        while got["type"] == "pong":
            got = read(p)
        assert got["shape"] == [3] and got["rows"] == [[4], [5], [6]], got
        send(p, {"type": "set_var", "name": "vec", "values": [[4], [8], [6]],
                 "shape": [3]})
        upd = read(p)
        while upd["type"] == "pong":
            upd = read(p)
        assert upd["type"] == "vars", upd
        msgs = req(p, {"type": "run_line", "text": "print(vec[1])"})
        assert any(m["type"] == "stdout" and m["text"] == "8\n" for m in msgs), msgs

        # run_line shares the session
        req(p, {"type": "run_line", "text": "a = 21"})
        msgs = req(p, {"type": "run_line", "text": "print(a * 2)"})
        assert any(m["type"] == "stdout" and m["text"] == "42\n" for m in msgs)

        # error carries file, line and text
        msgs = req(p, {"type": "run_line", "text": "x = 1\n1/0\n"})
        err = [m for m in msgs if m["type"] == "error"]
        assert err and err[0]["line"] == 2 and "ZeroDivisionError" in err[0]["text"], msgs
        assert any(m["type"] == "vars" for m in msgs)
        assert any(m["type"] == "done" for m in msgs)

        # warning is captured
        msgs = req(p, {"type": "run_line", "text": "import warnings\nwarnings.warn('careful')\n"})
        assert any(m["type"] == "warning" and "careful" in m["text"] for m in msgs), msgs

        # v2 helper functions, table preview and run_line filename
        out_csv = os.path.join(work, "out.csv")
        script = (
            "m6 = magic(6)\n"
            "assert (m6.sum(1) == 111).all() and (m6.sum(0) == 111).all()\n"
            "assert m6.trace() == 111 == m6[::-1].trace()\n"
            "assert diag([1, 2]).shape == (2, 2)\n"
            "assert round(norm([3, 4]), 6) == 5.0\n"
            "assert interp1([0, 1], [0, 10], 0.5) == 5.0\n"
            "assert (cumsum([1, 2, 3]) == [1, 3, 6]).all()\n"
            "assert (diff([1, 4, 9]) == [3, 5]).all()\n"
            "assert unique([3, 1, 3]).size == 2\n"
            "assert not any(isnan([1, 2])) and all([True, True])\n"
            "X, Y = meshgrid([0, 1], [0, 1])\nassert X.shape == (2, 2)\n"
            "assert round(float(polyfit([0, 1, 2], [1, 3, 5], 1)[0]), 6) == 2.0\n"
            "assert logspace(0, 2, 3)[-1] == 100.0\n"
            f"save_csv({out_csv!r}, np.array([[1, 2], [3, 4]]))\n"
            f"assert len(read_csv({out_csv!r})) == 2\n"
        )
        msgs = req(p, {"type": "run_line", "text": script})
        assert not any(m["type"] == "error" for m in msgs), msgs
        var_rows = {v["name"]: v for v in msgs[-2]["vars"]}
        assert var_rows["m6"]["rows"], var_rows["m6"]

        msgs = req(p, {"type": "run_line", "text":
                       'figure()\nplot([0, 1], [0, 1])\nsubplot(1, 1, 1)\nplot([0, 1], [1, 0], label="down")\n'
                       'xlabel("x")\nylabel("y")\ntitle("t")\nlegend()\ngrid(True)\n'})
        assert not any(m["type"] == "error" for m in msgs), msgs
        assert any(m["type"] == "figure" for m in msgs)

        # Excel and HDF5 import when the optional libraries exist
        try:
            import pandas as pd
            import h5py
            pd.DataFrame({"a": [1, 2], "b": [3.5, 4.5]}).to_excel(
                os.path.join(work, "data.xlsx"), index=False)
            with h5py.File(os.path.join(work, "data.h5"), "w") as f:
                f.create_dataset("gain", data=np.array([1.0, 2.0]))
            msgs = req(p, {"type": "run_line", "text":
                           'x1 = read_excel("data.xlsx")\nx2 = read_hdf5("data.h5")\n'
                           'print(len(x1), len(x2["gain"]))\n'})
            assert not any(m["type"] == "error" for m in msgs), msgs
            assert any(m["type"] == "stdout" and m["text"] == "2 2\n" for m in msgs), msgs
            # richer HDF5: groups round-trip
            msgs = req(p, {"type": "run_line", "text":
                           'save_hdf5("nested.h5", a=np.array([1, 2]), g={"b": np.array([3.0])})\n'
                           'x3 = read_hdf5("nested.h5")\nassert len(x3["g"]["b"]) == 1\n'})
            assert not any(m["type"] == "error" for m in msgs), msgs
            # Parquet round-trip when pyarrow is present (on demand)
            try:
                import pyarrow  # noqa: F401
                msgs = req(p, {"type": "run_line", "text":
                               'save_parquet("data.parquet", x1)\n'
                               'x4 = read_parquet("data.parquet")\nprint(len(x4))\n'})
                assert not any(m["type"] == "error" for m in msgs), msgs
                assert any(m["type"] == "stdout" and m["text"] == "2\n" for m in msgs), msgs
            except ImportError:
                pass
        except ImportError:
            pass

        # run_line with a filename maps error lines to the editor file
        src_file = os.path.join(work, "jump.py")
        msgs = req(p, {"type": "run_line", "text": "\n1/0\n", "filename": src_file})
        err = [m for m in msgs if m["type"] == "error"]
        assert err and err[0]["file"] == src_file and err[0]["line"] == 2, msgs

        # zoom re-renders the figure with new limits
        send(p, {"type": "zoom", "xlim": [0.25, 0.75], "ylim": [0.25, 0.75]})
        msgs = []
        while True:
            m = read(p)
            if m["type"] == "pong":
                continue
            msgs.append(m)
            if m["type"] == "done":
                break
        figs = [m for m in msgs if m["type"] == "figure"]
        assert figs, msgs
        assert abs(figs[-1]["xlim"][0] - 0.25) < 1e-6 and abs(figs[-1]["xlim"][1] - 0.75) < 1e-6, figs

        # completion and signature help
        try:
            import jedi  # noqa: F401
            send(p, {"type": "complete", "code": "import numpy as np\nnp.arang",
                     "line": 2, "column": 8})
            comp = read(p)
            while comp["type"] == "pong":
                comp = read(p)
            assert comp["type"] == "completions", comp
            names = [c["name"] for c in comp["items"]]
            assert "arange" in names, names
            send(p, {"type": "complete", "code": "plot(", "line": 1, "column": 5})
            comp = read(p)
            assert comp["type"] == "completions" and "plot" in comp["signature"], comp
        except ImportError:
            send(p, {"type": "complete", "code": "ima", "line": 1, "column": 3})
            comp = read(p)
            assert comp["type"] == "completions", comp

        # installed package list
        send(p, {"type": "list_packages"})
        pkgs = read(p)
        assert pkgs["type"] == "packages" and any(x["name"].lower() == "numpy" for x in pkgs["packages"]), pkgs

        # v4 egress whitelist blocks non-approved hosts and logs the attempt
        send(p, {"type": "pip", "args": ["install", "--index-url",
                                          "https://evil.example/simple", "numpy"]})
        egress_msgs = []
        while True:
            m = read(p)
            if m["type"] == "pong":
                continue
            egress_msgs.append(m)
            if m["type"] == "done":
                break
        assert any(m["type"] == "egress" and not m["allowed"]
                   and m["host"] == "evil.example" for m in egress_msgs), egress_msgs
        assert any(m["type"] == "error" and "Blocked" in m["text"]
                   for m in egress_msgs), egress_msgs
        # requirements files cannot hide URLs from the egress check
        send(p, {"type": "pip", "args": ["install", "-r", "reqs.txt"]})
        req_msgs = []
        while True:
            m = read(p)
            if m["type"] == "pong":
                continue
            req_msgs.append(m)
            if m["type"] == "done":
                break
        assert any(m["type"] == "error" and "Blocked" in m["text"] for m in req_msgs), req_msgs
        assert any(m["type"] == "egress" and not m["allowed"] for m in req_msgs), req_msgs

        # v4 variable explorer: stats, sparkline, plot_var and edit-as-code
        req(p, {"type": "run_line", "text": "sig = np.linspace(0, 1, 100)\n"})
        send(p, {"type": "get_vars"})
        vars_msg = read(p)
        while vars_msg["type"] == "pong":
            vars_msg = read(p)
        sig_info = next(v for v in vars_msg["vars"] if v["name"] == "sig")
        assert "mean" in sig_info["stats"] and len(sig_info["spark"]) == 40, sig_info
        msgs = req(p, {"type": "plot_var", "name": "sig"})
        assert any(m["type"] == "figure" for m in msgs), msgs
        send(p, {"type": "var_code", "name": "sig"})
        code_msg = read(p)
        while code_msg["type"] == "pong":
            code_msg = read(p)
        assert code_msg["type"] == "code" and "np.array" in code_msg["text"], code_msg

        # v4 desktop search / function help lookup
        send(p, {"type": "lookup", "query": "polyfit"})
        help_msg = read(p)
        while help_msg["type"] == "pong":
            help_msg = read(p)
        assert help_msg["type"] == "help" and any(
            i["name"] == "polyfit" for i in help_msg["items"]), help_msg

        # v4.1 live/notebook cells, controls and live task bindings
        doc_code = (
            "# %% [markdown]\n"
            "# # Demo\n"
            "# Energy: $$E = mc^2$$\n"
            "\n"
            "# %%\n"
            'amp = slider("amp", 0.1, 3.0, 1.0, 0.1)\n'
            'mode = dropdown("mode", ["a", "b"], "a")\n'
            'run = button("run", "Go")\n'
            'print(f"{amp} {mode} {run}")\n'
            'plot(linspace(0, amp, 5))\n'
        )
        send(p, {"type": "parse_doc", "code": doc_code})
        doc = read(p)
        while doc["type"] == "pong":
            doc = read(p)
        assert doc["type"] == "doc" and len(doc["cells"]) == 2, doc
        assert doc["cells"][0]["kind"] == "markdown" and "Energy" in doc["cells"][0]["text"], doc
        kinds = {w["name"]: w["kind"] for w in doc["cells"][1]["widgets"]}
        assert kinds == {"amp": "slider", "mode": "dropdown", "run": "button"}, kinds
        # script defaults: widgets work without the Live view
        msgs = req(p, {"type": "run_line", "text":
                       'amp = slider("amp", 0.1, 3.0, 1.0, 0.1)\n'
                       'mode = dropdown("mode", ["a", "b"])\n'
                       'flag = button("run")\nprint(amp, mode, flag)\n'})
        assert any(m["type"] == "stdout" and m["text"] == "1.0 a False\n" for m in msgs), msgs
        # run_cell applies tuned control values and returns output plus a figure
        msgs = req(p, {"type": "run_cell", "source": doc["cells"][1]["source"],
                       "widgets": {"amp": 2.5, "mode": "b", "run": True}})
        assert not any(m["type"] == "error" for m in msgs), msgs
        assert any(m["type"] == "stdout" and m["text"] == "2.5 b True\n" for m in msgs), msgs
        assert any(m["type"] == "figure" for m in msgs), msgs
        # plain runs get widget defaults again after a tuned Live cell
        msgs = req(p, {"type": "run_line", "text":
                       'a2 = slider("amp", 0.1, 3.0, 1.0, 0.1)\nprint(a2)\n'})
        assert any(m["type"] == "stdout" and m["text"] == "1.0\n" for m in msgs), msgs

        # v4.2 toolbox catalogue and function reference
        send(p, {"type": "list_toolboxes"})
        tb = read(p)
        while tb["type"] == "pong":
            tb = read(p)
        assert tb["type"] == "toolboxes", tb
        ids = {t["id"] for t in tb["toolboxes"]}
        assert {"signal", "image", "control", "stats", "symbolic", "wavelets",
                "optim"} <= ids, ids
        sig_box = next(t for t in tb["toolboxes"] if t["id"] == "signal")
        assert [x["name"] for x in sig_box["packages"]] == ["scipy"], sig_box
        for t in tb["toolboxes"]:
            assert t["note"] and t["functions"], t
            for pkg in t["packages"]:
                assert "version" in pkg and "cached" in pkg, pkg
        send(p, {"type": "reference", "query": "polyfit"})
        ref = read(p)
        while ref["type"] == "pong":
            ref = read(p)
        assert ref["type"] == "reference", ref
        item = next(i for i in ref["items"] if i["name"] == "polyfit")
        assert item["matlab"] == "polyfit(x,y,n)" and item["example"], item
        assert item["signature"].startswith("polyfit("), item
        send(p, {"type": "reference", "query": ""})
        ref = read(p)
        while ref["type"] == "pong":
            ref = read(p)
        names = {i["name"] for i in ref["items"]}
        assert {"plot", "mean", "butter", "slider", "datastore", "read_json",
                "convert_file"} <= names, names

        # v4.3 table maturity: categorical, datetime, duration, missing, header sparks
        msgs = req(p, {"type": "run_line", "text":
                       'import pandas as pd\n'
                       'td = pd.DataFrame({\n'
                       '    "cat": pd.Categorical(["a", "b", "a"]),\n'
                       '    "when": pd.to_datetime(["2024-01-01", "2024-01-02", "2024-01-03"]),\n'
                       '    "dur": pd.to_timedelta([1, 2, 3], unit="s"),\n'
                       '    "val": [1.0, float("nan"), 3.0],\n'
                       '})\n'})
        assert not any(m["type"] == "error" for m in msgs), msgs
        td_info = next(v for v in msgs[-2]["vars"] if v["name"] == "td")
        assert td_info["columns"] == ["cat", "when", "dur", "val"], td_info
        assert td_info["rows"][0][0] == "a", td_info
        assert td_info["rows"][1][3] == "—", td_info
        assert "2024-01-01" in td_info["rows"][0][1] and "days" in td_info["rows"][0][2], td_info
        assert len(td_info["column_sparks"]) == 4 and td_info["column_sparks"][3], td_info

        # v4.3 local import helpers: JSON, XML, image sequence, streaming CSV
        open(os.path.join(work, "data.json"), "w").write('{"a": [1, 2], "b": "x"}')
        open(os.path.join(work, "data.xml"), "w").write('<root k="1"><item>hi</item></root>')
        import matplotlib
        matplotlib.use("Agg")
        import matplotlib.pyplot as plt
        for i in range(2):
            plt.imsave(os.path.join(work, f"img_{i}.png"), np.zeros((2, 2, 3)))
        msgs = req(p, {"type": "run_line", "text":
                       'j = read_json("data.json")\n'
                       'x = read_xml("data.xml")\n'
                       'imgs = read_images("img_*.png")\n'
                       'chunks = [len(c) for c in stream_csv("data.csv", chunksize=2)]\n'
                       'print(len(j["a"]), x["tag"], x["children"][0]["text"], imgs.shape[0], '
                       'imgs.shape[1], chunks)\n'})
        assert not any(m["type"] == "error" for m in msgs), msgs
        assert any(m["type"] == "stdout" and m["text"] == "2 root hi 2 2 [2, 2, 1]\n"
                   for m in msgs), msgs

        # v4.3 datastore with dask when installed; clear error when absent
        try:
            import dask  # noqa: F401
            msgs = req(p, {"type": "run_line", "text": 'ds = datastore("data.csv")\n'})
            assert not any(m["type"] == "error" for m in msgs), msgs
            ds_info = next(v for v in msgs[-2]["vars"] if v["name"] == "ds")
            assert ds_info["shape"].startswith("tall"), ds_info
            assert ds_info["columns"] and ds_info["rows"], ds_info
        except ImportError:
            msgs = req(p, {"type": "run_line", "text":
                           'try:\n    datastore("data.csv")\nexcept ImportError as e:\n'
                           '    print("dask" in str(e))\n'})
            assert any(m["type"] == "stdout" and m["text"] == "True\n" for m in msgs), msgs

        # v4.3 format round-trip: .mat -> Parquet -> HDF5 -> .mat when libraries exist
        msgs = req(p, {"type": "run_line", "text":
                       'save_mat("rt.mat", gain=np.array([2.0, 3.0, 4.0]))\n'
                       'convert_file("rt.mat", "rt_copy.mat")\n'
                       'back = read_mat("rt_copy.mat")\nprint(float(back["gain"].ravel()[1]))\n'})
        assert not any(m["type"] == "error" for m in msgs), msgs
        assert any(m["type"] == "stdout" and m["text"] == "3.0\n" for m in msgs), msgs
        try:
            import pyarrow  # noqa: F401
            import h5py  # noqa: F401
            msgs = req(p, {"type": "run_line", "text":
                           'convert_file("rt.mat", "rt.parquet")\n'
                           'convert_file("rt.parquet", "rt.h5")\n'
                           'convert_file("rt.h5", "rt2.mat")\n'
                           'back2 = read_mat("rt2.mat")\nprint(float(back2["gain"].ravel()[1]))\n'})
            assert not any(m["type"] == "error" for m in msgs), msgs
            assert any(m["type"] == "stdout" and m["text"] == "3.0\n" for m in msgs), msgs
        except ImportError:
            pass

        # v4.3 environment lockfile: exact versions and checksums of cached wheels
        import hashlib
        lock_dir = os.path.join(work, ".numspace")
        os.makedirs(os.path.join(lock_dir, "wheels"), exist_ok=True)
        whl = os.path.join(lock_dir, "wheels", "demo_pkg-1.2.3-py3-none-any.whl")
        open(whl, "wb").write(b"demo wheel")
        sha = hashlib.sha256(b"demo wheel").hexdigest()
        json.dump([{"name": "demo-pkg", "version": "1.2.3", "sha256": sha,
                    "file": "demo_pkg-1.2.3-py3-none-any.whl"}],
                  open(os.path.join(lock_dir, "packages.lock"), "w"))
        send(p, {"type": "write_lockfile"})
        lk = read(p)
        while lk["type"] == "pong":
            lk = read(p)
        assert lk["type"] == "lockfile" and lk["packages"] == 1, lk
        env_lock = json.load(open(os.path.join(lock_dir, "environment.lock")))
        assert env_lock["format"] == "numspace-lock", env_lock
        assert env_lock["packages"][0]["version"] == "1.2.3", env_lock
        assert env_lock["packages"][0]["sha256"] == sha, env_lock

        # a bad argument in a non-run message returns an error, not a dead kernel
        send(p, {"type": "complete", "code": "x", "line": "bad", "column": 0})
        bad = read(p)
        while bad["type"] == "pong":
            bad = read(p)
        assert bad["type"] == "error", bad

        # ping / pong
        send(p, {"type": "ping"})
        assert read(p)["type"] == "pong"

        # get_vars and get_figure
        send(p, {"type": "get_vars"})
        assert read(p)["type"] == "vars"
        send(p, {"type": "get_figure", "run_id": figs[0]["run_id"]})
        assert read(p)["type"] == "figure"

        # restart clears variables
        send(p, {"type": "restart"})
        assert read(p)["type"] == "ready"
        msgs = req(p, {"type": "run_line", "text": "print('a' in globals())\n"})
        assert any(m["type"] == "stdout" and m["text"] == "False\n" for m in msgs), msgs

        send(p, {"type": "shutdown"})
        assert p.wait(timeout=5) == 0
    finally:
        if p.poll() is None:
            p.kill()
    print("PASS")


if __name__ == "__main__":
    main()
