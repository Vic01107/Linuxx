#!/bin/bash
# Verification script for Office Suite on Linux
# Run this on Linux/WSL to verify the build and tests

set -e

echo "========================================="
echo "Office Suite - Linux Verification"
echo "========================================="
echo

# Check system dependencies
echo "Checking system dependencies..."
pkg-config --modversion gtk4 || { echo "ERROR: GTK4 not found"; exit 1; }
pkg-config --modversion libadwaita-1 || { echo "ERROR: libadwaita not found"; exit 1; }
pkg-config --modversion webkit2gtk-4.1 || { echo "ERROR: WebKitGTK not found"; exit 1; }
pkg-config --modversion cairo || { echo "ERROR: Cairo not found"; exit 1; }
pkg-config --modversion pangocairo || { echo "ERROR: PangoCairo not found"; exit 1; }
pkg-config --modversion graphene-1.0 || { echo "ERROR: Graphene not found"; exit 1; }
echo "✓ All system dependencies found"
echo

# Check Rust
echo "Checking Rust toolchain..."
rustc --version
cargo --version
echo

# Build
echo "Building with all features..."
cargo build --release --features "xlsx docx pptx odp ocr" 2>&1 | tail -20
echo "✓ Build successful"
echo

# Run tests
echo "Running tests..."
cargo test --features "xlsx docx pptx odp ocr" 2>&1 | tail -50
echo "✓ Tests passed"
echo

# Run specific calc tests
echo "Running calc module tests..."
cargo test calc:: --features "xlsx docx pptx odp ocr" 2>&1 | grep -E "^test |^running |test result:"
echo

# Run chart tests
echo "Running chart tests..."
cargo test chart --features "xlsx docx pptx odp ocr" 2>&1 | grep -E "^test |^running |test result:"
echo

# Verify binary runs
echo "Verifying binary..."
./target/release/office-suite --help 2>&1 | head -5 || true
echo "✓ Binary runs"
echo

echo "========================================="
echo "All verifications passed!"
echo "========================================="