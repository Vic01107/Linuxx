#!/bin/bash
# Build script for Office Suite

set -e

echo "🔨 Building Office Suite..."

# Check dependencies
check_deps() {
    echo "📋 Checking dependencies..."

    # Check for pkg-config
    if ! command -v pkg-config &> /dev/null; then
        echo "❌ pkg-config not found"
        exit 1
    fi

    # Check for GTK4
    if ! pkg-config --exists gtk4; then
        echo "❌ GTK4 development files not found"
        echo "   Install: sudo apt install libgtk-4-dev (Ubuntu/Debian)"
        echo "   Or: sudo dnf install gtk4-devel (Fedora)"
        echo "   Or: sudo pacman -S gtk4 (Arch)"
        exit 1
    fi

    # Check for libadwaita
    if ! pkg-config --exists libadwaita-1; then
        echo "❌ libadwaita development files not found"
        echo "   Install: sudo apt install libadwaita-1-dev (Ubuntu/Debian)"
        echo "   Or: sudo dnf install libadwaita-devel (Fedora)"
        echo "   Or: sudo pacman -S libadwaita (Arch)"
        exit 1
    fi

    # Check for webkit2gtk
    if ! pkg-config --exists webkit2gtk-4.1; then
        echo "❌ WebKit2GTK development files not found"
        echo "   Install: sudo apt install libwebkit2gtk-4.1-dev (Ubuntu/Debian)"
        echo "   Or: sudo dnf install webkit2gtk4.1-devel (Fedora)"
        echo "   Or: sudo pacman -S webkit2gtk-4.1 (Arch)"
        exit 1
    fi

    # Check for Cairo
    if ! pkg-config --exists cairo; then
        echo "❌ Cairo development files not found"
        echo "   Install: sudo apt install libcairo2-dev (Ubuntu/Debian)"
        echo "   Or: sudo dnf install cairo-devel (Fedora)"
        echo "   Or: sudo pacman -S cairo (Arch)"
        exit 1
    fi

    # Check for Pango
    if ! pkg-config --exists pangocairo; then
        echo "❌ Pango/PangoCairo development files not found"
        echo "   Install: sudo apt install libpango1.0-dev libcairo2-dev (Ubuntu/Debian)"
        echo "   Or: sudo dnf install pango-devel cairo-devel (Fedora)"
        echo "   Or: sudo pacman -S pango cairo (Arch)"
        exit 1
    fi

    # Check for Graphene
    if ! pkg-config --exists graphene-1.0; then
        echo "❌ Graphene development files not found"
        echo "   Install: sudo apt install libgraphene-1.0-dev (Ubuntu/Debian)"
        echo "   Or: sudo dnf install graphene-devel (Fedora)"
        echo "   Or: sudo pacman -S graphene (Arch)"
        exit 1
    fi

    # Check for pdfium (optional - will use system library)
    # pdfium-render crate uses bindgen to find pdfium
    if ! pkg-config --exists pdfium 2>/dev/null && ! ldconfig -p | grep -q pdfium 2>/dev/null; then
        echo "⚠️  pdfium library not found (required for PDF annotations)"
        echo "   Install: sudo apt install libpdfium-dev (Ubuntu 22.04+) or libpdfium (Debian)"
        echo "   Fedora: sudo dnf install pdfium"
        echo "   Arch: sudo pacman -S pdfium"
        echo "   Or build from source: https://pdfium.googlesource.com/pdfium/"
        echo "   PDF annotation features will be limited without pdfium"
    fi

    # Check for Rust
    if ! command -v cargo &> /dev/null; then
        echo "❌ Rust/Cargo not found"
        echo "   Install: curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh"
        exit 1
    fi

    echo "✅ All dependencies found"
}

# Build
build() {
    echo "🏗️  Compiling..."
    cargo build --release
}

# Run
run() {
    echo "🚀 Running Office Suite..."
    cargo run --release
}

# Clean
clean() {
    echo "🧹 Cleaning..."
    cargo clean
}

# Install system-wide (optional)
install() {
    echo "📦 Installing to /usr/local/bin..."
    cargo install --path . --root /usr/local
}

# Main
case "${1:-build}" in
    check)
        check_deps
        ;;
    build)
        check_deps
        build
        ;;
    run)
        check_deps
        run
        ;;
    clean)
        clean
        ;;
    install)
        check_deps
        install
        ;;
    *)
        echo "Usage: $0 {check|build|run|clean|install}"
        echo "  check   - Verify dependencies only"
        echo "  build   - Build release binary (default)"
        echo "  run     - Build and run"
        echo "  clean   - Clean build artifacts"
        echo "  install - Install system-wide"
        exit 1
        ;;
esac

echo "✅ Done!"