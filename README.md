# NumSpace

**A MATLAB-like desktop workspace for Python.**

NumSpace gives Python a familiar MATLAB-style workflow with an editor, plots, variables, packages, and a console in one local desktop app.

## Features

- Rust/egui interface with a separate Python kernel
- Live/notebook cells with editable code, output, and interactive controls
- `numpyspace` helpers for MATLAB-style Python workflows
- Variable explorer and common data-format support
- Local-only packages with caching and offline installs
- No account, telemetry, or silent downloads

## Quick Start

Requires **Rust** and a local **Python** installation.

```bash
git clone https://github.com/Saurya-co/NumSpace.git
cd NumSpace
cargo run -p app --release
```

The compiled binary is `target/release/numspace` (`numspace.exe` on Windows).

Coming from MATLAB? See [`docs/COMING_FROM_MATLAB.md`](docs/COMING_FROM_MATLAB.md).

## Tests

```bash
cargo test
python python/numspace_kernel/test_kernel.py
```

## Stack

Rust · egui · Python · NumPy

## License

[MIT License](LICENSE)
