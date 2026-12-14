# Office Suite

A native Linux office suite with single-window tabbed interface, built with GTK4, libadwaita, and Rust.

## Features

- **Single-window tabbed interface** - All documents open in tabs within one window
- **MVC architecture** - Clean separation of Model, View, Controller per module
- **Writer** - Text document editor with rich text (bold, italic, underline, font, size, color, alignment, lists), ODT import/export
- **Calc** - Spreadsheet with formula engine (recursive descent parser, AST, dependency graph, topological recalculation), 15+ functions (SUM, AVERAGE, IF, VLOOKUP, etc.)
- **Impress** - Presentation editor with Cairo-rendered canvas, slide thumbnails, objects (text, image, shape, table, connector), Z-order, master slides, themes, transitions
- **PDF Viewer/Editor** - Full-featured PDF viewer with WebKitGTK/pdf.js rendering, comprehensive annotation tools (highlight, underline, strikeout, text notes, free text, shapes, ink/freehand, links), form filling (text, checkbox, radio, combo), incremental save via pdfium, export flattened
- **Native Linux** - GTK4 + libadwaita, follows GNOME HIG
- **Dark mode support** - Automatic theme switching
- **High DPI support** - Works great on HiDPI displays
- **Keyboard-driven** - Full keyboard shortcuts for all modules

## Architecture

```
src/
├── main.rs                 # Entry point
├── app/                    # Application-level MVC
│   ├── model.rs            # AppModel - global state, tabs, documents
│   ├── view.rs             # AppView - main window, tab view, menus
│   └── controller.rs       # AppController - coordination
├── core/                   # Core traits and types
│   └── mod.rs              # Document trait, TabId, DocumentType, Command pattern
├── modules/                # Feature modules (each has own MVC)
│   ├── writer/             # Text editor
│   ├── calc/               # Spreadsheet
│   ├── impress/            # Presentations
│   └── pdf/                # PDF viewer/editor
└── ui/                     # Shared UI components
    ├── toolbar.rs
    ├── sidebar.rs
    └── statusbar.rs
```

## Requirements

- **Linux** (tested on Ubuntu 22.04+, Fedora 38+, Arch)
- **GTK4** ≥ 4.10
- **libadwaita** ≥ 1.4
- **WebKit2GTK** ≥ 4.1 (for PDF viewer)
- **Rust** ≥ 1.75

### Install dependencies

**Ubuntu/Debian:**
```bash
sudo apt update
sudo apt install libgtk-4-dev libadwaita-1-dev libwebkit2gtk-4.1-dev libpdfium-dev pkg-config
# Ubuntu 22.04+: libpdfium-dev available
# Older: build pdfium from source
```

**Fedora:**
```bash
sudo dnf install gtk4-devel libadwaita-devel webkit2gtk4.1-devel pdfium-devel pkg-config
```

**Arch:**
```bash
sudo pacman -S gtk4 libadwaita webkit2gtk-4.1 pdfium pkg-config
```

**Rust:**
```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source ~/.cargo/env
```

## Building

```bash
# Clone
git clone <repo>
cd office-suite

# Build (release)
./build.sh build
# or
just build

# Run
./build.sh run
# or
just run
```

### Using Just (recommended)

```bash
cargo install just

just check      # Verify dependencies
just build      # Build release
just run        # Build and run
just run-debug  # Run debug build
just watch      # Auto-rebuild on changes
just lint       # Run clippy
just fmt        # Format code
just test       # Run tests
```

## Project Structure

```
office-suite/
├── Cargo.toml              # Workspace configuration
├── build.sh                # Build script
├── justfile                # Task runner
├── README.md
├── resources/
│   └── style.css           # Global CSS
└── src/
    ├── main.rs
    ├── app/
    ├── core/
    ├── modules/
    │   ├── writer/
    │   ├── calc/
    │   ├── impress/
    │   └── pdf/
    └── ui/
```

## Keyboard Shortcuts

| Shortcut | Action |
|----------|--------|
| `Ctrl+N` | New document |
| `Ctrl+O` | Open file |
| `Ctrl+S` | Save |
| `Ctrl+Shift+S` | Save As |
| `Ctrl+W` | Close tab |
| `Ctrl+Tab` | Next tab |
| `Ctrl+Shift+Tab` | Previous tab |
| `Ctrl+Z` | Undo |
| `Ctrl+Shift+Z` / `Ctrl+Y` | Redo |
| `Ctrl+B` | Bold (Writer) |
| `Ctrl+I` | Italic (Writer) |
| `Ctrl+U` | Underline (Writer) |
| `F5` | Start presentation (Impress) |
| `Left/Right` | Prev/Next page (PDF) |
| `Home/End` | First/Last page (PDF) |
| `Ctrl++` / `Ctrl+-` | Zoom in/out (PDF) |
| `Ctrl+0` | Reset zoom (PDF) |
| `Ctrl+Shift+Left/Right` | Rotate CCW/CW (PDF) |
| `V` | Select tool (PDF) |
| `H` | Highlight tool (PDF) |
| `T` | Text note tool (PDF) |
| `P` | Ink/freehand tool (PDF) |
| `Esc` | Cancel annotation / Exit annotation mode (PDF) |

## Development

### Adding a new module

1. Create `src/modules/newmodule/{model,view,controller}.rs`
2. Implement `Document` trait in model
3. Add to `src/modules/mod.rs`
4. Register in `AppController::create_tab_for_document()`

### Code style

```bash
just fmt      # Format with rustfmt
just lint     # Check with clippy
```

## Roadmap

- [x] Writer rich text support (GTK4 TextView + TextTagTable)
- [x] Writer ODT import/export (ZIP + XML)
- [x] Calc formula engine (recursive descent parser, AST, dependency graph)
- [x] Calc 15+ functions (SUM, AVERAGE, IF, VLOOKUP, etc.)
- [x] Impress slide canvas (Cairo + Graphene)
- [x] Impress objects (text, image, shape, table, connector)
- [x] Impress master slides, themes, transitions
- [x] PDF annotations save/load (pdfium integration)
- [x] PDF form filling (text, checkbox, radio, combo)
- [x] PDF incremental save (preserves signatures/encryption)
- [ ] ODF/OOXML import/export (docx-rs, calamine, xlsxwriter)
- [ ] Writer PDF export (via Cairo)
- [ ] Calc charts
- [ ] Collaborative editing (CRDT/WebRTC)
- [ ] Plugin system
- [ ] AppImage/Flatpak packaging

## License

MPL-2.0 (Mozilla Public License 2.0)

## Contributing

1. Fork the repository
2. Create a feature branch
3. Make your changes
4. Run `just lint` and `just test`
5. Submit a PR

---

## PDF Module Details

The PDF module (`src/modules/pdf/`) is a complete PDF viewer and editor with:

### Rendering
- **WebKit2GTK + PDF.js** - Hardware-accelerated rendering via WebKit's built-in PDF.js viewer
- **Smooth scrolling** - Continuous page scrolling or single-page mode
- **Zoom** - 10% to 500%, fit page, fit width, custom levels
- **Rotation** - 90° increments, persisted per document

### Annotations (13 types)
| Tool | Shortcut | Description |
|------|----------|-------------|
| Select | `V` | Select/move/resize annotations |
| Highlight | `H` | Yellow semi-transparent highlight |
| Underline | | Red underline markup |
| Strikeout | | Red strikethrough markup |
| Text Note | `T` | Sticky note with popup |
| Free Text | | Direct text on page |
| Rectangle | | Stroke + fill rectangle |
| Ellipse | | Stroke + fill ellipse |
| Line | | Straight line |
| Arrow | | Line with arrowhead |
| Polygon | | Multi-point polygon |
| Cloud | | Cloud-shaped annotation |
| Ink/Freehand | `P` | Pressure-sensitive freehand drawing |

### Form Filling
- Text fields, checkboxes, radio buttons, combo boxes
- Click-to-fill interaction
- Import/export FDF data
- Values persisted to PDF via pdfium

### Save Options
1. **Incremental Save** - Appends changes, preserves signatures/encryption
2. **Save As** - Full rewrite with all annotations
3. **Export Flattened** - Burns annotations into content

### Architecture
- **Model**: PdfModel with pdfium integration for persistent annotations
- **View**: Dual toolbar (main + annotation), WebKit WebView, JS bridge
- **Controller**: Full keyboard/mouse handling, annotation state management

See [PDF_MODULE_SUMMARY.md](PDF_MODULE_SUMMARY.md) for complete technical details.

---

**Note:** This is an early-stage project. Core infrastructure is in place; module implementations are functional but minimal. Contributions welcome!