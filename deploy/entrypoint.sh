#!/usr/bin/env bash
set -euo pipefail

mkdir -p /data/monitor/themes /data/panel

export PANEL_DB_PATH="${PANEL_DB_PATH:-/data/panel/panel.db}"
export PANEL_DATA_DIR="${PANEL_DATA_DIR:-/data/panel}"
export PANEL_MONITOR_DB="${PANEL_MONITOR_DB:-/data/monitor/monitor.db}"
export PANEL_MONITOR_THEMES_DIR="${PANEL_MONITOR_THEMES_DIR:-/data/monitor/themes}"
export PANEL_WEB_DIR="${PANEL_WEB_DIR:-/app/web/dist}"

exec /usr/local/bin/panel-server
