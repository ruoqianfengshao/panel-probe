import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  AlertTriangle,
  ArrowDown,
  ArrowUp,
  CheckCircle2,
  Copy,
  GitBranch,
  Link2,
  Maximize2,
  Plus,
  Sparkles,
  Trash2,
  Waypoints,
  X,
  ZoomIn,
  ZoomOut,
} from 'lucide-react';
import { cn } from '../lib/utils';
import { useI18n } from '../lib/i18n';
import { Button } from './ui/button';
import { Chip } from './ui/badge';
import { Input, Select, Switch } from './ui/input';

export interface VisualGroup {
  name: string;
  type: string;
  include_all: boolean;
  filter_regex: string;
  extra_proxies: string[];
  dialer_proxy?: string;
  url?: string;
  interval?: number;
}

export interface NodeCandidate {
  name: string;
  source: string;
}

interface Pos {
  x: number;
  y: number;
}

interface WireDrag {
  fromIdx: number;
  kind: 'extra' | 'dialer';
  startX: number;
  startY: number;
  curX: number;
  curY: number;
  hoverTargetKey?: string;
}

interface EdgeItem {
  id: string;
  kind: 'extra' | 'dialer';
  fromIdx: number;
  fromName: string;
  toKey: string; // group:<idx> or builtin:DIRECT / builtin:REJECT
  toName: string;
  inCycle?: boolean;
}

const CARD_W = 248;
const CARD_H = 152;
const IN_PORT_X = Math.round(CARD_W / 2);
const EXTRA_PORT_X = Math.round(CARD_W * 0.3);
const DIALER_PORT_X = Math.round(CARD_W * 0.7);
const SINK_W = 148;
const SINK_H = 56;
const BUILTINS = ['DIRECT', 'REJECT'] as const;

function autoLayoutPositions(groups: VisualGroup[]): Record<string, Pos> {
  const nameToIdx = new Map<string, number>();
  groups.forEach((g, i) => nameToIdx.set(g.name, i));

  // Topological depth from root selectors (`include` -> sub-groups, `dialer` -> relay)
  const inDegree = new Array(groups.length).fill(0);
  const outgoing: number[][] = groups.map(() => []);

  groups.forEach((g, fromIdx) => {
    const targets = new Set<number>();
    (g.extra_proxies || []).forEach((t) => {
      const ti = nameToIdx.get(t);
      if (ti !== undefined && ti !== fromIdx) targets.add(ti);
    });
    if (g.dialer_proxy) {
      const di = nameToIdx.get(g.dialer_proxy);
      if (di !== undefined && di !== fromIdx) targets.add(di);
    }
    targets.forEach((ti) => {
      outgoing[fromIdx].push(ti);
      inDegree[ti] += 1;
    });
  });

  // BFS-like longest path layering top-to-bottom (entry -> sub-groups -> relay -> DIRECT)
  const layer = new Array(groups.length).fill(0);
  const queue: number[] = [];
  for (let i = 0; i < groups.length; i++) {
    if (inDegree[i] === 0) queue.push(i);
  }
  if (queue.length === 0 && groups.length > 0) queue.push(0);

  const visits = new Array(groups.length).fill(0);
  while (queue.length > 0) {
    const u = queue.shift()!;
    for (const v of outgoing[u]) {
      if (layer[v] < layer[u] + 1 && visits[v] < groups.length + 2) {
        layer[v] = layer[u] + 1;
        visits[v] += 1;
        queue.push(v);
      }
    }
  }

  const maxLayer = Math.max(0, ...layer);
  const buckets = new Map<number, number[]>();
  layer.forEach((l, idx) => {
    const arr = buckets.get(l) || [];
    arr.push(idx);
    buckets.set(l, arr);
  });

  const positions: Record<string, Pos> = {};
  const colGap = CARD_W + 44;
  const rowGap = CARD_H + 86;
  const padX = 40;
  const padY = 36;

  let maxCols: number = BUILTINS.length;
  for (let l = 0; l <= maxLayer; l++) {
    maxCols = Math.max(maxCols, (buckets.get(l) || []).length);
  }
  const totalWidth = Math.max(maxCols * colGap - 44, BUILTINS.length * (SINK_W + 32));

  for (let l = 0; l <= maxLayer; l++) {
    const list = buckets.get(l) || [];
    const rowWidth = list.length * colGap - 44;
    const startX = padX + Math.max(0, (totalWidth - rowWidth) / 2);
    list.forEach((idx, c) => {
      positions[`group:${idx}`] = {
        x: Math.round(startX + c * colGap),
        y: padY + l * rowGap,
      };
    });
  }

  // Place DIRECT / REJECT cleanly in the bottom sink row
  const sinkRowY = padY + (maxLayer + 1) * rowGap;
  const sinkRowWidth = BUILTINS.length * SINK_W + (BUILTINS.length - 1) * 40;
  const sinkStartX = padX + Math.max(0, (totalWidth - sinkRowWidth) / 2);
  BUILTINS.forEach((b, i) => {
    positions[`builtin:${b}`] = {
      x: Math.round(sinkStartX + i * (SINK_W + 40)),
      y: sinkRowY,
    };
  });

  return positions;
}

function cubicPath(
  x1: number,
  y1: number,
  x2: number,
  y2: number,
  spreadOffset = 0
) {
  const dx = x2 - x1;
  const dy = y2 - y1;

  // Backward or near-horizontal edge: route around cards instead of cutting through them
  if (dy < 28) {
    const loopOut = Math.min(110, Math.max(56, Math.abs(dy) * 0.25 + 48));
    const detourX = Math.abs(dx) < 40 ? (dx >= 0 ? 84 : -84) : dx * 0.15;
    const c1x = x1 + detourX + spreadOffset;
    const c1y = y1 + loopOut;
    const c2x = x2 - detourX + spreadOffset;
    const c2y = y2 - loopOut;
    const path = `M ${x1} ${y1} C ${c1x} ${c1y}, ${c2x} ${c2y}, ${x2} ${y2}`;
    const midX = 0.125 * x1 + 0.375 * c1x + 0.375 * c2x + 0.125 * x2;
    const midY = 0.125 * y1 + 0.375 * c1y + 0.375 * c2y + 0.125 * y2;
    return { path, midX, midY };
  }

  const handle = Math.max(44, Math.min(140, dy * 0.48));
  const c1x = x1 + spreadOffset;
  const c2x = x2 + spreadOffset * 0.5;
  const c1y = y1 + handle;
  const c2y = y2 - handle;
  const path = `M ${x1} ${y1} C ${c1x} ${c1y}, ${c2x} ${c2y}, ${x2} ${y2}`;
  // Cubic midpoint at t = 0.5
  const midX = 0.125 * x1 + 0.375 * c1x + 0.375 * c2x + 0.125 * x2;
  const midY = 0.125 * y1 + 0.375 * c1y + 0.375 * c2y + 0.125 * y2;
  return { path, midX, midY };
}

function detectDialerCycles(groups: VisualGroup[]): Set<string> {
  const nameToGroup = new Map<string, VisualGroup>();
  groups.forEach((g) => nameToGroup.set(g.name, g));
  const cyclic = new Set<string>();

  for (const g of groups) {
    const seen = new Set<string>();
    let cur: string | undefined = g.name;
    while (cur) {
      if (seen.has(cur)) {
        seen.forEach((s) => cyclic.add(s));
        break;
      }
      seen.add(cur);
      const next: string | undefined = nameToGroup
        .get(cur)
        ?.dialer_proxy?.trim();
      if (!next) break;
      if (next === g.name) {
        seen.forEach((s) => cyclic.add(s));
        break;
      }
      cur = next;
    }
  }
  return cyclic;
}

export function GroupFlowEditor({
  groups,
  onChange,
  candidates = [],
  selectedIdx: controlledSelectedIdx,
  onSelectedIdxChange,
}: {
  groups: VisualGroup[];
  onChange: (next: VisualGroup[]) => void;
  candidates?: NodeCandidate[];
  selectedIdx?: number;
  onSelectedIdxChange?: (idx: number) => void;
}) {
  const { t } = useI18n();
  const [internalSelectedIdx, setInternalSelectedIdx] = useState<number>(0);
  const selectedIdx = controlledSelectedIdx ?? internalSelectedIdx;
  const setSelectedIdx = useCallback(
    (next: number) => {
      if (onSelectedIdxChange) onSelectedIdxChange(next);
      else setInternalSelectedIdx(next);
    },
    [onSelectedIdxChange]
  );
  const [positions, setPositions] = useState<Record<string, Pos>>(() =>
    autoLayoutPositions(groups)
  );
  const [pan, setPan] = useState<Pos>({ x: 0, y: 0 });
  const [zoom, setZoom] = useState<number>(1);
  const [hoveredEdge, setHoveredEdge] = useState<string | null>(null);
  const [wireDrag, setWireDrag] = useState<WireDrag | null>(null);
  const [newExtraInput, setNewExtraInput] = useState('');

  const canvasRef = useRef<HTMLDivElement>(null);
  const dragRef = useRef<{
    type: 'node' | 'pan';
    key?: string;
    startClientX: number;
    startClientY: number;
    origX: number;
    origY: number;
  } | null>(null);

  // Keep selectedIdx valid when groups shrink/grow
  useEffect(() => {
    if (groups.length === 0) {
      setSelectedIdx(-1);
    } else if (selectedIdx < 0 || selectedIdx >= groups.length) {
      setSelectedIdx(0);
    }
  }, [groups.length, selectedIdx, setSelectedIdx]);

  // Fill in positions for newly added nodes without destroying user's custom coordinates
  useEffect(() => {
    setPositions((prev) => {
      const auto = autoLayoutPositions(groups);
      let changed = false;
      const next: Record<string, Pos> = { ...prev };
      Object.keys(auto).forEach((k) => {
        if (!next[k]) {
          next[k] = auto[k];
          changed = true;
        }
      });
      return changed ? next : prev;
    });
  }, [groups]);

  const fitViewToPositions = useCallback(
    (posMap: Record<string, Pos>) => {
      const rect = canvasRef.current?.getBoundingClientRect();
      const entries = Object.entries(posMap);
      if (!rect || entries.length === 0) {
        setPan({ x: 0, y: 0 });
        setZoom(1);
        return;
      }
      let minX = Infinity;
      let minY = Infinity;
      let maxX = -Infinity;
      let maxY = -Infinity;
      for (const [key, p] of entries) {
        const w = key.startsWith('builtin:') ? SINK_W : CARD_W;
        const h = key.startsWith('builtin:') ? SINK_H : CARD_H;
        minX = Math.min(minX, p.x);
        minY = Math.min(minY, p.y);
        maxX = Math.max(maxX, p.x + w);
        maxY = Math.max(maxY, p.y + h);
      }
      const contentW = Math.max(1, maxX - minX);
      const contentH = Math.max(1, maxY - minY);
      const pad = 28;
      const scaleX = (rect.width - pad * 2) / contentW;
      const scaleY = (rect.height - pad * 2) / contentH;
      const nextZoom = Math.max(0.45, Math.min(1, +Math.min(scaleX, scaleY).toFixed(2)));
      const nextPanX = Math.round((rect.width - contentW * nextZoom) / 2 - minX * nextZoom);
      const nextPanY = Math.round(
        contentH * nextZoom <= rect.height - pad * 2
          ? (rect.height - contentH * nextZoom) / 2 - minY * nextZoom
          : pad - minY * nextZoom
      );
      setZoom(nextZoom);
      setPan({ x: nextPanX, y: nextPanY });
    },
    []
  );

  const handleAutoLayout = useCallback(() => {
    const nextPos = autoLayoutPositions(groups);
    setPositions(nextPos);
    fitViewToPositions(nextPos);
  }, [groups, fitViewToPositions]);

  // Fit view once after initial mount when canvas has measured dimensions
  const didInitialFitRef = useRef(false);
  useEffect(() => {
    if (didInitialFitRef.current) return;
    didInitialFitRef.current = true;
    requestAnimationFrame(() => {
      fitViewToPositions(positionsRef.current);
    });
  }, [fitViewToPositions]);

  // Mouse wheel / trackpad scroll to pan, Ctrl/Cmd + wheel (or pinch) to zoom at cursor
  useEffect(() => {
    const el = canvasRef.current;
    if (!el) return;
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      if (e.ctrlKey || e.metaKey) {
        const rect = el.getBoundingClientRect();
        const curZ = zoomRef.current;
        const curPan = panRef.current;
        const factor = e.deltaY < 0 ? 1.08 : 0.92;
        const nextZ = Math.max(0.45, Math.min(1.6, +(curZ * factor).toFixed(2)));
        if (nextZ === curZ) return;
        const mx = e.clientX - rect.left;
        const my = e.clientY - rect.top;
        const worldX = (mx - curPan.x) / curZ;
        const worldY = (my - curPan.y) / curZ;
        setZoom(nextZ);
        setPan({
          x: mx - worldX * nextZ,
          y: my - worldY * nextZ,
        });
      } else {
        setPan((prev) => ({
          x: prev.x - e.deltaX,
          y: prev.y - e.deltaY,
        }));
      }
    };
    el.addEventListener('wheel', onWheel, { passive: false });
    return () => el.removeEventListener('wheel', onWheel);
  }, []);

  // Precompute regex matches per group against actual nodes
  const matchedByIdx = useMemo(() => {
    return groups.map((g) => {
      if (!candidates.length) return [] as NodeCandidate[];
      if (g.filter_regex?.trim()) {
        try {
          const re = new RegExp(g.filter_regex.trim(), 'i');
          return candidates.filter((c) => re.test(c.name));
        } catch {
          return [] as NodeCandidate[];
        }
      }
      return g.include_all ? candidates : [];
    });
  }, [groups, candidates]);

  const cyclicNames = useMemo(() => detectDialerCycles(groups), [groups]);

  // Build visible edges between group cards & DIRECT/REJECT
  const edges = useMemo<EdgeItem[]>(() => {
    const nameToIdx = new Map<string, number>();
    groups.forEach((g, i) => nameToIdx.set(g.name, i));
    const list: EdgeItem[] = [];

    groups.forEach((g, fromIdx) => {
      (g.extra_proxies || []).forEach((target) => {
        const ti = nameToIdx.get(target);
        if (ti !== undefined && ti !== fromIdx) {
          list.push({
            id: `extra:${fromIdx}->group:${ti}`,
            kind: 'extra',
            fromIdx,
            fromName: g.name,
            toKey: `group:${ti}`,
            toName: target,
          });
        } else if (target === 'DIRECT' || target === 'REJECT') {
          list.push({
            id: `extra:${fromIdx}->builtin:${target}`,
            kind: 'extra',
            fromIdx,
            fromName: g.name,
            toKey: `builtin:${target}`,
            toName: target,
          });
        }
      });

      const dp = g.dialer_proxy?.trim();
      if (dp) {
        const di = nameToIdx.get(dp);
        if (di !== undefined) {
          list.push({
            id: `dialer:${fromIdx}->group:${di}`,
            kind: 'dialer',
            fromIdx,
            fromName: g.name,
            toKey: `group:${di}`,
            toName: dp,
            inCycle: cyclicNames.has(g.name) && cyclicNames.has(dp),
          });
        }
      }
    });

    return list;
  }, [groups, cyclicNames]);

  const wireDragRef = useRef<WireDrag | null>(null);
  wireDragRef.current = wireDrag;
  const groupsRef = useRef(groups);
  groupsRef.current = groups;
  const positionsRef = useRef(positions);
  positionsRef.current = positions;
  const zoomRef = useRef(zoom);
  zoomRef.current = zoom;
  const panRef = useRef(pan);
  panRef.current = pan;
  const onChangeRef = useRef(onChange);
  onChangeRef.current = onChange;

  // Global mouse move / up handlers for card dragging, panning, and wire connection
  useEffect(() => {
    const onMouseMove = (e: MouseEvent) => {
      const z = zoomRef.current;
      const curPan = panRef.current;
      const curGroups = groupsRef.current;
      const curPositions = positionsRef.current;
      const activeWire = wireDragRef.current;

      if (dragRef.current) {
        const d = dragRef.current;
        if (d.type === 'pan') {
          setPan({
            x: d.origX + (e.clientX - d.startClientX),
            y: d.origY + (e.clientY - d.startClientY),
          });
        } else if (d.type === 'node' && d.key) {
          const dx = (e.clientX - d.startClientX) / z;
          const dy = (e.clientY - d.startClientY) / z;
          setPositions((prev) => ({
            ...prev,
            [d.key!]: { x: d.origX + dx, y: d.origY + dy },
          }));
        }
      }

      if (activeWire) {
        const rect = canvasRef.current?.getBoundingClientRect();
        if (!rect) return;
        const pt = {
          x: (e.clientX - rect.left - curPan.x) / z,
          y: (e.clientY - rect.top - curPan.y) / z,
        };
        let hitKey: string | undefined;
        for (let i = 0; i < curGroups.length; i++) {
          if (i === activeWire.fromIdx) continue;
          const p = curPositions[`group:${i}`];
          if (
            p &&
            pt.x >= p.x - 10 &&
            pt.x <= p.x + CARD_W + 10 &&
            pt.y >= p.y - 8 &&
            pt.y <= p.y + CARD_H + 8
          ) {
            hitKey = `group:${i}`;
            break;
          }
        }
        if (!hitKey && activeWire.kind === 'extra') {
          for (const b of BUILTINS) {
            const p = curPositions[`builtin:${b}`];
            if (
              p &&
              pt.x >= p.x - 10 &&
              pt.x <= p.x + SINK_W + 10 &&
              pt.y >= p.y - 8 &&
              pt.y <= p.y + SINK_H + 8
            ) {
              hitKey = `builtin:${b}`;
              break;
            }
          }
        }
        setWireDrag((prev) =>
          prev
            ? { ...prev, curX: pt.x, curY: pt.y, hoverTargetKey: hitKey }
            : null
        );
      }
    };

    const onMouseUp = () => {
      dragRef.current = null;
      const activeWire = wireDragRef.current;
      if (activeWire) {
        const curGroups = groupsRef.current;
        if (activeWire.hoverTargetKey) {
          const targetName = activeWire.hoverTargetKey.startsWith('group:')
            ? curGroups[Number(activeWire.hoverTargetKey.slice(6))]?.name
            : activeWire.hoverTargetKey.slice(8);
          if (targetName) {
            const next = [...curGroups];
            const src = next[activeWire.fromIdx];
            if (src && activeWire.kind === 'extra') {
              const cur = src.extra_proxies || [];
              if (!cur.includes(targetName)) {
                next[activeWire.fromIdx] = {
                  ...src,
                  extra_proxies: [...cur, targetName],
                };
                onChangeRef.current(next);
              }
            } else if (
              src &&
              activeWire.kind === 'dialer' &&
              activeWire.hoverTargetKey.startsWith('group:')
            ) {
              next[activeWire.fromIdx] = {
                ...src,
                dialer_proxy: targetName,
              };
              onChangeRef.current(next);
            }
          }
        }
        setWireDrag(null);
      }
    };

    window.addEventListener('mousemove', onMouseMove);
    window.addEventListener('mouseup', onMouseUp);
    return () => {
      window.removeEventListener('mousemove', onMouseMove);
      window.removeEventListener('mouseup', onMouseUp);
    };
  }, []);

  const startNodeDrag = (
    e: React.MouseEvent,
    key: string,
    selectIdx?: number
  ) => {
    if ((e.target as HTMLElement).closest('[data-port="true"]')) return;
    e.stopPropagation();
    if (selectIdx !== undefined) setSelectedIdx(selectIdx);
    const cur = positions[key] || { x: 40, y: 40 };
    dragRef.current = {
      type: 'node',
      key,
      startClientX: e.clientX,
      startClientY: e.clientY,
      origX: cur.x,
      origY: cur.y,
    };
  };

  const startWireDrag = (
    e: React.MouseEvent,
    fromIdx: number,
    kind: 'extra' | 'dialer'
  ) => {
    e.stopPropagation();
    e.preventDefault();
    const pos = positions[`group:${fromIdx}`] || { x: 0, y: 0 };
    const startX =
      pos.x + (kind === 'extra' ? EXTRA_PORT_X : DIALER_PORT_X);
    const startY = pos.y + CARD_H;
    setSelectedIdx(fromIdx);
    setWireDrag({
      fromIdx,
      kind,
      startX,
      startY,
      curX: startX + 30,
      curY: startY,
    });
  };

  const disconnectEdge = (edge: EdgeItem) => {
    const next = [...groups];
    const g = next[edge.fromIdx];
    if (!g) return;
    if (edge.kind === 'extra') {
      next[edge.fromIdx] = {
        ...g,
        extra_proxies: (g.extra_proxies || []).filter((x) => x !== edge.toName),
      };
    } else {
      next[edge.fromIdx] = { ...g, dialer_proxy: '' };
    }
    onChange(next);
  };

  const addGroup = (preset?: Partial<VisualGroup>) => {
    const baseName = preset?.name || t('🌐 新策略组');
    let unique = baseName;
    let suffix = 2;
    const existing = new Set(groups.map((g) => g.name));
    while (existing.has(unique)) {
      unique = `${baseName} ${suffix++}`;
    }
    const newGroup: VisualGroup = {
      name: unique,
      type: preset?.type || 'select',
      include_all: preset?.include_all ?? true,
      filter_regex: preset?.filter_regex || '',
      extra_proxies: preset?.extra_proxies || [],
      dialer_proxy: preset?.dialer_proxy || '',
    };
    const next = [...groups, newGroup];
    onChange(next);
    setSelectedIdx(next.length - 1);
  };

  const updateGroup = (idx: number, patch: Partial<VisualGroup>) => {
    const oldName = groups[idx]?.name;
    const newName = patch.name;
    const next = groups.map((g, i) => {
      if (i === idx) return { ...g, ...patch };
      // Propagate rename automatically across sibling references!
      if (newName !== undefined && oldName && newName !== oldName) {
        return {
          ...g,
          extra_proxies: (g.extra_proxies || []).map((x) =>
            x === oldName ? newName : x
          ),
          dialer_proxy:
            g.dialer_proxy === oldName ? newName : g.dialer_proxy,
        };
      }
      return g;
    });
    onChange(next);
  };

  const deleteGroup = (idx: number) => {
    const victim = groups[idx]?.name;
    const next = groups
      .filter((_, i) => i !== idx)
      .map((g) => ({
        ...g,
        extra_proxies: (g.extra_proxies || []).filter((x) => x !== victim),
        dialer_proxy: g.dialer_proxy === victim ? '' : g.dialer_proxy,
      }));
    onChange(next);
    setSelectedIdx(Math.max(0, idx - 1));
  };

  const moveGroup = (idx: number, dir: -1 | 1) => {
    const target = idx + dir;
    if (target < 0 || target >= groups.length) return;
    const next = [...groups];
    [next[idx], next[target]] = [next[target], next[idx]];
    onChange(next);
    setSelectedIdx(target);
  };

  const selected = selectedIdx >= 0 ? groups[selectedIdx] : null;
  const selectedMatches =
    selectedIdx >= 0 ? matchedByIdx[selectedIdx] || [] : [];

  // Build dialer_proxy options (sibling groups + cluster nodes)
  const dialerOptions = useMemo(() => {
    const opts: { value: string; label: string; group?: string }[] = [
      { value: '', label: t('不使用跳板（直接出站）') },
    ];
    groups.forEach((g, idx) => {
      if (idx !== selectedIdx && g.name.trim()) {
        opts.push({
          value: g.name,
          label: `${g.name} (${g.type})`,
          group: t('策略组作为前置跳板'),
        });
      }
    });
    const seenNodes = new Set<string>();
    candidates.forEach((c) => {
      if (!seenNodes.has(c.name)) {
        seenNodes.add(c.name);
        opts.push({
          value: c.name,
          label: `${c.name}`,
          group: t('指定单节点作为前置跳板'),
        });
      }
    });
    return opts;
  }, [groups, selectedIdx, candidates, t]);

  return (
    <div className="overflow-hidden rounded-xl border border-divider bg-content1">
      {/* Top Flow Toolbar */}
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-divider/70 bg-default-50/50 px-3.5 py-2.5">
        <div className="flex flex-wrap items-center gap-1.5">
          <Button size="xs" variant="default" onClick={() => addGroup()}>
            <Plus className="h-3.5 w-3.5" />
            <span>{t('添加策略组')}</span>
          </Button>
          <Button
            size="xs"
            variant="outline"
            onClick={() =>
              addGroup({
                name: t('✈️ 专线中转组'),
                type: 'url-test',
                include_all: true,
              })
            }
          >
            <Waypoints className="h-3.5 w-3.5" />
            <span>{t('+ 专线中转模板组')}</span>
          </Button>
          <Button
            size="xs"
            variant="outline"
            onClick={() =>
              addGroup({
                name: t('🏠 落地组'),
                type: 'select',
                include_all: true,
                dialer_proxy:
                  groups.find((g) => g.name.includes('中转'))?.name || '',
              })
            }
          >
            <Link2 className="h-3.5 w-3.5" />
            <span>{t('+ 链式落地组')}</span>
          </Button>
        </div>

        <div className="flex items-center gap-2">
          <div className="hidden sm:flex items-center gap-3 text-[11px] text-default-500 mr-2">
            <span className="inline-flex items-center gap-1.5">
              <span className="inline-block h-0.5 w-4 bg-default-500" />
              {t('包含成员')}
            </span>
            <span className="inline-flex items-center gap-1.5">
              <span className="inline-block h-0.5 w-4 border-t-2 border-dashed border-warning" />
              {t('链式跳板 (dialer-proxy)')}
            </span>
          </div>

          <div className="inline-flex h-7 items-center rounded-md border border-divider bg-background">
            <button
              type="button"
              onClick={() => setZoom((z) => Math.max(0.45, +(z - 0.1).toFixed(2)))}
              title={t('缩小')}
              className="inline-flex h-full items-center px-1.5 text-default-500 hover:text-foreground cursor-pointer"
            >
              <ZoomOut className="h-3.5 w-3.5" />
            </button>
            <span className="px-1.5 font-mono text-[11px] tabular-nums text-default-600">
              {Math.round(zoom * 100)}%
            </span>
            <button
              type="button"
              onClick={() => setZoom((z) => Math.min(1.6, +(z + 0.1).toFixed(2)))}
              title={t('放大')}
              className="inline-flex h-full items-center px-1.5 text-default-500 hover:text-foreground cursor-pointer"
            >
              <ZoomIn className="h-3.5 w-3.5" />
            </button>
          </div>

          <Button size="xs" variant="outline" onClick={handleAutoLayout}>
            <Maximize2 className="h-3.5 w-3.5" />
            <span>{t('自动排布')}</span>
          </Button>
        </div>
      </div>

      {/* Diagnostic Banner */}
      {cyclicNames.size > 0 ? (
        <div className="flex items-center gap-2 border-b border-danger/30 bg-danger/10 px-4 py-2 text-xs text-danger-600 dark:text-danger-400">
          <AlertTriangle className="h-3.5 w-3.5 shrink-0" />
          <span>
            {t('检测到链式跳板闭环引用（{names}），客户端启动时会拒绝循环 dialer-proxy，请断开其中一条连线。', { names: Array.from(cyclicNames).join(' ↔ ') })}
          </span>
        </div>
      ) : (
        <div className="flex items-center justify-between border-b border-divider/60 bg-background/60 px-4 py-1.5 text-[11px] text-default-500">
          <span className="inline-flex items-center gap-1.5">
            <CheckCircle2 className="h-3.5 w-3.5 text-success" />
            {t('提示：拖动卡片自由排布；从底部「包含」或「跳板」圆点拖线到目标组即可建立连接；悬浮连线可一键断开。')}
          </span>
          <span className="font-mono">
            {t('{groupsCount} 个策略组 · {edgesCount} 条链路', { groupsCount: groups.length, edgesCount: edges.length })}
          </span>
        </div>
      )}

      {/* Split Workspace: Left Interactive Canvas + Right Inspector */}
      <div className="grid grid-cols-1 lg:grid-cols-[1fr_348px]">
        {/* Left Interactive Flow Canvas */}
        <div
          ref={canvasRef}
          onMouseDown={(e) => {
            if (
              e.target === e.currentTarget ||
              (e.target as HTMLElement).dataset.canvasBg === 'true'
            ) {
              dragRef.current = {
                type: 'pan',
                startClientX: e.clientX,
                startClientY: e.clientY,
                origX: pan.x,
                origY: pan.y,
              };
            }
          }}
          className="relative h-[540px] overflow-hidden bg-background select-none cursor-grab active:cursor-grabbing"
          style={{
            backgroundImage:
              'radial-gradient(var(--default-200) 1px, transparent 1px)',
            backgroundSize: `${20 * zoom}px ${20 * zoom}px`,
            backgroundPosition: `${pan.x}px ${pan.y}px`,
          }}
        >
          {/* Transformed World Layer */}
          <div
            data-canvas-bg="true"
            style={{
              transform: `translate(${pan.x}px, ${pan.y}px) scale(${zoom})`,
              transformOrigin: '0 0',
            }}
            className="absolute inset-0"
          >
            {(() => {
              const portBuckets = new Map<string, EdgeItem[]>();
              edges.forEach((edge) => {
                const key = `${edge.fromIdx}:${edge.kind}`;
                const arr = portBuckets.get(key) || [];
                arr.push(edge);
                portBuckets.set(key, arr);
              });

              const computedEdges = edges
                .map((edge) => {
                  const fromPos = positions[`group:${edge.fromIdx}`];
                  const toPos = positions[edge.toKey];
                  if (!fromPos || !toPos) return null;

                  const siblings =
                    portBuckets.get(`${edge.fromIdx}:${edge.kind}`) || [];
                  const sibIdx = siblings.indexOf(edge);
                  const spreadOffset =
                    siblings.length > 1
                      ? (sibIdx - (siblings.length - 1) / 2) * 18
                      : 0;

                  const isSink = edge.toKey.startsWith('builtin:');
                  const x1 =
                    fromPos.x +
                    (edge.kind === 'extra' ? EXTRA_PORT_X : DIALER_PORT_X);
                  const y1 = fromPos.y + CARD_H + 4;
                  const x2 = toPos.x + (isSink ? SINK_W / 2 : IN_PORT_X);
                  const y2 = toPos.y - 7;

                  const { path, midX, midY } = cubicPath(
                    x1,
                    y1,
                    x2,
                    y2,
                    spreadOffset
                  );
                  const isRelated =
                    edge.fromIdx === selectedIdx ||
                    edge.toKey === `group:${selectedIdx}` ||
                    hoveredEdge === edge.id;

                  const strokeColor = edge.inCycle
                    ? 'var(--danger)'
                    : edge.kind === 'dialer'
                    ? 'var(--warning)'
                    : isRelated
                    ? 'var(--default-700)'
                    : 'var(--default-300)';

                  const markerId = edge.inCycle
                    ? 'url(#arrow-danger)'
                    : edge.kind === 'dialer'
                    ? 'url(#arrow-dialer)'
                    : isRelated
                    ? 'url(#arrow-extra-active)'
                    : 'url(#arrow-extra)';

                  return {
                    edge,
                    path,
                    midX,
                    midY,
                    isRelated,
                    strokeColor,
                    markerId,
                  };
                })
                .filter((x): x is NonNullable<typeof x> => x !== null);

              return (
                <>
                  {/* SVG Edges Layer (behind nodes) */}
                  <svg
                    className="pointer-events-none absolute left-0 top-0 z-0 overflow-visible"
                    width="1"
                    height="1"
                  >
                    <defs>
                      <marker
                        id="arrow-extra"
                        viewBox="0 0 10 10"
                        refX="8"
                        refY="5"
                        markerWidth="6"
                        markerHeight="6"
                        orient="auto-start-reverse"
                      >
                        <path
                          d="M 0 1 L 10 5 L 0 9 z"
                          fill="var(--default-300)"
                        />
                      </marker>
                      <marker
                        id="arrow-extra-active"
                        viewBox="0 0 10 10"
                        refX="8"
                        refY="5"
                        markerWidth="6"
                        markerHeight="6"
                        orient="auto-start-reverse"
                      >
                        <path
                          d="M 0 1 L 10 5 L 0 9 z"
                          fill="var(--default-700)"
                        />
                      </marker>
                      <marker
                        id="arrow-dialer"
                        viewBox="0 0 10 10"
                        refX="8"
                        refY="5"
                        markerWidth="6"
                        markerHeight="6"
                        orient="auto-start-reverse"
                      >
                        <path
                          d="M 0 1 L 10 5 L 0 9 z"
                          fill="var(--warning)"
                        />
                      </marker>
                      <marker
                        id="arrow-danger"
                        viewBox="0 0 10 10"
                        refX="8"
                        refY="5"
                        markerWidth="6"
                        markerHeight="6"
                        orient="auto-start-reverse"
                      >
                        <path d="M 0 1 L 10 5 L 0 9 z" fill="var(--danger)" />
                      </marker>
                    </defs>

                    {computedEdges.map(
                      ({
                        edge,
                        path,
                        isRelated,
                        strokeColor,
                        markerId,
                      }) => (
                        <g
                          key={edge.id}
                          className="pointer-events-auto"
                          onMouseEnter={() => setHoveredEdge(edge.id)}
                          onMouseLeave={() =>
                            setHoveredEdge((cur) =>
                              cur === edge.id ? null : cur
                            )
                          }
                        >
                          {/* Wide invisible hit target for easy hover/disconnect */}
                          <path
                            d={path}
                            fill="none"
                            stroke="transparent"
                            strokeWidth={16}
                            className="cursor-pointer"
                          />
                          <path
                            d={path}
                            fill="none"
                            stroke={strokeColor}
                            strokeWidth={isRelated ? 2.2 : 1.6}
                            strokeDasharray={
                              edge.kind === 'dialer' ? '6 4' : undefined
                            }
                            markerEnd={markerId}
                            opacity={isRelated ? 0.95 : 0.8}
                          />
                        </g>
                      )
                    )}

                    {/* Active Dragged Wire Preview */}
                    {wireDrag && (
                      <path
                        d={
                          cubicPath(
                            wireDrag.startX,
                            wireDrag.startY,
                            wireDrag.curX,
                            wireDrag.curY
                          ).path
                        }
                        fill="none"
                        stroke={
                          wireDrag.kind === 'dialer'
                            ? 'var(--warning)'
                            : 'var(--default-700)'
                        }
                        strokeWidth={2}
                        strokeDasharray={
                          wireDrag.kind === 'dialer' ? '5 4' : '3 3'
                        }
                      />
                    )}
                  </svg>

                  {/* Built-in Targets (DIRECT / REJECT) */}
                  {BUILTINS.map((b) => {
                    const p = positions[`builtin:${b}`] || { x: 640, y: 80 };
                    const isDropHover =
                      wireDrag?.hoverTargetKey === `builtin:${b}`;
                    return (
                      <div
                        key={b}
                        onMouseDown={(e) => startNodeDrag(e, `builtin:${b}`)}
                        style={{
                          left: p.x,
                          top: p.y,
                          width: SINK_W,
                          height: SINK_H,
                        }}
                        className={cn(
                          'absolute z-10 flex items-center justify-between rounded-lg border bg-content1 px-3 shadow-xs transition-shadow cursor-move',
                          isDropHover
                            ? 'border-foreground ring-2 ring-ring/30'
                            : 'border-divider/80'
                        )}
                      >
                        <span
                          aria-hidden
                          className={cn(
                            'pointer-events-none absolute -top-1.5 left-1/2 -translate-x-1/2 h-3 w-3 rounded-full border-2 border-content1 transition-transform',
                            isDropHover
                              ? 'scale-125 bg-foreground'
                              : 'bg-default-300'
                          )}
                        />
                        <div className="flex items-center gap-2">
                          <span
                            className={cn(
                              'h-2 w-2 rounded-full',
                              b === 'DIRECT' ? 'bg-success' : 'bg-danger'
                            )}
                          />
                          <div>
                            <div className="font-mono text-xs font-semibold text-foreground">
                              {b}
                            </div>
                            <div className="text-[10px] text-default-400">
                              {b === 'DIRECT' ? t('直连出口') : t('阻断流量')}
                            </div>
                          </div>
                        </div>
                      </div>
                    );
                  })}

                  {/* Strategy Group Nodes */}
                  {groups.map((g, idx) => {
                    const pos = positions[`group:${idx}`] || {
                      x: 40,
                      y: 40 + idx * 140,
                    };
                    const isSelected = idx === selectedIdx;
                    const isCyclic = cyclicNames.has(g.name);
                    const isDropHover =
                      wireDrag?.hoverTargetKey === `group:${idx}`;
                    const matchCount = matchedByIdx[idx]?.length || 0;
                    const hasDialer = Boolean(g.dialer_proxy?.trim());

                    return (
                      <div
                        key={`${idx}`}
                        onMouseDown={(e) => startNodeDrag(e, `group:${idx}`, idx)}
                        style={{
                          left: pos.x,
                          top: pos.y,
                          width: CARD_W,
                          height: CARD_H,
                        }}
                        className={cn(
                          'absolute flex flex-col justify-between rounded-xl border bg-content1 shadow-sm transition-shadow cursor-move',
                          isSelected ? 'z-20' : 'z-10',
                          isCyclic
                            ? 'border-danger ring-2 ring-danger/25'
                            : isDropHover
                            ? 'border-foreground ring-2 ring-ring/35'
                            : isSelected
                            ? 'border-foreground ring-2 ring-ring/20 shadow-md'
                            : 'border-divider hover:border-default-300'
                        )}
                      >
                        {/* Top Incoming Port Visual Dot */}
                        <span
                          aria-hidden
                          style={{ left: IN_PORT_X - 6 }}
                          className={cn(
                            'pointer-events-none absolute -top-1.5 h-3 w-3 rounded-full border-2 border-content1 transition-transform',
                            isDropHover
                              ? 'scale-125 bg-foreground'
                              : 'bg-default-300'
                          )}
                        />

                        {/* Card Body (Full width, never overlapped by ports) */}
                        <div className="flex min-h-0 flex-1 flex-col justify-between px-3 pt-2.5 pb-2">
                          {/* Card Header */}
                          <div className="flex items-center justify-between gap-2">
                            <span className="truncate text-xs font-semibold text-foreground">
                              {g.name || t('(未命名分组)')}
                            </span>
                            <Chip
                              color={g.type === 'select' ? 'secondary' : 'default'}
                              size="sm"
                            >
                              {g.type}
                            </Chip>
                          </div>

                          {/* Match & Chain Summary */}
                          <div className="mt-1.5 space-y-1 text-[11px] text-default-500">
                            <div className="flex items-center justify-between gap-1.5">
                              <span className="truncate font-mono">
                                {g.filter_regex
                                  ? `/${g.filter_regex}/`
                                  : g.include_all
                                  ? t('匹配全部节点')
                                  : t('仅额外引用')}
                              </span>
                              {candidates.length > 0 && (
                                <span className="shrink-0 rounded bg-default-100 px-1.5 py-0.5 font-mono text-[10px] tabular-nums text-foreground">
                                  {t('{count} 节点', { count: matchCount })}
                                </span>
                              )}
                            </div>

                            {hasDialer && (
                              <div className="truncate rounded-md border border-warning/30 bg-warning/10 px-2 py-0.5 text-[10px] font-medium text-warning-700 dark:text-warning-400">
                                {t('⛓ 经由：{proxy}', { proxy: g.dialer_proxy || '' })}
                              </div>
                            )}

                            {(g.extra_proxies || []).length > 0 && (
                              <div className="truncate text-[10px] text-default-400">
                                {t('包含：{proxies}', { proxies: g.extra_proxies.join(', ') })}
                              </div>
                            )}
                          </div>
                        </div>

                        {/* Dedicated Bottom Output Ports Footer */}
                        <div className="shrink-0 grid grid-cols-2 gap-2 rounded-b-xl border-t border-divider/60 bg-default-50/50 px-2.5 py-1.5 dark:bg-default-100/20">
                          <div className="flex items-center justify-center">
                            <button
                              type="button"
                              data-port="true"
                              onMouseDown={(e) =>
                                startWireDrag(e, idx, 'extra')
                              }
                              title={t('从此处拖线到目标组：加入包含成员 (extra_proxies)')}
                              className="group relative flex h-5 items-center gap-1.5 whitespace-nowrap rounded-full border border-divider/80 bg-content1 px-2 text-[10px] font-medium text-default-600 shadow-2xs transition-colors hover:border-foreground hover:text-foreground cursor-crosshair"
                            >
                              <span>{t('包含')}</span>
                              <span className="h-2.5 w-2.5 shrink-0 rounded-full border-2 border-content1 bg-default-400 transition-colors group-hover:bg-foreground" />
                            </button>
                          </div>

                          <div className="flex items-center justify-center">
                            <button
                              type="button"
                              data-port="true"
                              onMouseDown={(e) =>
                                startWireDrag(e, idx, 'dialer')
                              }
                              title={t('从此处拖线到中转组：设为链式跳板 (dialer-proxy)')}
                              className="group relative flex h-5 items-center gap-1.5 whitespace-nowrap rounded-full border border-warning/40 bg-content1 px-2 text-[10px] font-medium text-warning-700 shadow-2xs transition-colors hover:border-warning hover:bg-warning/10 dark:text-warning-400 cursor-crosshair"
                            >
                              <span>{t('跳板')}</span>
                              <span className="h-2.5 w-2.5 shrink-0 rounded-full border-2 border-content1 bg-warning" />
                            </button>
                          </div>
                        </div>
                      </div>
                    );
                  })}

                  {/* Edge Labels & Disconnect Controls Layer (above nodes so never clipped) */}
                  <div className="pointer-events-none absolute inset-0 z-30">
                    {computedEdges.map(({ edge, midX, midY }) => {
                      const show =
                        edge.kind === 'dialer' || hoveredEdge === edge.id;
                      if (!show) return null;
                      return (
                        <div
                          key={`label:${edge.id}`}
                          onMouseEnter={() => setHoveredEdge(edge.id)}
                          onMouseLeave={() =>
                            setHoveredEdge((cur) =>
                              cur === edge.id ? null : cur
                            )
                          }
                          style={{
                            left: midX,
                            top: midY,
                            transform: 'translate(-50%, -50%)',
                          }}
                          className="pointer-events-auto absolute flex items-center justify-center whitespace-nowrap"
                        >
                          {hoveredEdge === edge.id ? (
                            <button
                              type="button"
                              onMouseDown={(e) => e.stopPropagation()}
                              onClick={(e) => {
                                e.stopPropagation();
                                disconnectEdge(edge);
                              }}
                              title={t('断开此连线')}
                              className="inline-flex h-6 shrink-0 items-center gap-1 whitespace-nowrap rounded-full border border-danger/40 bg-content1/95 px-2.5 text-[11px] font-medium text-danger shadow-sm backdrop-blur-xs hover:bg-danger hover:text-white cursor-pointer"
                            >
                              <X className="h-3 w-3 shrink-0" />
                              <span>{t('断开')}</span>
                            </button>
                          ) : (
                            <span
                              className={cn(
                                'shrink-0 whitespace-nowrap rounded-full border px-2 py-0.5 text-[10px] font-medium shadow-xs backdrop-blur-xs',
                                edge.inCycle
                                  ? 'border-danger/40 bg-danger/10 text-danger'
                                  : 'border-warning/40 bg-content1/95 text-warning-600 dark:text-warning-400'
                              )}
                            >
                              {t('via 跳板')}
                            </span>
                          )}
                        </div>
                      );
                    })}
                  </div>
                </>
              );
            })()}
          </div>
        </div>

        {/* Right Side Inspector Panel */}
        <div className="flex flex-col border-t border-divider bg-content1 lg:border-l lg:border-t-0 h-[540px]">
          <div className="shrink-0 flex items-center justify-between border-b border-divider/70 px-4 py-3">
            <div className="flex items-center gap-2 text-xs font-semibold text-foreground">
              <GitBranch className="h-3.5 w-3.5 text-default-500" />
              <span>{selected ? t('策略组属性') : t('未选中策略组')}</span>
            </div>
            {selected && (
              <div className="flex items-center gap-0.5">
                <Button
                  size="icon-sm"
                  variant="ghost"
                  disabled={selectedIdx <= 0}
                  onClick={() => moveGroup(selectedIdx, -1)}
                  title={t('上移顺序')}
                >
                  <ArrowUp className="h-3.5 w-3.5" />
                </Button>
                <Button
                  size="icon-sm"
                  variant="ghost"
                  disabled={selectedIdx >= groups.length - 1}
                  onClick={() => moveGroup(selectedIdx, 1)}
                  title={t('下移顺序')}
                >
                  <ArrowDown className="h-3.5 w-3.5" />
                </Button>
                <Button
                  size="icon-sm"
                  variant="ghost"
                  onClick={() =>
                    addGroup({
                      ...selected,
                      name: t('{name} 副本', { name: selected.name }),
                    })
                  }
                  title={t('复制该分组')}
                >
                  <Copy className="h-3.5 w-3.5" />
                </Button>
                <Button
                  size="icon-sm"
                  variant="ghost"
                  className="text-default-400 hover:bg-danger/10 hover:text-danger"
                  onClick={() => deleteGroup(selectedIdx)}
                  title={t('删除分组')}
                >
                  <Trash2 className="h-3.5 w-3.5" />
                </Button>
              </div>
            )}
          </div>

          {selected ? (
            <div className="min-h-0 flex-1 overflow-y-auto p-4 space-y-4 desktop-scrollbar">
              <Input
                label={t('策略组名称（修改自动同步引用）')}
                value={selected.name}
                onChange={(e) =>
                  updateGroup(selectedIdx, { name: e.target.value })
                }
              />

              <Select
                label={t('策略类型')}
                value={selected.type}
                onValueChange={(val) => updateGroup(selectedIdx, { type: val })}
                options={[
                  { value: 'select', label: t('select（手动选择）') },
                  { value: 'url-test', label: t('url-test（自动测速最低延迟）') },
                  { value: 'fallback', label: t('fallback（故障自动切换）') },
                  { value: 'load-balance', label: t('load-balance（负载均衡）') },
                ]}
              />

              {/* Dialer-proxy Chain Selector */}
              <div className="space-y-1.5 rounded-lg border border-warning/30 bg-warning/[0.04] p-3">
                <Select
                  label={t('前置链式跳板 (dialer-proxy / detour)')}
                  value={selected.dialer_proxy || ''}
                  searchable
                  clearable
                  onValueChange={(val) =>
                    updateGroup(selectedIdx, { dialer_proxy: val })
                  }
                  options={dialerOptions}
                />
                <p className="text-[11px] text-default-500">
                  {t('选中后，本组命中的节点会通过指定前置组或单节点转发出去。')}
                </p>
              </div>

              {/* Filter & Match Live Preview */}
              <div className="space-y-2.5 rounded-lg border border-divider/70 bg-default-50/30 p-3">
                <div className="flex items-center justify-between">
                  <span className="text-xs font-medium text-default-700">
                    {t('节点匹配范围')}
                  </span>
                  <Switch
                    size="sm"
                    checked={selected.include_all}
                    onCheckedChange={(checked) =>
                      updateGroup(selectedIdx, { include_all: checked })
                    }
                    label={t('包含全部节点')}
                  />
                </div>

                <Input
                  label={t('正则过滤 (filter_regex)')}
                  placeholder={t('例如：HK|香港|SG')}
                  value={selected.filter_regex || ''}
                  onChange={(e) =>
                    updateGroup(selectedIdx, { filter_regex: e.target.value })
                  }
                />

                {candidates.length > 0 && (
                  <div className="space-y-1">
                    <div className="flex items-center justify-between text-[11px] text-default-500">
                      <span>{t('实时命中节点预览')}</span>
                      <span className="font-mono font-medium text-foreground">
                        {selectedMatches.length} / {candidates.length}
                      </span>
                    </div>
                    <div className="flex max-h-24 flex-wrap gap-1 overflow-y-auto desktop-scrollbar">
                      {selectedMatches.slice(0, 18).map((m, i) => (
                        <Chip key={i} color="default" size="sm">
                          {m.name}
                        </Chip>
                      ))}
                      {selectedMatches.length > 18 && (
                        <span className="text-[10px] text-default-400">
                          {t('+{count} 个...', { count: selectedMatches.length - 18 })}
                        </span>
                      )}
                      {selectedMatches.length === 0 && (
                        <span className="text-[11px] text-default-400">
                          {t('当前条件未命中任何集群节点')}
                        </span>
                      )}
                    </div>
                  </div>
                )}
              </div>

              {/* Extra Proxies Quick Chips */}
              <div className="space-y-2">
                <span className="block text-xs font-medium text-default-600">
                  {t('包含的子组或内置策略 (extra_proxies)')}
                </span>
                <div className="flex flex-wrap gap-1.5">
                  {[
                    ...BUILTINS,
                    ...groups
                      .filter((_, i) => i !== selectedIdx)
                      .map((g) => g.name)
                      .filter(Boolean),
                  ].map((target) => {
                    const active = (selected.extra_proxies || []).includes(
                      target
                    );
                    return (
                      <button
                        key={target}
                        type="button"
                        onClick={() => {
                          const cur = selected.extra_proxies || [];
                          const next = active
                            ? cur.filter((x) => x !== target)
                            : [...cur, target];
                          updateGroup(selectedIdx, { extra_proxies: next });
                        }}
                        className={cn(
                          'inline-flex items-center gap-1 rounded-md border px-2 py-1 text-[11px] transition-colors cursor-pointer',
                          active
                            ? 'border-foreground bg-foreground text-background font-medium'
                            : 'border-divider bg-background text-default-600 hover:border-default-300'
                        )}
                      >
                        <span>{target}</span>
                      </button>
                    );
                  })}
                </div>
                <div className="flex gap-1.5">
                  <Input
                    placeholder={t('添加自定义名或节点名...')}
                    value={newExtraInput}
                    onChange={(e) => setNewExtraInput(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter' && newExtraInput.trim()) {
                        e.preventDefault();
                        const val = newExtraInput.trim();
                        const cur = selected.extra_proxies || [];
                        if (!cur.includes(val)) {
                          updateGroup(selectedIdx, {
                            extra_proxies: [...cur, val],
                          });
                        }
                        setNewExtraInput('');
                      }
                    }}
                    className="h-8 text-xs"
                  />
                  <Button
                    type="button"
                    size="sm"
                    variant="outline"
                    onClick={() => {
                      const val = newExtraInput.trim();
                      if (!val) return;
                      const cur = selected.extra_proxies || [];
                      if (!cur.includes(val)) {
                        updateGroup(selectedIdx, {
                          extra_proxies: [...cur, val],
                        });
                      }
                      setNewExtraInput('');
                    }}
                  >
                    {t('添加')}
                  </Button>
                </div>
              </div>

              {/* Health Check Options for auto groups */}
              {selected.type !== 'select' && (
                <div className="grid grid-cols-2 gap-2.5">
                  <Input
                    label={t('测速 URL')}
                    placeholder="https://www.gstatic.com/generate_204"
                    value={selected.url || ''}
                    onChange={(e) =>
                      updateGroup(selectedIdx, { url: e.target.value })
                    }
                  />
                  <Input
                    label={t('测速间隔 (秒)')}
                    type="number"
                    placeholder="300"
                    value={selected.interval ?? ''}
                    onChange={(e) =>
                      updateGroup(selectedIdx, {
                        interval: e.target.value
                          ? Number(e.target.value)
                          : undefined,
                      })
                    }
                  />
                </div>
              )}
            </div>
          ) : (
            <div className="flex flex-1 flex-col items-center justify-center p-6 text-center text-xs text-default-400">
              <Sparkles className="mb-2 h-5 w-5 opacity-60" />
              <p>{t('点击左侧画布中的策略组卡片，即可编辑成员、过滤正则与链式跳板')}</p>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
