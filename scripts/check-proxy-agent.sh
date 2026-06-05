#!/bin/sh
# Диагностика бинарника на сервере (запускать рядом с proxy-agent).
#   sh check-proxy-agent.sh ./proxy-agent

set -e
BIN="${1:-./proxy-agent}"

echo "=== file ==="
file "$BIN" 2>/dev/null || echo "file: command not found"

echo ""
echo "=== permissions ==="
ls -la "$BIN"

echo ""
echo "=== dynamic linker (glibc) ==="
if command -v ldd >/dev/null 2>&1; then
    ldd "$BIN" 2>&1 || true
else
    echo "ldd not installed"
fi

echo ""
echo "=== musl / static? ==="
if command -v readelf >/dev/null 2>&1; then
    readelf -d "$BIN" 2>/dev/null | grep -E 'NEEDED|INTERP' || true
elif command -v eu-readelf >/dev/null 2>&1; then
    eu-readelf -d "$BIN" 2>/dev/null | grep -E 'NEEDED|INTERP' || true
fi

echo ""
echo "=== dry run (exit code) ==="
"$BIN" --help >/dev/null 2>&1
echo "exit code: $?"

echo ""
echo "=== arch ==="
uname -m
echo "Ожидается: aarch64 → linux-arm64, x86_64 → linux-amd64"
