#!/bin/bash
set -e

# Color definitions
GREEN='\033[0;32m'
BLUE='\033[0;34m'
RED='\033[0;31m'
NC='\033[0m' # No Color

# Directories
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
API_DIR="$SCRIPT_DIR/codedroid_api"
BIN_DEPLOY_DIR="$SCRIPT_DIR/bin"

echo -e "${BLUE}==================================================${NC}"
echo -e "${GREEN}🚀 CodeDroid Android/Linux Cross-Compilation Tool${NC}"
echo -e "${BLUE}==================================================${NC}"

# Ensure we are compiling in the correct subdirectory so Cargo picks up .cargo/config.toml
cd "$API_DIR"

# 1. Compile aarch64
echo -e "\n${BLUE}[1/4] Compiling for aarch64 (ARM 64-bit)...${NC}"
cargo build --release --target aarch64-unknown-linux-musl

# 2. Compile x86_64
echo -e "\n${BLUE}[2/4] Compiling for x86_64 (Intel/AMD 64-bit)...${NC}"
cargo build --release --target x86_64-unknown-linux-musl

# 3. Strip binaries to minimize size
echo -e "\n${BLUE}[3/4] Stripping binaries to reduce size...${NC}"
AARCH64_BIN="$API_DIR/target/aarch64-unknown-linux-musl/release/codedroid_api"
X86_64_BIN="$API_DIR/target/x86_64-unknown-linux-musl/release/codedroid_api"

if command -v aarch64-linux-musl-strip &> /dev/null; then
    echo "Stripping aarch64 binary..."
    aarch64-linux-musl-strip "$AARCH64_BIN"
else
    echo "⚠️ Warning: aarch64-linux-musl-strip not found, skipping strip."
fi

if command -v x86_64-linux-musl-strip &> /dev/null; then
    echo "Stripping x86_64 binary..."
    x86_64-linux-musl-strip "$X86_64_BIN"
else
    echo "⚠️ Warning: x86_64-linux-musl-strip not found, skipping strip."
fi

# 4. Copy to Deploy Directory
echo -e "\n${BLUE}[4/4] Deploying binaries to bin/ directory...${NC}"
mkdir -p "$BIN_DEPLOY_DIR"

cp "$AARCH64_BIN" "$BIN_DEPLOY_DIR/codedroid-api-aarch64"
cp "$X86_64_BIN" "$BIN_DEPLOY_DIR/codedroid-api-x86_64"

echo -e "\n${GREEN}✅ Success! Android/Linux binaries compiled, stripped, and deployed to bin/ directory.${NC}"
echo -e "${BLUE}==================================================${NC}"
