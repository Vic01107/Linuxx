# Testing Office Suite on Linux/WSL

## Prerequisites (Ubuntu/Debian/WSL)

```bash
# Install system dependencies
sudo apt update
sudo apt install -y \
    build-essential \
    pkg-config \
    libgtk-4-dev \
    libadwaita-1-dev \
    libwebkit2gtk-4.1-dev \
    libcairo2-dev \
    libpango1.0-dev \
    libgraphene-1.0-dev \
    libgdk-pixbuf-2.0-dev \
    libpdfium-dev \
    libxml2-dev \
    libzip-dev \
    python3 \
    curl

# Install Rust
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
source ~/.cargo/env

# Verify GTK4 is available
pkg-config --modversion gtk4
```

## Clone and Build

```bash
# Clone the repository
git clone https://github.com/Vic01107/Linuxx.git office-suite
cd office-suite

# Build with all features
cargo build --release --features "xlsx docx pptx odp ocr"

# Run tests
cargo test --features "xlsx docx pptx odp ocr"
```

## Run Specific Calc Tests

```bash
# Run only calc module tests
cargo test calc:: --features "xlsx docx pptx odp ocr"

# Run only chart tests
cargo test chart --features "xlsx docx pptx odp ocr"
```

## Expected Test Output

The calc module tests should pass including:
- Formula parsing tests (100+ functions)
- Dependency tracking tests
- Math, logical, text, date, financial, information function tests
- Chart tests (new):
  - `test_chart_types`
  - `test_chart_style_default`
  - `test_cell_range`
  - `test_chart_data_from_ranges`
  - `test_chart_creation`

## Run the Application

```bash
# Run the office suite
cargo run --release --features "xlsx docx pptx odp ocr"
```

## Troubleshooting

### pdfium issues
If pdfium fails to build:
```bash
# Use system pdfium
export PDFIUM_SYSTEM=1
# Or install pdfium manually
sudo apt install libpdfium-dev
```

### GTK4 version issues
The project uses GTK4 with libadwaita. Ensure you have:
- GTK4 >= 4.10
- libadwaita >= 1.3

### Missing dependencies
If you get linker errors, install:
```bash
sudo apt install -y \
    libgtk-4-1 \
    libadwaita-1-0 \
    libwebkit2gtk-4.1-0 \
    libcairo2 \
    libpango-1.0-0 \
    libgraphene-1.0-0 \
    libgdk-pixbuf-2.0-0
```

## CI/CD

The GitHub Actions workflow (`.github/workflows/release.yml`) automatically:
1. Builds on Ubuntu latest
2. Runs all tests
3. Creates AppImage, Flatpak, Deb, RPM packages
4. Publishes releases

## Verification Checklist

- [ ] `cargo check --features "xlsx docx pptx odp ocr"` passes
- [ ] `cargo test --features "xlsx docx pptx odp ocr"` passes
- [ ] All calc tests pass (including chart tests)
- [ ] Application launches without errors
- [ ] Calc module opens and shows spreadsheet
- [ ] Chart insertion works from sidebar
- [ ] PDF export includes charts (future enhancement)