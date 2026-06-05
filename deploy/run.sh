#!/usr/bin/env bash
# Управление proxy-agent на сервере (без systemd).
#
#   ./run.sh start
#   ./run.sh stop
#   ./run.sh restart
#   ./run.sh status
#
# Бинарник по умолчанию: ./proxy-agent в каталоге скрипта.
# Опционально: run.conf (см. run.conf.example).

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

LISTEN="${LISTEN:-127.0.0.1:7070}"
UPSTREAM="${UPSTREAM:-http://127.0.0.1:8080}"
LOG_FILE="${LOG_FILE:-$SCRIPT_DIR/proxy-agent.log}"
PID_FILE="${PID_FILE:-$SCRIPT_DIR/proxy-agent.pid}"
PROXY_AGENT_BIN="${PROXY_AGENT_BIN:-}"

if [[ -f "$SCRIPT_DIR/run.conf" ]]; then
  # shellcheck source=/dev/null
  source "$SCRIPT_DIR/run.conf"
fi

resolve_paths() {
  if [[ -z "${PID_FILE// }" ]]; then
    PID_FILE="$SCRIPT_DIR/proxy-agent.pid"
  fi

  if [[ -z "${PROXY_AGENT_BIN// }" ]]; then
    if [[ -x "$SCRIPT_DIR/proxy-agent" ]]; then
      PROXY_AGENT_BIN="$SCRIPT_DIR/proxy-agent"
    else
      PROXY_AGENT_BIN="/usr/local/bin/proxy-agent"
    fi
  elif [[ ! -x "$PROXY_AGENT_BIN" && -x "$SCRIPT_DIR/proxy-agent" ]]; then
    echo "note: using $SCRIPT_DIR/proxy-agent (configured bin missing)" >&2
    PROXY_AGENT_BIN="$SCRIPT_DIR/proxy-agent"
  fi
}

resolve_paths

usage() {
  echo "Usage: $0 {start|stop|restart|status}"
  echo ""
  echo "  bin:      $PROXY_AGENT_BIN"
  echo "  listen:   $LISTEN"
  echo "  upstream: $UPSTREAM"
  echo "  log:      $LOG_FILE"
  echo "  pidfile:  $PID_FILE"
  exit 1
}

is_running() {
  [[ -f "$PID_FILE" ]] || return 1
  local pid
  pid="$(cat "$PID_FILE" 2>/dev/null)" || return 1
  [[ -n "$pid" ]] || return 1
  kill -0 "$pid" 2>/dev/null
}

cmd_start() {
  if is_running; then
    echo "proxy-agent already running (pid $(cat "$PID_FILE"))"
    exit 0
  fi

  if [[ ! -x "$PROXY_AGENT_BIN" ]]; then
    echo "error: binary not found or not executable: $PROXY_AGENT_BIN" >&2
    echo "hint: place proxy-agent next to run.sh or set PROXY_AGENT_BIN in run.conf" >&2
    exit 1
  fi

  local log_dir nohup_log
  log_dir="$(dirname "$LOG_FILE")"
  if [[ "$LOG_FILE" != "-" && "$log_dir" != "." ]]; then
    if ! mkdir -p "$log_dir" 2>/dev/null; then
      LOG_FILE="$SCRIPT_DIR/proxy-agent.log"
      log_dir="$SCRIPT_DIR"
      echo "note: using log file $LOG_FILE (no write access to previous path)" >&2
    fi
  fi
  nohup_log="${LOG_FILE}.nohup"
  [[ "$LOG_FILE" == "-" ]] && nohup_log="$SCRIPT_DIR/proxy-agent.nohup.log"

  echo "starting proxy-agent..."
  echo "  bin: $PROXY_AGENT_BIN"
  nohup "$PROXY_AGENT_BIN" run \
    --listen "$LISTEN" \
    --upstream "$UPSTREAM" \
    --log-file "$LOG_FILE" \
    --trust-forwarded \
    >>"$nohup_log" 2>&1 &

  echo $! >"$PID_FILE"
  sleep 0.5
  if is_running; then
    echo "started (pid $(cat "$PID_FILE"))"
  else
    echo "error: failed to start, see $nohup_log" >&2
    tail -n 20 "$nohup_log" 2>/dev/null >&2 || true
    rm -f "$PID_FILE"
    exit 1
  fi
}

cmd_stop() {
  if ! is_running; then
    rm -f "$PID_FILE"
    echo "proxy-agent is not running"
    exit 0
  fi

  local pid
  pid="$(cat "$PID_FILE")"
  echo "stopping proxy-agent (pid $pid)..."
  kill "$pid" 2>/dev/null || true

  local i=0
  while kill -0 "$pid" 2>/dev/null && [[ $i -lt 30 ]]; do
    sleep 0.2
    i=$((i + 1))
  done

  if kill -0 "$pid" 2>/dev/null; then
    echo "sending SIGKILL..."
    kill -9 "$pid" 2>/dev/null || true
  fi

  rm -f "$PID_FILE"
  echo "stopped"
}

cmd_restart() {
  cmd_stop
  cmd_start
}

cmd_status() {
  if is_running; then
    echo "proxy-agent is running (pid $(cat "$PID_FILE"))"
    echo "  bin:      $PROXY_AGENT_BIN"
    echo "  listen:   $LISTEN"
    echo "  upstream: $UPSTREAM"
    echo "  log:      $LOG_FILE"
    exit 0
  fi
  echo "proxy-agent is not running"
  exit 1
}

case "${1:-}" in
  start) cmd_start ;;
  stop) cmd_stop ;;
  restart) cmd_restart ;;
  status) cmd_status ;;
  *) usage ;;
esac
