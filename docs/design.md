# Panel-Probe 产品与系统架构设计方案

> 目标：打造一个 **全 Rust 后端/Agent + 现代 React 前端** 的「探针监控 + 多内核代理 + 混编订阅工坊」一体化面板。  
> 核心参考：`kure29/flyx`（现代 UI 与多内核编排）、`monitor-probe`（极简 Rust 探针与状态页）、`MHSanaei/3x-ui`（精细化配额与出站控制）、`iluobei/miaomiaowuX`（拼车套餐与订阅工坊）。

---

## 1. 产品定位与使用场景

- **目标规模**：10 人以内熟人/朋友车队，同时具备清晰的配置打包与开箱即用体验，方便开源给其他人部署“开车”。
- **设计原则**：
  1. **单一 Agent**：每台被控 VPS 只安装一个静态编译的 Rust 二进制 `node-agent`，同时承担探针上报与代理内核托管。
  2. **兼容上游探针更新**：控制面通过网关整合原生 `monitor-probe/monitor`，`node-agent` 内嵌 `monitor-probe/agent` 采集模块，持续跟随上游指标、告警与状态页主题演进。
  3. **人机解耦的统一身份**：每个用户拥有一套全局逻辑凭据（`proxy_uuid` + `proxy_password`），自动同步到其权限覆盖的所有节点内核中。
  4. **三入口解耦**：将 **公开订阅与状态页**、**管理员后台**、**Agent 控制网关** 在路由与域名配置上彻底解耦。

---

## 2. 系统架构图

```mermaid
flowchart LR
    User["朋友客户端 / 浏览器"] -->|"HTTPS /s/:token, /rules/*, /status"| GW["panel-server (Rust Axum)"]
    Admin["管理员"] -->|"独立端口/路径/内网 /admin"| GW

    subgraph ControlPlane["控制面 (单容器集成)"]
        GW -->|"内部 WS/HTTP 反代 /ws/probe & /status"| Monitor["monitor-probe/monitor (原生上游)"]
        GW --> Core["核心引擎: 配额 / 订阅工坊 / ACME / 配置编译器"]
        Core <--> DB[("SQLite WAL")]
        Core <--> LocalStore["本地缓存: 规则集 / 内核包 / 加密证书"]
    end

    subgraph VPS["被控节点 (单一 node-agent 进程)"]
        ProbeTask["Task 1: monitor-probe/agent 采集模块"] -->|"/proc & statvfs 遥测"| GW
        CtrlTask["Task 2: Control Loop (WSS + HTTPS Pull 兜底)"] -->|"进程守护 / gRPC Stats"| Kernels["sing-box / Xray-core / Snell"]
    end

    GW <-->|"WSS /ws/control & HTTPS /agent/v1/sync"| CtrlTask
```

### 2.1 三入口部署模式
| 入口 | 路径 | 访问对象 | 推荐配置 |
| :--- | :--- | :--- | :--- |
| **公开订阅与状态页** | `/s/:token`, `/rules/:id`, `/status/*` | 朋友客户端、状态页访客 | 绑定公开域名 `https://sub.example.com`（可套 Cloudflare CDN，换面板机不换链接） |
| **管理员后台** | 可配置自定义路径前缀或独立监听端口 | 仅管理员 | 建议独立端口 / Tailscale 内网 / 隐藏前缀，避免从订阅域名直接暴露登录框 |
| **Agent 网关** | `/ws/control`, `/ws/probe`, `/api/agent/v1/*`, `/assets/kernels/*` | 远程被控节点 | 独立子域名或直连 `wss://ctrl.example.com`（不建议过 CDN，保证长连接稳定） |

---

## 3. 核心模块划分

### 3.1 探针与状态页（`monitor-probe` 集成）
- `node-agent` 内部 `ProbeTask` 通过 `/ws/probe` 经由 `panel-server` 透传至内置 `monitor-probe/monitor`。
- 管理后台通过调用内部 `monitor` API 在节点抽屉页融合展示实时 CPU/内存/磁盘/网速、延迟探测与服务器成本/到期信息。
- 对外状态页直接使用 `monitor-probe` 主题体系，节点注册名做脱敏处理（如 `HK-01`），绝不泄露真实 IP 与代理端口。

### 3.2 多内核代理管理（`sing-box` + `Xray-core` + `Snell`）
- **配置在 Panel 编译，Thin Agent 执行**：Panel 根据入站定义、出站路由与有效用户列表编译完整内核配置；Agent 验证通过后原子写入并热加载，失败自动回滚 `last_known_good`。
- **入站蓝图（`inbound_templates`）**：支持一键向多台节点批量下发 `VLESS Reality`、`Hysteria2`、`TUIC v5`、`SS2022`、`AnyTLS`、`Snell` 等入站，并保留 `override_json` 逃生舱。
- **出站路由（`node_outbounds`）**：支持单机挂载 Cloudflare WARP、直连、链式 SOCKS 出口与域名分流规则。
- **内核分发加速**：Panel 统一缓存各架构内核归档并提供 `/assets/kernels/...` 分发（支持 SHA-256 校验，同时保留回源 GitHub Releases 选项）。
- **ACME 证书中心**：Panel 统一通过 Cloudflare / AliDNS / HTTP-01 申请续期，私钥加密入库，仅向引用该证书的节点加密下发。

### 3.3 车友套餐与统一身份治理
- **全局身份**：每个用户拥有一套 `proxy_uuid` + `proxy_password`（SS2022 等定长 Base64 密钥由 Panel 基于主密码确定性派生）。
- **套餐抽象（`plans`）**：通过套餐绑定节点 Tag 白名单、总流量配额、月重置日与最大并发 IP 数；用户修改或超限/过期时，Panel 触发 `hot_sync_users`（Xray gRPC）或增量配置同步。
- **双计费模式**：`sing-box` / `Xray` 支持 `per_user` 精准计量；`Snell` 等不支持多用户隔离的协议标记为 `shared_node`。

### 3.4 订阅工坊与拼车增强
- **三源混编**：Panel 自建入站节点 + 手动导入散节点 + 外部机场定时同步源（正则过滤、前缀、倍率标注）。
- **客户端链式代理编辑器**：支持在 Mihomo（`dialer-proxy`）与 sing-box（`detour`）模板中可视化编排“中转节点 -> 落地节点”，在 Phase 1 无需服务端转发即可跑通中转链路。
- **规则集本地托管（`rule_providers`）**：Panel 定时抓取远程规则集（支持 GitHub 加速代理）并落盘缓存，由 `/rules/:id` 稳定对外提供。
- **UA 自适应 + 限时防泄漏**：`/s/:token` 浏览器打开展示极简个人用量自助页；客户端打开自动识别 UA 返回 Mihomo / sing-box / Shadowrocket / Surge 配置并附带 `subscription-userinfo` 响应头；支持 `sub_enabled` 总开关与 `sub_open_until` 限时开放。

---

## 4. 数据库表结构（SQLite WAL）

> 运行时强制开启：`PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA busy_timeout = 5000;`

```sql
-- 全局系统设置
CREATE TABLE system_settings (
    key                 TEXT PRIMARY KEY,
    value_json          TEXT NOT NULL,
    updated_at          INTEGER NOT NULL
);

-- 被控节点
CREATE TABLE nodes (
    id                  TEXT PRIMARY KEY,
    name                TEXT NOT NULL,
    region_code         TEXT NOT NULL DEFAULT '',
    flag_emoji          TEXT NOT NULL DEFAULT '',
    public_host         TEXT NOT NULL,
    agent_token_hash    TEXT NOT NULL UNIQUE,          -- SHA-256 哈希存储
    probe_node_id       TEXT,
    tags_json           TEXT NOT NULL DEFAULT '[]',
    status              TEXT NOT NULL DEFAULT 'pending', -- pending | online | offline
    agent_version       TEXT NOT NULL DEFAULT '',
    applied_revision    TEXT NOT NULL DEFAULT '',
    last_seen_at        INTEGER,
    created_at          INTEGER NOT NULL
);

-- 节点内核安装与运行状态
CREATE TABLE node_kernels (
    node_id             TEXT NOT NULL REFERENCES nodes(id) ON DELETE CASCADE,
    kernel_type         TEXT NOT NULL,                 -- sing-box | xray | snell
    desired_version     TEXT NOT NULL,
    active_version      TEXT NOT NULL DEFAULT '',
    running_status      TEXT NOT NULL DEFAULT 'stopped',
    last_error          TEXT NOT NULL DEFAULT '',
    PRIMARY KEY (node_id, kernel_type)
);

-- 统一证书中心（敏感私钥 AEAD 加密）
CREATE TABLE certificates (
    id                  TEXT PRIMARY KEY,
    domain              TEXT NOT NULL UNIQUE,
    provider            TEXT NOT NULL,                 -- cloudflare | alidns | http01 | custom
    credentials_enc     BLOB,                          -- AEAD 加密 DNS API 凭证
    cert_pem            TEXT NOT NULL DEFAULT '',
    key_pem_enc         BLOB,                          -- AEAD 加密私钥
    expires_at          INTEGER,
    auto_renew          INTEGER NOT NULL DEFAULT 1,
    updated_at          INTEGER NOT NULL
);

-- 可复用入站蓝图
CREATE TABLE inbound_templates (
    id                  TEXT PRIMARY KEY,
    name                TEXT NOT NULL,
    kernel_type         TEXT NOT NULL,
    protocol            TEXT NOT NULL,
    settings_json       TEXT NOT NULL,
    created_at          INTEGER NOT NULL
);

-- 节点入站实例
CREATE TABLE inbounds (
    id                  TEXT PRIMARY KEY,
    node_id             TEXT NOT NULL REFERENCES nodes(id) ON DELETE CASCADE,
    template_id         TEXT REFERENCES inbound_templates(id) ON DELETE SET NULL,
    tag                 TEXT NOT NULL,
    kernel_type         TEXT NOT NULL,
    protocol            TEXT NOT NULL,
    listen_port         INTEGER NOT NULL,
    public_port         INTEGER,
    cert_id             TEXT REFERENCES certificates(id) ON DELETE SET NULL,
    settings_json       TEXT NOT NULL,
    override_json       TEXT NOT NULL DEFAULT '{}',
    accounting_mode     TEXT NOT NULL DEFAULT 'per_user', -- per_user | shared_node
    traffic_multiplier  REAL NOT NULL DEFAULT 1.0,
    enabled             INTEGER NOT NULL DEFAULT 1,
    UNIQUE (node_id, tag)
);

-- 节点出站与分流策略
CREATE TABLE node_outbounds (
    id                  TEXT PRIMARY KEY,
    node_id             TEXT NOT NULL REFERENCES nodes(id) ON DELETE CASCADE,
    tag                 TEXT NOT NULL,
    outbound_type       TEXT NOT NULL,                 -- direct | warp | wireguard | socks | http | https | shadowsocks
    settings_json       TEXT NOT NULL,
    routing_rules_json  TEXT NOT NULL DEFAULT '[]',
    enabled             INTEGER NOT NULL DEFAULT 1,
    UNIQUE (node_id, tag)
);

-- 套餐
CREATE TABLE plans (
    id                  TEXT PRIMARY KEY,
    name                TEXT NOT NULL,
    traffic_limit_bytes INTEGER NOT NULL DEFAULT 0,
    reset_day           INTEGER,
    max_concurrent_ips  INTEGER NOT NULL DEFAULT 0,
    allowed_tags_json   TEXT NOT NULL DEFAULT '[]',
    allowed_inbound_ids TEXT NOT NULL DEFAULT '[]',
    default_template_id TEXT,
    created_at          INTEGER NOT NULL
);

-- 管理员与车友账户
CREATE TABLE users (
    id                  TEXT PRIMARY KEY,
    username            TEXT NOT NULL UNIQUE,
    role                TEXT NOT NULL DEFAULT 'member', -- admin | member
    password_hash       TEXT,                          -- Argon2id
    plan_id             TEXT REFERENCES plans(id) ON DELETE SET NULL,
    proxy_uuid          TEXT NOT NULL UNIQUE,
    proxy_password      TEXT NOT NULL,
    sub_token           TEXT NOT NULL UNIQUE,          -- >= 128-bit CSPRNG
    sub_enabled         INTEGER NOT NULL DEFAULT 1,
    sub_open_until      INTEGER,
    traffic_limit_bytes INTEGER,
    traffic_used_up     INTEGER NOT NULL DEFAULT 0,
    traffic_used_down   INTEGER NOT NULL DEFAULT 0,
    traffic_reset_at    INTEGER,
    expires_at          INTEGER,
    max_concurrent_ips  INTEGER,
    status              TEXT NOT NULL DEFAULT 'active', -- active | exhausted | expired | disabled
    notes               TEXT NOT NULL DEFAULT '',
    created_at          INTEGER NOT NULL
);

-- 外部订阅与手动散节点池
CREATE TABLE external_sources (
    id                  TEXT PRIMARY KEY,
    name                TEXT NOT NULL,
    source_type         TEXT NOT NULL,                 -- sub_url | manual_links
    source_url          TEXT NOT NULL DEFAULT '',
    update_interval_min INTEGER NOT NULL DEFAULT 360,
    name_prefix         TEXT NOT NULL DEFAULT '',
    include_regex       TEXT NOT NULL DEFAULT '',
    exclude_regex       TEXT NOT NULL DEFAULT '',
    cached_nodes_json   TEXT NOT NULL DEFAULT '[]',
    last_synced_at      INTEGER,
    enabled             INTEGER NOT NULL DEFAULT 1
);

-- 本地托管规则集
CREATE TABLE rule_providers (
    id                  TEXT PRIMARY KEY,
    name                TEXT NOT NULL UNIQUE,
    format              TEXT NOT NULL,                 -- yaml | mrs | srs | text
    upstream_url        TEXT NOT NULL,
    use_gh_proxy        INTEGER NOT NULL DEFAULT 1,
    local_file_path     TEXT NOT NULL DEFAULT '',
    etag                TEXT NOT NULL DEFAULT '',
    last_fetched_at     INTEGER
);

-- 订阅模板与链式代理编排
CREATE TABLE sub_templates (
    id                  TEXT PRIMARY KEY,
    name                TEXT NOT NULL,
    target_client       TEXT NOT NULL,                 -- mihomo | sing-box | surge | base64
    template_body       TEXT NOT NULL,
    proxy_groups_json   TEXT NOT NULL DEFAULT '[]',
    rename_rules_json   TEXT NOT NULL DEFAULT '[]',
    updated_at          INTEGER NOT NULL
);

-- 用户级订阅混编微调
CREATE TABLE user_sub_configs (
    user_id             TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    external_source_ids TEXT NOT NULL DEFAULT '[]',
    hidden_inbound_ids  TEXT NOT NULL DEFAULT '[]',
    sub_template_id     TEXT REFERENCES sub_templates(id) ON DELETE SET NULL
);

-- 30天日级流量趋势统计
CREATE TABLE traffic_daily_stats (
    stat_date           TEXT NOT NULL,                 -- YYYY-MM-DD
    user_id             TEXT NOT NULL,
    node_id             TEXT NOT NULL,
    inbound_id          TEXT NOT NULL,
    uplink_bytes        INTEGER NOT NULL DEFAULT 0,
    downlink_bytes      INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (stat_date, user_id, node_id, inbound_id)
);

-- 审计日志
CREATE TABLE audit_logs (
    id                  INTEGER PRIMARY KEY AUTOINCREMENT,
    actor_id            TEXT NOT NULL,
    action              TEXT NOT NULL,
    target              TEXT NOT NULL,
    detail_json         TEXT NOT NULL DEFAULT '{}',
    ip                  TEXT NOT NULL DEFAULT '',
    created_at          INTEGER NOT NULL
);
```

---

## 5. `node-agent` 通信协议规范

### 5.1 传输层
- **主信道**：`WSS /ws/control`，Header 携带 `Authorization: Bearer <agent_token>`。
- **兜底信道**：当 WSS 连续失败 3 次时，自动退化为 `HTTPS POST /api/agent/v1/sync`（每 15 秒携带心跳与未确认流量，响应体返回待下发指令），WSS 恢复后切回。
- **探针信道**：同一 `node-agent` 进程内独立协程直连 `WSS /ws/probe`（由 `panel-server` 透传至 `monitor-probe/monitor`）。

### 5.2 消息信封与核心指令
```json
{ "v": 1, "type": "<msg_type>", "req_id": "<ulid>", "payload": {} }
```
1. **`hello` (Agent -> Panel)**：上报 `agent_version`、`arch`、`installed_kernels`、`applied_revision`。
2. **`sync_config` (Panel -> Agent)**：仅在 `revision` 不一致时下发；包含目标内核版本与面板加速下载 URL/SHA-256、关联证书 PEM、以及 Panel 预编译好的各内核完整配置。Agent 验证配置成功后原子替换并热加载，失败则回滚并回传 `apply_result`。
3. **`hot_sync_users` (Panel -> Agent)**：仅用户变更且入站未变时触发，调用本地 Xray gRPC API 热增删用户，不断现有连接。
4. **`traffic_report` / `traffic_ack` (双向幂等)**：Agent 每 15s 汇总上报增量流量与活跃 IP 数，收到 `traffic_ack(report_id)` 后才清除本地未确认累计器。

---

## 6. 性能与安全 Review

### 6.1 性能 Review（瓶颈识别与缓解）

| 风险点 | 潜在问题 | 设计阶段落地的解决措施 |
| :--- | :--- | :--- |
| **1. SQLite 并发写锁竞争 (`SQLITE_BUSY`)** | 多节点每 15s 上报流量、定时任务更新外部订阅/规则集、管理端操作并发写库导致锁等待甚至失败。 | 1. 开启 `WAL + synchronous=NORMAL + busy_timeout=5000`；<br>2. 引入内存 **Traffic Aggregator（MPSC Channel）**，将所有节点上报的流量增量先在内存合并，每 5~10s 由单个后台 writer 批量提交事务；<br>3. 读写连接池分离（单 writer 连接 + 多 reader 连接）。 |
| **2. 订阅与规则集高频拉取** | 10 个朋友多设备每 15 分钟自动更新订阅与 `.mrs`/`.srs` 规则集，重复模板编译或全文件读入内存引发 CPU/内存尖峰。 | 1. **订阅渲染缓存**：按 `(user_id, target_client, global_revision)` 做内存 LRU 缓存，配置变更时主动失效，同时支持 `ETag / 304`；<br>2. **规则集零拷贝发送**：`ServeFile` 流式发送磁盘缓存，不进应用层堆内存。 |
| **3. 低配 VPS (`node-agent`) 内存峰值** | 512MB 小鸡在下载/解压内核归档或高频采集内核统计时易 OOM。 | 1. 内核拉取采用流式写临时文件 + 流式算 SHA-256，不把几十 MB 二进制加载进 `Vec<u8>`；<br>2. Xray/sing-box Stats 每 15s 轮询一次，尽量通过 `hot_sync_users` 避免频繁重启内核导致内存震荡。 |
| **4. 探针 WS 透传背压** | `panel-server` 透传 `/ws/probe` 到内部 `monitor` 时若遇慢节点或异常断开，易造成连接泄漏。 | 使用轻量异步双向转发并配置严格心跳超时（如 60s 无帧断开）与有界发送队列，防止慢消费者积压内存。 |

### 6.2 安全 Review（威胁模型与加固清单）

| 威胁面 | 攻击场景 / 风险 | 必选加固措施 |
| :--- | :--- | :--- |
| **1. 订阅 Token 暴破与链接泄漏** | 公开 `/s/:token` 暴露节点地址与用户代理密码；链接转发给外人或被爬虫扫库。 | 1. `sub_token` 至少 **128-bit CSPRNG** 随机生成；<br>2. 对 `/s/:token` 施加 IP 令牌桶限流；<br>3. 支持 **关闭订阅 / 限时开放 (`sub_open_until`)**；<br>4. 一键重置用户 `sub_token + proxy_uuid + proxy_password` 秒级全网吊销。 |
| **2. 管理后台暴露与暴力破解** | 朋友通过订阅域名猜出 `/admin` 登录入口进行撞库。 | 1. 支持 **Admin 独立监听端口/域名** 或 **自定义高熵管理路径前缀**；<br>2. 管理员密码强制 `Argon2id` + 连续失败锁定 + `HttpOnly; SameSite=Strict` 会话凭证。 |
| **3. 数据库备份泄露导致的资产沦陷** | SQLite 单文件备份丢失后，其中的 Cloudflare/AliDNS API Key 与证书私钥被明文读取。 | `certificates.credentials_enc` 与 `key_pem_enc` 在入库前使用 **AEAD (`ChaCha20-Poly1305` / `AES-256-GCM`)** 加密；`MASTER_KEY` 仅从环境变量/Secret 注入，不落入数据库文件。 |
| **4. Agent 通信劫持与供应链 RCE** | `sync_config` 涉及内核下载与运行控制，若被中间人篡改或伪造 Panel，所有被控节点沦陷。 | 1. 强制 `WSS / HTTPS`；<br>2. 数据库仅存 `agent_token` 的 **SHA-256 哈希**；<br>3. 内核包强制校验 **SHA-256**（建议后续补齐 Ed25519 签名）；<br>4. `override_json` 逃生舱经过结构化白名单合并，禁止透传任何可触发外部命令执行的字段。 |
| **5. 外部订阅/规则集 SSRF 与注入** | 拉取恶意外部订阅或规则集 URL 探测面板内网（如 `169.254.169.254`），或节点名携带换行/YAML 锚点注入配置或前端 XSS。 | 1. 发起外网抓取前解析 DNS 并封禁内网/环回/保留 IP 段，禁止非 HTTP(S) 重定向，限制包体大小与超时；<br>2. 对外部节点名称剥离 `\r\n` 与控制字符，所有模板渲染通过序列化库输出结构化 YAML/JSON（绝不直接字符串拼接）；<br>3. 前端全量使用 React 安全转义，禁用 `dangerouslySetInnerHTML`。 |
| **6. 状态页 OPSEC 泄露** | 公开状态页无意中暴露落地机真实 IP、物理位置细节或代理端口。 | 同步至 `monitor-probe` 的节点名称默认脱敏为代号（如 `HK-01`），代理业务字段与探针层完全隔离。 |

### 6.3 节点端最小权限规范（非 `root` 运行确认）

经核对 `3x-ui` 与 `flyx` 的运行机制，它们默认以 `root` 运行主要是为了三件事：**绑定 `< 1024` 特权端口（如 443）**、**`3x-ui` 集成的 Fail2ban 需要调用 `iptables` 封禁 IP**、以及 **`flyx` 需要操作 `nftables` 内核表**。

在本项目中，通过架构拆分可确保 **`node-agent` 常驻运行时彻底脱离 `root`**：

1. **安装时与运行时分离**：仅在初次执行一键安装脚本（创建 `panel-agent` 系统用户、写入 `systemd` 单元）时使用一次 `sudo`/root，**进程常驻运行完全以普通系统用户 `panel-agent` 执行**。
2. **特权端口绑定（443/80）**：通过 `systemd` 配置 `AmbientCapabilities=CAP_NET_BIND_SERVICE` 配合 `CapabilityBoundingSet=CAP_NET_BIND_SERVICE`，`node-agent` 及其拉起的 `sing-box`/`Xray` 子进程均可在非 `root` 身份下安全绑定 443 端口。
3. **并发 IP 限制不动 `iptables`**：不引入需要 `NET_ADMIN`/`NET_RAW` 的 Fail2ban/iptables 方案，改为由应用层/代理内核连接统计识别异常并发并在用户维度热封禁/限流。
4. **文件系统强隔离**：`systemd` 开启 `NoNewPrivileges=yes`、`ProtectSystem=strict`、`ProtectHome=yes`、`PrivateTmp=yes`，仅对 `/var/lib/panel-agent` 与 `/opt/panel-agent` 开放写权限（同时支持无 root 自更新）。
5. **Phase 3 扩展边界**：未来若启用 `nftables` 内核转发或 Hysteria2 端口跳跃，再按需为独立隔离的极简 helper 或可选部署模式授予最小 `CAP_NET_ADMIN`（仍然不给全量 `root`）。
