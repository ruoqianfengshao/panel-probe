# Panel-Probe

全 Rust 后端/Agent + React 控制面板的一体化多内核代理、流量转发、服务器探针与混编订阅系统。

> **在线交互演示站（无需部署）**：[https://ruoqianfengshao.github.io/panel-probe/](https://ruoqianfengshao.github.io/panel-probe/)
>
> 纯浏览器端模拟数据，支持通过右下角悬浮控制卡片一键切换 **管理端 / 车友端 / 公开订阅页**、**中英文** 与 **深浅色主题**，自由体验全部页面交互，刷新或点击重置即可恢复初始状态。

融合特性：
- **现代界面与多内核调度**（参考 `kure29/flyx`）：统一管理 `sing-box`、`Xray-core`、`Snell` 及用户态/`nftables` 端口转发，支持蓝图一键批量部署。
- **单一非 `root` Rust Agent + 原生探针更新**（嵌入 `monitor-probe/agent` 采集模块 + 网关反代 `monitor-probe/monitor`）：被控 VPS 仅运行一个沙盒进程 `panel-agent`，通过 `CAP_NET_BIND_SERVICE` 免 `root` 绑定 443 端口。
- **车友拼车与统一身份**（吸收 `MHSanaei/3x-ui` & `iluobei/miaomiaowuX`）：全局一套代理凭据自动同步全网节点、套餐配额与月度重置、客户端侧 `dialer-proxy`/`detour` 链式代理、外部订阅混编、规则集本地托管与订阅限时开关。

## 目录结构

- `crates/shared-proto`：Agent/Panel 双向协议与 SS2022 密钥派生工具
- `crates/panel-server`：Axum 控制面、SQLite WAL 数据库、ACME DNS-01、配置编译器与订阅工坊
- `crates/node-agent`：单一非 root 被控端（探针 + 多内核守护 + 端口转发 + WS/HTTPS Pull 回退）
- `vendor/monitor-agent` & `vendor/monitor-server`：未改动上游 `monitor-probe` 仓库
- `web/`：React + TypeScript + Tailwind CSS v4 管理后台与 `/s/:token` 车友自助页
- `deploy/`：`Dockerfile`、`docker-compose.yml` 与非 root `install-agent.sh`
- `docs/design.md`：架构设计、SQLite 表结构、协议规范与性能/安全 Review

## 本地开发与验证

```bash
# 0. 拉取含 monitor-probe 上游 submodule 的完整代码
git clone --recurse-submodules https://github.com/ruoqianfengshao/panel-probe.git
cd panel-probe

# 同步上游 monitor-probe 更新
git submodule update --remote

# 1. 构建前端
cd web && pnpm install && pnpm build && cd ..

# 2. 运行 Rust 全量测试与编译
cargo test --workspace
cargo build --release -p panel-server -p node-agent

# 3. 启动服务端
PANEL_MASTER_KEY="dev-secret-key" PANEL_ADMIN_PASS="admin12345" cargo run -p panel-server
```

## 节点非 root 一键接入

```bash
curl -fsSL https://ctrl.example.com/install-agent.sh | sudo bash -s -- --server https://ctrl.example.com --token <AGENT_TOKEN>
```
