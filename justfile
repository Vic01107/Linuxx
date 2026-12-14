# Justfile for Office Suite development
# Install: cargo install just

default: build

# Check dependencies
check:
	@echo "📋 Checking dependencies..."
	@pkg-config --exists gtk4 libadwaita-1 webkit2gtk-4.1 && echo "✅ All deps found" || (echo "❌ Missing deps" && exit 1)

# Build release
build: check
	@echo "🏗️  Building release..."
	cargo build --release

# Build debug
debug: check
	@echo "🐛 Building debug..."
	cargo build

# Run release
run: build
	@echo "🚀 Running..."
	cargo run --release

# Run debug
run-debug: debug
	@echo "🐛 Running debug..."
	cargo run

# Watch and rebuild on changes
watch:
	@echo "👀 Watching for changes..."
	cargo watch -x run

# Check code (no build)
check-code:
	@echo "🔍 Checking code..."
	cargo check

# Clippy lints
lint:
	@echo "📝 Running clippy..."
	cargo clippy --all-targets --all-features -- -D warnings

# Format code
fmt:
	@echo "✨ Formatting..."
	cargo fmt --all

# Run tests
test:
	@echo "🧪 Running tests..."
	cargo test --all

# Generate docs
docs:
	@echo "📚 Generating docs..."
	cargo doc --no-deps --open

# Clean
clean:
	@echo "🧹 Cleaning..."
	cargo clean

# Install system-wide
install: build
	@echo "📦 Installing..."
	cargo install --path . --root /usr/local

# Package as AppImage (requires appimage-builder)
appimage: build
	@echo "📦 Building AppImage..."
	# TODO: Add AppImage build steps

# Update dependencies
update:
	@echo "🔄 Updating dependencies..."
	cargo update

# Audit dependencies
audit:
	@echo "🔒 Auditing dependencies..."
	cargo audit

# Generate compile_commands.json for LSP
compile-commands:
	@echo "📝 Generating compile_commands.json..."
	cargo install --force cargo-compile-commands
	cargo compile-commands

# Development setup (run once)
setup:
	@echo "🛠️  Setting up development environment..."
	rustup component add rustfmt clippy
	cargo install cargo-watch cargo-audit cargo-compile-commands
	@echo "✅ Setup complete. Run 'just check' to verify deps."