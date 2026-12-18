import type { TranslateVars } from './i18n';

export type AuditChipColor =
  | 'default'
  | 'primary'
  | 'secondary'
  | 'success'
  | 'warning'
  | 'danger';

export type AuditTranslateFn = (zh: string, vars?: TranslateVars) => string;

export const AUDIT_ACTION_META: Record<
  string,
  { label: string; color: AuditChipColor }
> = {
  login: { label: '账号登录', color: 'success' },
  passkey_login: { label: 'Passkey 登录', color: 'success' },
  totp_enable: { label: '开启两步验证', color: 'primary' },
  totp_disable: { label: '关闭两步验证', color: 'warning' },
  create_node: { label: '新增节点', color: 'primary' },
  sync_probe_nodes: { label: '同步探针节点', color: 'primary' },
  node_op: { label: '节点远程操作', color: 'secondary' },
  upsert_tunnel: { label: '配置转发隧道', color: 'primary' },
  delete_tunnel: { label: '删除转发隧道', color: 'danger' },
  create_user: { label: '新增用户', color: 'primary' },
  reset_creds: { label: '重置用户凭据', color: 'warning' },
  block_user_ip: { label: '封禁用户 IP', color: 'danger' },
  unblock_user_ip: { label: '解封用户 IP', color: 'success' },
  ip_limit_exceeded: { label: '超并发 IP 风控', color: 'danger' },
  sub_fetch: { label: '拉取订阅', color: 'default' },
  update_settings: { label: '修改系统设置', color: 'secondary' },
  download_backup: { label: '导出数据库备份', color: 'secondary' },
  import_json_backup: { label: '导入 JSON 恢复', color: 'warning' },
  gist_backup_push: { label: '上传 Gist 云备份', color: 'primary' },
  gist_backup_restore: { label: '从 Gist 恢复备份', color: 'warning' },
  update_probe_settings: { label: '修改探针设置', color: 'secondary' },
  install_probe_theme: { label: '安装探针主题', color: 'primary' },
  upload_probe_theme: { label: '上传探针主题', color: 'primary' },
  save_probe_theme_config: { label: '保存探针主题配置', color: 'secondary' },
  update_probe_theme: { label: '更新探针主题', color: 'secondary' },
  delete_probe_theme: { label: '删除探针主题', color: 'danger' },
};

export const AUDIT_NODE_OP_LABELS: Record<string, string> = {
  restart_kernel: '重启代理内核',
  restart_agent: '重启 Agent',
  diagnose_forward: '诊断端口转发',
  status: '查询节点状态',
};

export function parseAuditDetail(raw: any): Record<string, any> | null {
  if (!raw) return null;
  if (typeof raw === 'object') return raw;
  if (typeof raw === 'string') {
    const trimmed = raw.trim();
    if (!trimmed || trimmed === '{}') return null;
    try {
      const parsed = JSON.parse(trimmed);
      return parsed && typeof parsed === 'object' ? parsed : null;
    } catch {
      return { raw: trimmed };
    }
  }
  return null;
}

export function formatAuditDetailText(
  action: string,
  detailObj: Record<string, any> | null,
  t: AuditTranslateFn
): string {
  if (!detailObj) return '';
  if (detailObj.raw) return String(detailObj.raw);

  const parts: string[] = [];
  if (action === 'login' && detailObj.role) {
    parts.push(
      t('角色: {role}', {
        role: detailObj.role === 'admin' ? t('管理员') : t('普通用户'),
      })
    );
  }
  if (action === 'passkey_login' && detailObj.pk) {
    parts.push(t('Passkey 设备: {pk}', { pk: detailObj.pk }));
  }
  if (action === 'node_op' && detailObj.op) {
    const opLabel = AUDIT_NODE_OP_LABELS[detailObj.op]
      ? t(AUDIT_NODE_OP_LABELS[detailObj.op])
      : detailObj.op;
    parts.push(t('指令: {op}', { op: opLabel }));
  }
  if (detailObj.ip) {
    parts.push(t('目标 IP: {ip}', { ip: detailObj.ip }));
  }
  if (action === 'ip_limit_exceeded') {
    if (detailObj.active_ips !== undefined && detailObj.limit !== undefined) {
      parts.push(
        t('在线 IP {active} / 上限 {limit}', {
          active: detailObj.active_ips,
          limit: detailObj.limit,
        })
      );
    }
    if (detailObj.action) {
      parts.push(t('执行动作: {action}', { action: detailObj.action }));
    }
  }
  if (detailObj.summary && typeof detailObj.summary === 'object') {
    const s = detailObj.summary;
    parts.push(
      t('导入统计: 节点 {nodes} / 入站 {inbounds} / 用户 {users} / 转发 {forwards}', {
        nodes: s.nodes_imported ?? 0,
        inbounds: s.inbounds_imported ?? 0,
        users: s.users_imported ?? 0,
        forwards: s.forwards_imported ?? 0,
      })
    );
  }
  if (action === 'sub_fetch' && detailObj.ua) {
    parts.push(`UA: ${detailObj.ua}`);
  }
  if (parts.length > 0) return parts.join(' · ');

  return Object.entries(detailObj)
    .filter(([, v]) => v !== null && v !== '' && v !== undefined)
    .map(([k, v]) => `${k}: ${typeof v === 'object' ? JSON.stringify(v) : v}`)
    .join(' · ');
}

export function resolveAuditActor(
  actorId: string | undefined,
  userMap: Record<string, string>,
  t: AuditTranslateFn
): string {
  if (!actorId) return t('系统自动');
  if (actorId === 'system') return t('系统自动');
  return userMap[actorId] || actorId;
}

export function resolveAuditTarget(
  target: string | undefined,
  nodeMap: Record<string, string>,
  userMap: Record<string, string>,
  t: AuditTranslateFn
): string {
  if (!target) return '';
  if (target === 'system_settings') return t('系统全局设置');
  if (target === 'panel.db') return t('主数据库 (panel.db)');
  if (target === 'monitor.db') return t('探针数据库 (monitor.db)');
  if (target === 'nodes') return t('全部探针节点');
  if (target === 'system') return t('系统配置');
  return nodeMap[target] || userMap[target] || target;
}
