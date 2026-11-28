/**
 * Чистое представление виджета: получает конфиг и котировки, ничего не запрашивает.
 * Используется и в прозрачном окне виджета, и как Live Preview в окне настроек.
 */
import { Fragment, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { Box, Button, Chip, IconButton, Tab, Tabs, Tooltip } from '@mui/material';
import { alpha, keyframes, useTheme } from '@mui/material/styles';
import RefreshRounded from '@mui/icons-material/RefreshRounded';
import SettingsRounded from '@mui/icons-material/SettingsRounded';
import LockOpenRounded from '@mui/icons-material/LockOpenRounded';
import DragIndicatorRounded from '@mui/icons-material/DragIndicatorRounded';
import type { AppConfig, Group, Instrument, Quote, QuoteMap } from '../types';
import { GROUP_LABELS, GROUP_ORDER } from '../config/defaults';
import { instrumentKey } from '../services/quotes';
import type { QuotesStatus } from '../hooks/useQuotes';
import { decimalsFor, displayName, formatChange, formatClock, formatPct, formatPrice } from '../utils/format';
import { fontStack, type M3Tokens } from '../theme/material';
import { Sparkline } from './Sparkline';
import { dateLocale, t } from '../i18n';

export interface WidgetViewProps {
  config: AppConfig;
  quotes: QuoteMap;
  errors: Record<string, string>;
  status: QuotesStatus;
  /** Окно разблокировано: показываем панель действий и разрешаем перетаскивание. */
  interactive: boolean;
  /** Под окном нативное стекло Windows — CSS-фон не рисуем. */
  glassActive?: boolean;
  onRefresh?: () => void;
  onSettings?: () => void;
  onLock?: () => void;
}

interface Row {
  inst: Instrument;
  key: string;
  q?: Quote;
  err?: string;
  d: number;
}
interface Section { title?: string; group?: Group; rows: Row[] }

const marquee = keyframes`from { transform: translateX(0) } to { transform: translateX(-50%) }`;
const pulse = keyframes`0%,100% { opacity: 1 } 50% { opacity: .35 }`;

/** Всё, что нужно ячейкам: токены, размеры, форматтеры. */
function useCtx(config: AppConfig) {
  const theme = useTheme();
  const m3 = theme.m3;
  const ty = config.typography;
  const a = config.appearance;
  const k = a.textShadow / 100;
  const sc = m3.dark ? '0,0,0' : '255,255,255';
  return {
    m3,
    t: ty,
    cfg: config,
    loc: config.display.numberLocale,
    bg: a.bgOpacity / 100,
    textShadow: k > 0 ? `0 1px 2px rgba(${sc},${(0.85 * k).toFixed(2)}), 0 0 ${(10 * k).toFixed(1)}px rgba(${sc},${(0.6 * k).toFixed(2)})` : 'none',
    svgShadow: k > 0 ? `drop-shadow(0 1px 1.5px rgba(${sc},${(0.8 * k).toFixed(2)}))` : undefined,
    trend: (v: number) => (v > 0 ? m3.up : v < 0 ? m3.down : m3.onSurfaceVariant),
  };
}
type Ctx = ReturnType<typeof useCtx>;

/* ───────────────────────────── ячейки ───────────────────────────── */

function NameCell({ row, ctx, compact }: { row: Row; ctx: Ctx; compact?: boolean }) {
  const name = displayName(row.inst);
  const showTicker = ctx.cfg.display.showTicker && !compact && name !== row.inst.ticker;
  return (
    <Box sx={{ minWidth: 0, lineHeight: 1.2 }} title={row.err ? t('Ошибка: {e}', { e: row.err }) : t(row.inst.title)}>
      <Box sx={{ fontSize: ctx.t.tickerSize, fontWeight: ctx.t.tickerWeight, whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis', maxWidth: 220 }}>
        {name}
      </Box>
      {showTicker && (
        <Box sx={{ fontSize: Math.round(ctx.t.tickerSize * 0.78), color: ctx.m3.onSurfaceVariant, whiteSpace: 'nowrap', mt: 0.15 }}>
          {row.inst.ticker}
          {row.q?.stale && t(' · кэш')}
        </Box>
      )}
    </Box>
  );
}

function PriceCell({ row, ctx, scale = 1 }: { row: Row; ctx: Ctx; scale?: number }) {
  const { q } = row;
  return (
    <Box sx={{
      textAlign: 'right', whiteSpace: 'nowrap', fontSize: ctx.t.priceSize * scale, fontWeight: ctx.t.priceWeight,
      opacity: q?.stale ? 0.6 : 1, transition: 'opacity .3s',
    }}>
      {q ? formatPrice(q.price, q.currency, row.d, ctx.loc, ctx.cfg.display.showCurrency) : row.err ? '—' : '…'}
    </Box>
  );
}

function ChangeBadge({ row, ctx }: { row: Row; ctx: Ctx }) {
  const { q } = row;
  const { showChangePct, showChangeAbs, changeStyle } = ctx.cfg.display;
  if (!q || (!showChangePct && !showChangeAbs)) return <span />;
  const color = ctx.trend(q.change);
  const arrow = q.change > 0 ? '▲' : q.change < 0 ? '▼' : '';
  const abs = showChangeAbs ? formatChange(q.change, row.d, ctx.loc) : '';
  const pct = showChangePct ? formatPct(q.changePct, ctx.loc) : '';
  const label = abs && pct ? `${abs}  ${pct}` : abs || pct;
  const sx = { fontSize: ctx.t.changeSize, fontWeight: ctx.t.changeWeight, fontVariantNumeric: 'tabular-nums', whiteSpace: 'nowrap' } as const;

  if (changeStyle === 'text') {
    return <Box sx={{ ...sx, color, textAlign: 'right' }}>{arrow && <span style={{ fontSize: '0.7em', marginRight: 3 }}>{arrow}</span>}{label}</Box>;
  }
  return (
    <Chip
      size="small"
      label={<><span style={{ fontSize: '0.7em', marginRight: 3 }}>{arrow}</span>{label}</>}
      sx={{
        ...sx, height: 'auto', py: 0.35, borderRadius: '999px', justifySelf: 'end',
        color, bgcolor: alpha(color, ctx.m3.dark ? 0.18 : 0.14),
        textShadow: 'none', '& .MuiChip-label': { px: 0.9 },
      }}
    />
  );
}

function Spark({ row, ctx, w = 64, h = 22 }: { row: Row; ctx: Ctx; w?: number; h?: number }) {
  const q = row.q;
  const color = q ? ctx.trend(q.change) : ctx.m3.outline;
  return (
    <Sparkline values={q?.spark} width={w} height={h} color={color} shadow={ctx.svgShadow}
      baseline={q && ctx.cfg.display.sparkPeriod === 'day' ? q.price - q.change : undefined}
      fill={ctx.bg > 0.15} />
  );
}

function SectionTitle({ title, ctx, sx }: { title: string; ctx: Ctx; sx?: object }) {
  return (
    <Box sx={{
      fontSize: 10.5, fontWeight: 600, letterSpacing: 0.8, textTransform: 'uppercase',
      color: ctx.m3.primary, pt: 0.75, pb: 0.1, ...sx,
    }}>
      {title}
    </Box>
  );
}

/* ───────────────────────────── раскладки ───────────────────────────── */

function ListLayout({ sections, ctx }: { sections: Section[]; ctx: Ctx }) {
  const spark = ctx.cfg.display.showSparkline;
  const change = ctx.cfg.display.showChangePct || ctx.cfg.display.showChangeAbs;
  const cols = ['minmax(0, max-content)', spark && 'auto', 'auto', change && 'auto'].filter(Boolean).join(' ');
  return (
    <Box sx={{ display: 'grid', gridTemplateColumns: cols, columnGap: '12px', rowGap: `${ctx.cfg.layout.gap}px`, alignItems: 'center' }}>
      {sections.map((s, si) => (
        <Fragment key={s.group ?? si}>
          {s.title && <SectionTitle title={s.title} ctx={ctx} sx={{ gridColumn: '1 / -1', pt: si ? 1 : 0.25 }} />}
          {s.rows.map((r) => (
            <Fragment key={r.inst.id}>
              <NameCell row={r} ctx={ctx} />
              {spark && <Spark row={r} ctx={ctx} />}
              <PriceCell row={r} ctx={ctx} />
              {change && <ChangeBadge row={r} ctx={ctx} />}
            </Fragment>
          ))}
        </Fragment>
      ))}
    </Box>
  );
}

function TableLayout({ sections, ctx }: { sections: Section[]; ctx: Ctx }) {
  const d = ctx.cfg.display;
  const spark = d.showSparkline;
  const heads = [t('Инструмент'), spark && t('График'), t('Цена'), d.showChangeAbs && t('Изм.'), d.showChangePct && '%', t('Время')].filter(Boolean) as string[];
  const cell = { py: `${Math.max(2, ctx.cfg.layout.gap / 2 + 2)}px`, borderBottom: `1px solid ${alpha(ctx.m3.outlineVariant, Math.max(0.25, ctx.bg * 0.7))}` };
  const num = { ...cell, textAlign: 'right' as const, whiteSpace: 'nowrap' as const, fontSize: ctx.t.changeSize, fontWeight: ctx.t.changeWeight };
  return (
    <Box sx={{ display: 'grid', gridTemplateColumns: `minmax(0,max-content) repeat(${heads.length - 1}, auto)`, columnGap: '14px', alignItems: 'center' }}>
      {heads.map((h, i) => (
        <Box key={h} sx={{ fontSize: 10.5, fontWeight: 600, letterSpacing: 0.6, textTransform: 'uppercase', color: ctx.m3.onSurfaceVariant, textAlign: i ? 'right' : 'left', pb: 0.5 }}>{h}</Box>
      ))}
      {sections.map((s, si) => (
        <Fragment key={s.group ?? si}>
          {s.title && <SectionTitle title={s.title} ctx={ctx} sx={{ gridColumn: '1 / -1', pt: 1 }} />}
          {s.rows.map((r) => (
            <Fragment key={r.inst.id}>
              <Box sx={cell}><NameCell row={r} ctx={ctx} compact /></Box>
              {spark && <Box sx={cell}><Spark row={r} ctx={ctx} w={56} h={18} /></Box>}
              <Box sx={cell}><PriceCell row={r} ctx={ctx} /></Box>
              {d.showChangeAbs && <Box sx={{ ...num, color: ctx.trend(r.q?.change ?? 0) }}>{r.q ? formatChange(r.q.change, r.d, ctx.loc) : ''}</Box>}
              {d.showChangePct && <Box sx={{ ...num, color: ctx.trend(r.q?.change ?? 0) }}>{r.q ? formatPct(r.q.changePct, ctx.loc) : ''}</Box>}
              <Box sx={{ ...num, fontWeight: 400, fontSize: 11, color: ctx.m3.onSurfaceVariant }}>{r.q ? formatClock(r.q.updatedAt) : ''}</Box>
            </Fragment>
          ))}
        </Fragment>
      ))}
    </Box>
  );
}

function TickerLayout({ sections, ctx }: { sections: Section[]; ctx: Ctx }) {
  const L = ctx.cfg.layout;
  const trackRef = useRef<HTMLDivElement>(null);
  const [duration, setDuration] = useState(30);
  const sep = L.gap * 2 + 10;

  const strip = (
    <Box sx={{ display: 'inline-flex', alignItems: 'center', gap: `${sep}px`, pr: `${sep}px`, whiteSpace: 'nowrap' }}>
      {sections.map((s, si) => (
        <Fragment key={s.group ?? si}>
          {s.title && <SectionTitle title={s.title} ctx={ctx} sx={{ pt: 0 }} />}
          {s.rows.map((r) => (
            <Box key={r.inst.id} sx={{ display: 'inline-flex', alignItems: 'center', gap: '8px' }}>
              <Box sx={{ fontSize: ctx.t.tickerSize, fontWeight: ctx.t.tickerWeight }}>{displayName(r.inst)}</Box>
              {ctx.cfg.display.showSparkline && <Spark row={r} ctx={ctx} w={40} h={16} />}
              <PriceCell row={r} ctx={ctx} />
              <ChangeBadge row={r} ctx={{ ...ctx, cfg: { ...ctx.cfg, display: { ...ctx.cfg.display, changeStyle: 'text' } } }} />
            </Box>
          ))}
        </Fragment>
      ))}
    </Box>
  );

  useLayoutEffect(() => {
    if (!trackRef.current) return;
    const w = trackRef.current.scrollWidth / 2;
    setDuration(Math.max(8, w / Math.max(5, L.tickerSpeed)));
  });

  if (!L.tickerAnimate) return <Box sx={{ maxWidth: L.tickerWidth, overflow: 'hidden' }}>{strip}</Box>;
  const fade = 'linear-gradient(90deg, transparent, #000 28px, #000 calc(100% - 28px), transparent)';
  return (
    <Box sx={{ width: L.tickerWidth, overflow: 'hidden', maskImage: fade, WebkitMaskImage: fade }}>
      <Box ref={trackRef} sx={{
        display: 'inline-flex', animation: `${marquee} ${duration.toFixed(1)}s linear infinite`,
        '&:hover': { animationPlayState: 'paused' },
      }}>
        {strip}
        {strip}
      </Box>
    </Box>
  );
}

function GridLayout({ sections, ctx }: { sections: Section[]; ctx: Ctx }) {
  const L = ctx.cfg.layout;
  const cardBg = ctx.bg > 0 ? alpha(ctx.m3.surfaceContainerHighest, Math.min(1, ctx.bg * 0.85)) : 'transparent';
  return (
    <Box sx={{ display: 'flex', flexDirection: 'column', gap: `${L.gap}px` }}>
      {sections.map((s, si) => (
        <Box key={s.group ?? si}>
          {s.title && <SectionTitle title={s.title} ctx={ctx} sx={{ pb: 0.6 }} />}
          <Box sx={{ display: 'grid', gridTemplateColumns: `repeat(${Math.max(1, Math.min(L.columns, s.rows.length))}, minmax(150px, 1fr))`, gap: `${L.gap}px` }}>
            {s.rows.map((r) => (
              <Box key={r.inst.id} sx={{
                p: 1.25, borderRadius: `${Math.round(L.radius * 0.66)}px`, bgcolor: cardBg,
                display: 'flex', flexDirection: 'column', gap: 0.6, minWidth: 0,
              }}>
                <NameCell row={r} ctx={ctx} />
                <Box sx={{ display: 'flex', alignItems: 'baseline', justifyContent: 'space-between', gap: 1 }}>
                  <PriceCell row={r} ctx={ctx} scale={1.2} />
                  <ChangeBadge row={r} ctx={ctx} />
                </Box>
                {ctx.cfg.display.showSparkline && <Spark row={r} ctx={ctx} w={150} h={30} />}
              </Box>
            ))}
          </Box>
        </Box>
      ))}
    </Box>
  );
}

/* ───────────────────────────── подвал ───────────────────────────── */

function marketBadges(rows: Row[], m3: M3Tokens): Array<{ label: string; color: string }> {
  const out: Array<{ label: string; color: string }> = [];
  const ru = rows.filter((r) => r.inst.source === 'moex' && r.q);
  if (ru.length) {
    const open = ru.some((r) => r.q!.market === 'open');
    out.push({ label: t(open ? 'Мосбиржа: торги' : 'Мосбиржа: закрыта'), color: open ? m3.up : m3.outline });
  }
  const us = rows.filter((r) => r.inst.source === 'yahoo' && r.inst.group === 'us' && r.q);
  if (us.length) {
    const st = us.some((r) => r.q!.market === 'open') ? 'open' : us.some((r) => r.q!.market === 'pre') ? 'pre' : us.some((r) => r.q!.market === 'post') ? 'post' : 'closed';
    const label = t({ open: 'США: торги', pre: 'США: премаркет', post: 'США: постмаркет', closed: 'США: закрыта' }[st]);
    out.push({ label, color: st === 'open' ? m3.up : st === 'closed' ? m3.outline : m3.tertiary });
  }
  const fx = rows.find((r) => r.inst.source === 'cbr' && r.q);
  if (fx) {
    out.push({ label: t('ЦБ на {d}', { d: new Date(fx.q!.updatedAt).toLocaleDateString(dateLocale(), { day: '2-digit', month: '2-digit' }) }), color: m3.outline });
  }
  return out;
}

function Footer({ rows, status, ctx }: { rows: Row[]; status: QuotesStatus; ctx: Ctx }) {
  const { m3 } = ctx;
  const color = status.offline ? m3.error : status.failed ? '#F59E0B' : m3.up;
  const text = status.offline ? t('нет сети') : status.lastRun ? formatClock(status.lastRun) : t('загрузка…');
  const lastQuote = Math.max(0, ...rows.map((r) => r.q?.fetchedAt ?? 0));
  return (
    <Box sx={{ display: 'flex', alignItems: 'center', flexWrap: 'wrap', columnGap: 1.25, rowGap: 0.25, mt: 1, fontSize: 10.5, color: m3.onSurfaceVariant, whiteSpace: 'nowrap' }}>
      <Box component="span" sx={{ display: 'inline-flex', alignItems: 'center', gap: 0.6 }}
        title={status.failed ? t('Без свежих данных: {s}', { s: status.failed }) : t('Все источники отвечают')}>
        <Box component="span" sx={{ width: 7, height: 7, borderRadius: '50%', bgcolor: color, animation: status.loading ? `${pulse} 1s ease-in-out infinite` : 'none' }} />
        {status.offline && lastQuote ? t('кэш от {t}', { t: formatClock(lastQuote) }) : text}
      </Box>
      {marketBadges(rows, m3).map((b) => (
        <Box key={b.label} component="span" sx={{ display: 'inline-flex', alignItems: 'center', gap: 0.5 }}>
          <Box component="span" sx={{ width: 5, height: 5, borderRadius: '50%', bgcolor: b.color }} />
          {b.label}
        </Box>
      ))}
    </Box>
  );
}

/* ───────────────────────────── карточка ───────────────────────────── */

export function WidgetView(props: WidgetViewProps) {
  const { config, quotes, errors, status, interactive, glassActive } = props;
  const ctx = useCtx(config);
  const { m3 } = ctx;
  const L = config.layout;
  const [tab, setTab] = useState<Group | null>(null);

  const rows: Row[] = useMemo(() => config.instruments.map((inst) => {
    const key = instrumentKey(inst);
    const q = quotes[key];
    return { inst, key, q, err: errors[key], d: decimalsFor(inst, config, q?.price) };
  }), [config, quotes, errors]);

  const groups = GROUP_ORDER.filter((g) => rows.some((r) => r.inst.group === g));
  const activeTab = tab && groups.includes(tab) ? tab : groups[0];

  let sections: Section[];
  if (L.grouping === 'blocks' && groups.length > 1) {
    sections = groups.map((g) => ({ group: g, title: t(GROUP_LABELS[g]), rows: rows.filter((r) => r.inst.group === g) }));
  } else if (L.grouping === 'tabs') {
    sections = [{ rows: rows.filter((r) => r.inst.group === activeTab) }];
  } else {
    sections = [{ rows }];
  }

  let body: ReactNode;
  if (!rows.length) {
    body = (
      <Box sx={{ p: 1, textAlign: 'center', fontSize: 13, color: m3.onSurfaceVariant }}>
        {t('Нет инструментов')}
        {interactive && props.onSettings && (
          <Box sx={{ mt: 1 }}><Button size="small" variant="contained" onClick={props.onSettings}>{t('Добавить тикеры')}</Button></Box>
        )}
      </Box>
    );
  } else {
    const Layout = { list: ListLayout, table: TableLayout, ticker: TickerLayout, grid: GridLayout }[L.mode];
    body = <Layout sections={sections} ctx={ctx} />;
  }

  const bg = glassActive ? 0 : ctx.bg;
  const isTicker = L.mode === 'ticker';

  return (
    <Box
      sx={{
        position: 'relative',
        borderRadius: glassActive ? 0 : `${L.radius}px`,
        p: isTicker ? `${Math.round(L.padding * 0.6)}px ${L.padding}px` : `${L.padding}px`,
        color: m3.onSurface,
        fontFamily: fontStack(config.typography.family),
        fontVariantNumeric: 'tabular-nums',
        fontFeatureSettings: '"tnum" 1',
        cursor: interactive ? 'grab' : 'default',
        userSelect: 'none',
        '&:hover .w-toolbar': { opacity: 1, pointerEvents: 'auto' },
      }}
    >
      {/* фон-подложка Material You: отдельный слой, чтобы прозрачность фона не трогала текст */}
      <Box aria-hidden sx={{
        position: 'absolute', inset: 0, borderRadius: 'inherit', pointerEvents: 'none',
        bgcolor: alpha(m3.surfaceContainer, bg),
        backdropFilter: config.appearance.blur ? `blur(${config.appearance.blur}px) saturate(1.3)` : 'none',
        border: bg > 0.04 ? `1px solid ${alpha(m3.outlineVariant, Math.min(0.6, bg * 0.6))}` : 'none',
        boxShadow: config.appearance.cardShadow && bg > 0.04
          ? `0 1px 3px rgba(0,0,0,${(0.3 * bg).toFixed(2)}), 0 4px 10px 2px rgba(0,0,0,${(0.16 * bg).toFixed(2)})`
          : 'none',
      }} />

      <Box sx={{ position: 'relative', opacity: config.appearance.textOpacity / 100, textShadow: ctx.textShadow }}>
        {L.grouping === 'tabs' && groups.length > 1 && (
          <Tabs value={activeTab} onChange={(_, v) => setTab(v)} variant="scrollable" scrollButtons={false}
            sx={{ minHeight: 30, mb: 1, mr: interactive ? 11 : 0, '& .MuiTab-root': { minHeight: 30, minWidth: 0, px: 1.25, py: 0.25, fontSize: 12 } }}>
            {groups.map((g) => <Tab key={g} value={g} label={t(GROUP_LABELS[g])} onMouseDown={(e) => e.stopPropagation()} />)}
          </Tabs>
        )}
        {body}
        {config.display.showFooter && !isTicker && <Footer rows={rows} status={status} ctx={ctx} />}
      </Box>

      {interactive && (
        <Box className="w-toolbar" onMouseDown={(e) => e.stopPropagation()} sx={{
          position: 'absolute', top: 6, right: 6, display: 'flex', alignItems: 'center', gap: 0.25,
          px: 0.5, py: 0.25, borderRadius: '999px', bgcolor: alpha(m3.surfaceContainerHighest, 0.94),
          boxShadow: '0 1px 4px rgba(0,0,0,.25)', opacity: 0, pointerEvents: 'none', transition: 'opacity .18s',
          '& .MuiIconButton-root': { p: 0.5, color: m3.onSurfaceVariant },
          '& svg': { fontSize: 17 },
        }}>
          <DragIndicatorRounded sx={{ color: m3.outline, mx: 0.25 }} />
          <Tooltip title={t('Обновить')}><IconButton onClick={props.onRefresh}><RefreshRounded sx={{ animation: status.loading ? 'spin 1s linear infinite' : 'none', '@keyframes spin': { to: { transform: 'rotate(360deg)' } } }} /></IconButton></Tooltip>
          <Tooltip title={t('Заблокировать (клики сквозь окно)')}><IconButton onClick={props.onLock}><LockOpenRounded /></IconButton></Tooltip>
          <Tooltip title={t('Настройки')}><IconButton onClick={props.onSettings}><SettingsRounded /></IconButton></Tooltip>
        </Box>
      )}
    </Box>
  );
}
