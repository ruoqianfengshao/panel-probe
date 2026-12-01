#!/usr/bin/env bash
set -euo pipefail

mkdir -p /data/monitor /data/panel

if [[ -x /usr/local/bin/monitor-hub ]]; then
  echo "Starting embedded monitor-probe/monitor on 127.0.0.1:3001..."
  /usr/local/bin/monitor-hub \
    --listen 127.0.0.1:3001 \
    --db /data/monitor/monitor.db \
    --themes /data/monitor/themes &
fi

export PANEL_MONITOR_URL="${PANEL_MONITOR_URL:-http://127.0.0.1:3001}"
export PANEL_DB_PATH="${PANEL_DB_PATH:-/data/panel/panel.db}"
export PANEL_DATA_DIR="${PANEL_DATA_DIR:-/data/panel}"
export PANEL_WEB_DIR="${PANEL_WEB_DIR:-/app/web/dist}"

exec /usr/local/bin/panel-server
