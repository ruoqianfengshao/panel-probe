#!/usr/bin/env bash
set -euo pipefail

SERVER=""
TOKEN=""
PROBE_TOKEN=""
ALLOW_NFTABLES="0"
ARCH=$(uname -m)

while [[ $# -gt 0 ]]; do
  case "$1" in
    --server) SERVER="$2"; shift 2 ;;
    --token) TOKEN="$2"; shift 2 ;;
    --probe-token) PROBE_TOKEN="$2"; shift 2 ;;
    --enable-nftables) ALLOW_NFTABLES="1"; shift ;;
    *) echo "Unknown arg: $1"; exit 1 ;;
  esac
done

if [[ -z "$SERVER" || -z "$TOKEN" ]]; then
  echo "Usage: install-agent.sh --server <https://ctrl.example.com> --token <agent_token> [--probe-token <probe_token>] [--enable-nftables]"
  exit 1
fi

SERVER="${SERVER%/}"
case "$SERVER" in
  wss://*) HTTP_SERVER="https://${SERVER#wss://}" ;;
  ws://*) HTTP_SERVER="http://${SERVER#ws://}" ;;
  http://*|https://*) HTTP_SERVER="$SERVER" ;;
  *) HTTP_SERVER="https://${SERVER}" ;;
esac

case "$ARCH" in
  x86_64|amd64) BIN_ARCH="x86_64" ;;
  aarch64|arm64) BIN_ARCH="aarch64" ;;
  *) echo "Unsupported architecture: $ARCH"; exit 1 ;;
esac

if [[ "$(id -u)" -ne 0 ]]; then
  echo "Installer must run once with sudo/root to create the unprivileged 'panel-agent' systemd service."
  exit 1
fi

if ! id -u panel-agent >/dev/null 2>&1; then
  useradd --system --no-create-home --shell /usr/sbin/nologin panel-agent
fi

mkdir -p /opt/panel-agent/bin /var/lib/panel-agent
chown -R panel-agent:panel-agent /opt/panel-agent /var/lib/panel-agent
chmod 750 /opt/panel-agent /var/lib/panel-agent

DOWNLOAD_URL="${HTTP_SERVER}/assets/agent/node-agent-linux-${BIN_ARCH}"
echo "Downloading node-agent from ${DOWNLOAD_URL}..."
if ! curl -fsSL "$DOWNLOAD_URL" -o /opt/panel-agent/bin/node-agent.tmp; then
  echo "Panel did not host prebuilt node-agent binary; if building locally, place binary at /opt/panel-agent/bin/node-agent"
  rm -f /opt/panel-agent/bin/node-agent.tmp
else
  mv /opt/panel-agent/bin/node-agent.tmp /opt/panel-agent/bin/node-agent
  chmod 755 /opt/panel-agent/bin/node-agent
  chown panel-agent:panel-agent /opt/panel-agent/bin/node-agent
fi

CAPS="CAP_NET_BIND_SERVICE"
if [[ "$ALLOW_NFTABLES" == "1" ]]; then
  CAPS="CAP_NET_BIND_SERVICE CAP_NET_ADMIN"
fi

PROBE_ARG=""
if [[ -n "$PROBE_TOKEN" ]]; then
  PROBE_ARG="--probe-token ${PROBE_TOKEN}"
fi

cat >/etc/systemd/system/panel-agent.service <<EOF
[Unit]
Description=Panel-Probe Unified Node Agent (Non-Root Sandbox)
After=network-online.target
Wants=network-online.target

[Service]
Type=simple
User=panel-agent
Group=panel-agent
WorkingDirectory=/var/lib/panel-agent
ExecStart=/opt/panel-agent/bin/node-agent --server ${SERVER} --token ${TOKEN} --data-dir /var/lib/panel-agent ${PROBE_ARG}
Restart=always
RestartSec=5
LimitNOFILE=65535

# Least-privilege Linux capabilities (no root required)
CapabilityBoundingSet=${CAPS}
AmbientCapabilities=${CAPS}
NoNewPrivileges=yes
ProtectSystem=strict
ProtectHome=yes
PrivateTmp=yes
ReadWritePaths=/var/lib/panel-agent /opt/panel-agent

[Install]
WantedBy=multi-user.target
EOF

systemctl daemon-reload
systemctl enable panel-agent
if [[ -x /opt/panel-agent/bin/node-agent ]]; then
  systemctl restart panel-agent
  echo "panel-agent service started as unprivileged user 'panel-agent'."
else
  echo "Service registered. Place the compiled node-agent binary at /opt/panel-agent/bin/node-agent and run: systemctl start panel-agent"
fi
