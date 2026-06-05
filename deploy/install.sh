#!/usr/bin/env bash
# Установка proxy-agent из текущего каталога (распакованный linux-arm64/).
#
#   sudo ./install.sh
#
# Копирует ./proxy-agent → /usr/local/bin/proxy-agent
# и обновляет run.conf (PROXY_AGENT_BIN).

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
INSTALL_BIN="${INSTALL_BIN:-/usr/local/bin/proxy-agent}"
SOURCE_BIN="$SCRIPT_DIR/proxy-agent"

if [[ ! -f "$SOURCE_BIN" ]]; then
  echo "error: $SOURCE_BIN not found" >&2
  echo "run this script from the unpacked linux-arm64 directory" >&2
  exit 1
fi

if [[ "$(id -u)" -ne 0 ]]; then
  echo "error: root required to install to $INSTALL_BIN" >&2
  echo "run: sudo $0" >&2
  exit 1
fi

echo "installing $SOURCE_BIN → $INSTALL_BIN"
install -m 755 "$SOURCE_BIN" "$INSTALL_BIN"

if [[ -x "$INSTALL_BIN" ]]; then
  echo "ok: $INSTALL_BIN installed"
else
  echo "error: installed binary is not executable" >&2
  exit 1
fi

RUN_CONF="$SCRIPT_DIR/run.conf"
if [[ -f "$RUN_CONF" ]]; then
  if grep -q '^PROXY_AGENT_BIN=' "$RUN_CONF" 2>/dev/null; then
    sed -i.bak "s|^PROXY_AGENT_BIN=.*|PROXY_AGENT_BIN=\"$INSTALL_BIN\"|" "$RUN_CONF"
    rm -f "$RUN_CONF.bak"
  else
    echo "PROXY_AGENT_BIN=\"$INSTALL_BIN\"" >>"$RUN_CONF"
  fi
else
  cp "$SCRIPT_DIR/run.conf.example" "$RUN_CONF" 2>/dev/null || true
  if [[ -f "$RUN_CONF" ]]; then
    {
      echo "PROXY_AGENT_BIN=\"$INSTALL_BIN\""
      echo 'LISTEN="127.0.0.1:7070"'
      echo 'UPSTREAM="http://127.0.0.1:8080"'
      echo 'LOG_FILE="./proxy-agent.log"'
    } >"$RUN_CONF"
  fi
fi

echo ""
echo "installed. Next:"
echo "  cd $SCRIPT_DIR"
echo "  ./run.sh start"
echo "  ./run.sh status"
