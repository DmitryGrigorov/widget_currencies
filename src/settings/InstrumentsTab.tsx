import { useEffect, useState } from 'react';
import {
  Autocomplete, Box, Chip, CircularProgress, IconButton, MenuItem, Paper, Select, Stack, Switch,
  TextField, ToggleButton, ToggleButtonGroup, Tooltip, Typography,
} from '@mui/material';
import { useTheme } from '@mui/material/styles';
import {
  closestCenter, DndContext, KeyboardSensor, PointerSensor, useSensor, useSensors, type DragEndEvent,
} from '@dnd-kit/core';
import { arrayMove, SortableContext, sortableKeyboardCoordinates, useSortable, verticalListSortingStrategy } from '@dnd-kit/sortable';
import { CSS } from '@dnd-kit/utilities';
import DragIndicatorRounded from '@mui/icons-material/DragIndicatorRounded';
import DeleteOutlineRounded from '@mui/icons-material/DeleteOutlineRounded';
import ArrowUpwardRounded from '@mui/icons-material/ArrowUpwardRounded';
import ArrowDownwardRounded from '@mui/icons-material/ArrowDownwardRounded';
import AddRounded from '@mui/icons-material/AddRounded';
import SearchRounded from '@mui/icons-material/SearchRounded';
import FormatListNumberedRounded from '@mui/icons-material/FormatListNumberedRounded';
import TuneRounded from '@mui/icons-material/TuneRounded';
import type { Instrument } from '../types';
import { GROUP_LABELS, makeInstrument, SOURCE_LABELS } from '../config/defaults';
import { instrumentKey, searchInstruments, type SearchHit, type SearchKind } from '../services/quotes';
import { Row, Section, type TabProps } from './ui';
import { t } from '../i18n';

type NewInst = Omit<Instrument, 'id'>;

const KINDS: Array<{ v: SearchKind; label: string; placeholder: string }> = [
  { v: 'fx', label: 'Валюты (ЦБ РФ)', placeholder: 'USD, юань, или кросс-пара USD/KZT' },
  { v: 'moex', label: 'Мосбиржа ₽', placeholder: 'Сбер, GAZP, IMOEX…' },
  { v: 'us', label: 'США и мир $', placeholder: 'Apple, NVDA, SPY, ^GSPC…' },
  { v: 'crypto', label: 'Крипто', placeholder: 'bitcoin, TON, solana…' },
];

const fx = (p: string, t: string): NewInst => ({ source: 'cbr', group: 'fx', symbol: p, ticker: p, title: t });
const ru = (s: string, t: string, market: 'shares' | 'index' = 'shares'): NewInst =>
  ({ source: 'moex', group: 'ru', symbol: s, ticker: s, title: t, market, board: market === 'index' ? 'SNDX' : 'TQBR' });
const us = (s: string, t: string): NewInst => ({ source: 'yahoo', group: 'us', symbol: s, ticker: s, title: t });
const cr = (id: string, tk: string, t: string): NewInst => ({ source: 'coingecko', group: 'crypto', symbol: id, ticker: tk, title: t, vs: 'usd' });

const QUICK: Record<SearchKind, NewInst[]> = {
  fx: [fx('USD/RUB', 'Доллар США'), fx('EUR/RUB', 'Евро'), fx('CNY/RUB', 'Китайский юань'), fx('USD/KZT', 'Доллар → тенге'), fx('EUR/USD', 'Евро → доллар'), fx('TRY/RUB', 'Турецкая лира'), fx('AED/RUB', 'Дирхам ОАЭ')],
  moex: [ru('SBER', 'Сбербанк'), ru('GAZP', 'Газпром'), ru('LKOH', 'Лукойл'), ru('YDEX', 'Яндекс'), ru('T', 'Т-Технологии'), ru('ROSN', 'Роснефть'), ru('GMKN', 'Норникель'), ru('IMOEX', 'Индекс МосБиржи', 'index')],
  us: [us('AAPL', 'Apple Inc.'), us('NVDA', 'NVIDIA'), us('TSLA', 'Tesla'), us('MSFT', 'Microsoft'), us('SPY', 'S&P 500 ETF'), us('QQQ', 'Nasdaq 100 ETF'), us('^GSPC', 'S&P 500')],
  crypto: [cr('bitcoin', 'BTC', 'Bitcoin'), cr('ethereum', 'ETH', 'Ethereum'), cr('the-open-network', 'TON', 'Toncoin'), cr('solana', 'SOL', 'Solana'), cr('tether', 'USDT', 'Tether')],
};

function SortableItem({ inst, index, total, onPatch, onMove, onRemove }: {
  inst: Instrument; index: number; total: number;
  onPatch: (p: Partial<Instrument>) => void; onMove: (dir: -1 | 1) => void; onRemove: () => void;
}) {
  const { m3 } = useTheme();
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({ id: inst.id });
  return (
    <Paper ref={setNodeRef} elevation={isDragging ? 6 : 0}
      style={{ transform: CSS.Transform.toString(transform), transition }}
      sx={{
        display: 'flex', alignItems: 'center', gap: 1.25, px: 1, py: 0.75, borderRadius: 3,
        bgcolor: isDragging ? m3.surfaceContainerHighest : m3.surfaceContainer, position: 'relative', zIndex: isDragging ? 2 : 0,
      }}>
      <Box {...attributes} {...listeners} sx={{ display: 'flex', cursor: 'grab', color: m3.onSurfaceVariant, touchAction: 'none' }} aria-label={t('Перетащить')}>
        <DragIndicatorRounded />
      </Box>
      <Box sx={{ width: 150, minWidth: 0 }}>
        <Typography variant="body2" fontWeight={600} noWrap>{inst.ticker}</Typography>
        <Typography variant="caption" color="text.secondary" noWrap component="div">
          {t(inst.title)} · {t(SOURCE_LABELS[inst.source])}
        </Typography>
      </Box>
      <Chip size="small" label={t(GROUP_LABELS[inst.group])} sx={{ bgcolor: m3.secondaryContainer, color: m3.onSecondaryContainer, display: { xs: 'none', sm: 'flex' } }} />
      <TextField size="small" label={t('Своё имя')} placeholder={t(inst.title)} value={inst.displayName ?? ''}
        onChange={(e) => onPatch({ displayName: e.target.value })} sx={{ flex: 1, minWidth: 110 }} />
      <Tooltip title={t('Знаков после запятой')}>
        <Select size="small" value={inst.decimals ?? 'auto'} sx={{ width: 92 }}
          onChange={(e) => onPatch({ decimals: e.target.value === 'auto' ? null : Number(e.target.value) })}>
          <MenuItem value="auto">{t('Авто')}</MenuItem>
          {[0, 1, 2, 3, 4, 5, 6].map((d) => <MenuItem key={d} value={d}>{t('{d} зн.', { d })}</MenuItem>)}
        </Select>
      </Tooltip>
      <IconButton size="small" disabled={index === 0} onClick={() => onMove(-1)} aria-label={t('Вверх')}><ArrowUpwardRounded fontSize="small" /></IconButton>
      <IconButton size="small" disabled={index === total - 1} onClick={() => onMove(1)} aria-label={t('Вниз')}><ArrowDownwardRounded fontSize="small" /></IconButton>
      <IconButton size="small" onClick={onRemove} aria-label={t('Удалить')} sx={{ color: m3.error }}><DeleteOutlineRounded fontSize="small" /></IconButton>
    </Paper>
  );
}

export function InstrumentsTab({ config, set, update, notify }: TabProps) {
  const { m3 } = useTheme();
  const [kind, setKind] = useState<SearchKind>('moex');
  const [input, setInput] = useState('');
  const [options, setOptions] = useState<SearchHit[]>([]);
  const [loading, setLoading] = useState(false);
  const d = config.display;
  const list = config.instruments;

  // Поиск с задержкой 350 мс, чтобы не дёргать API на каждую букву.
  useEffect(() => {
    let alive = true;
    const q = input.trim();
    if (kind !== 'fx' && q.length < 2) {
      setOptions([]);
      return;
    }
    setLoading(true);
    const timer = window.setTimeout(() => {
      searchInstruments(kind, q)
        .then((r) => alive && setOptions(r))
        .catch((e) => alive && (setOptions([]), notify(t('Поиск недоступен: {e}', { e: e instanceof Error ? e.message : String(e) }))))
        .finally(() => alive && setLoading(false));
    }, 350);
    return () => {
      alive = false;
      window.clearTimeout(timer);
    };
  }, [input, kind, notify]);

  const exists = (i: NewInst) => list.some((x) => instrumentKey(x) === instrumentKey(i));
  const add = (i: NewInst) => {
    if (exists(i)) return notify(t('{x} уже в списке', { x: i.ticker }));
    update((c) => ({ ...c, instruments: [...c.instruments, makeInstrument(i)] }));
    notify(t('Добавлено: {x}', { x: i.ticker }));
  };
  const patch = (id: string, p: Partial<Instrument>) =>
    update((c) => ({ ...c, instruments: c.instruments.map((x) => (x.id === id ? { ...x, ...p } : x)) }));
  const move = (from: number, to: number) =>
    update((c) => ({ ...c, instruments: arrayMove(c.instruments, from, to) }));
  const remove = (id: string) => update((c) => ({ ...c, instruments: c.instruments.filter((x) => x.id !== id) }));

  const sensors = useSensors(
    useSensor(PointerSensor, { activationConstraint: { distance: 4 } }),
    useSensor(KeyboardSensor, { coordinateGetter: sortableKeyboardCoordinates }),
  );
  const onDragEnd = (e: DragEndEvent) => {
    if (!e.over || e.active.id === e.over.id) return;
    move(list.findIndex((x) => x.id === e.active.id), list.findIndex((x) => x.id === e.over!.id));
  };

  const decSelect = (value: number, onChange: (v: number) => void) => (
    <Select size="small" value={value} onChange={(e) => onChange(Number(e.target.value))} sx={{ width: 90 }}>
      {[0, 1, 2, 3, 4, 5, 6].map((n) => <MenuItem key={n} value={n}>{n}</MenuItem>)}
    </Select>
  );

  return (
    <Stack spacing={2.5}>
      <Section title="Добавить инструмент" subtitle="Валютные пары ЦБ РФ, акции Мосбиржи в ₽, рынок США в $ и криптовалюты" icon={<AddRounded />}>
        <ToggleButtonGroup exclusive size="small" value={kind} onChange={(_, v) => v && (setKind(v), setInput(''))}>
          {KINDS.map((k) => <ToggleButton key={k.v} value={k.v}>{t(k.label)}</ToggleButton>)}
        </ToggleButtonGroup>
        <Autocomplete<SearchHit, false, false, false>
          options={options}
          loading={loading}
          value={null}
          inputValue={input}
          onInputChange={(_, v, reason) => reason !== 'reset' && setInput(v)}
          onChange={(_, hit) => { if (hit) { add(hit.instrument); setInput(''); } }}
          filterOptions={(x) => x}
          getOptionLabel={(o) => o.label}
          isOptionEqualToValue={(a, b) => instrumentKey(a.instrument) === instrumentKey(b.instrument)}
          noOptionsText={kind !== 'fx' && input.trim().length < 2 ? t('Введите минимум 2 символа') : t('Ничего не найдено')}
          loadingText={t('Поиск…')}
          renderOption={(props, o) => {
            const { key, ...rest } = props as typeof props & { key: string };
            return (
              <li key={key} {...rest}>
                <Box sx={{ display: 'flex', alignItems: 'center', gap: 1.5, width: '100%' }}>
                  <Typography fontWeight={600} sx={{ minWidth: 90 }}>{o.label}</Typography>
                  <Typography variant="body2" color="text.secondary" noWrap sx={{ flex: 1 }}>{o.sub}</Typography>
                  {exists(o.instrument) && <Chip size="small" label={t('в списке')} />}
                </Box>
              </li>
            );
          }}
          renderInput={(params) => (
            <TextField {...params} placeholder={t(KINDS.find((k) => k.v === kind)!.placeholder)}
              InputProps={{
                ...params.InputProps,
                startAdornment: <SearchRounded sx={{ color: m3.onSurfaceVariant, mr: 1 }} />,
                endAdornment: <>{loading && <CircularProgress size={18} />}{params.InputProps.endAdornment}</>,
              }} />
          )}
        />
        <Box sx={{ display: 'flex', flexWrap: 'wrap', gap: 1 }}>
          {QUICK[kind].map((i) => (
            <Chip key={i.symbol} label={i.ticker} title={t(i.title)} variant={exists(i) ? 'filled' : 'outlined'}
              icon={exists(i) ? undefined : <AddRounded />} onClick={() => add(i)} disabled={exists(i)} />
          ))}
        </Box>
      </Section>

      <Section title={t('Мои инструменты · {n}', { n: list.length })} subtitle="Перетаскивайте за ручку или стрелками; своё имя показывается в виджете вместо названия"
        icon={<FormatListNumberedRounded />}>
        {list.length === 0 && <Typography color="text.secondary">{t('Список пуст — добавьте тикеры выше.')}</Typography>}
        <DndContext sensors={sensors} collisionDetection={closestCenter} onDragEnd={onDragEnd}>
          <SortableContext items={list.map((i) => i.id)} strategy={verticalListSortingStrategy}>
            <Stack spacing={1}>
              {list.map((inst, idx) => (
                <SortableItem key={inst.id} inst={inst} index={idx} total={list.length}
                  onPatch={(p) => patch(inst.id, p)} onMove={(dir) => move(idx, idx + dir)} onRemove={() => remove(inst.id)} />
              ))}
            </Stack>
          </SortableContext>
        </DndContext>
      </Section>

      <Section title="Отображение котировок" icon={<TuneRounded />}>
        <Row label="Знаков после запятой: акции" hint="Для инструментов с точностью «Авто»">{decSelect(d.decimalsStock, (v) => set('display', { decimalsStock: v }))}</Row>
        <Row label="Знаков после запятой: валюты">{decSelect(d.decimalsFx, (v) => set('display', { decimalsFx: v }))}</Row>
        <Row label="Знаков после запятой: криптовалюты" hint="Цены меньше 1 автоматически получают 4 знака">{decSelect(d.decimalsCrypto, (v) => set('display', { decimalsCrypto: v }))}</Row>
        <Row label="Мини-график (Sparkline)" hint="Тонкая линия тренда рядом с ценой; пунктир — закрытие прошлого дня">
          <Switch checked={d.showSparkline} onChange={(e) => set('display', { showSparkline: e.target.checked })} />
        </Row>
        <Row label="Период графика" hint="Для курсов ЦБ всегда ~12 последних официальных курсов">
          <ToggleButtonGroup exclusive size="small" value={d.sparkPeriod} disabled={!d.showSparkline}
            onChange={(_, v) => v && set('display', { sparkPeriod: v })}>
            <ToggleButton value="day">{t('День')}</ToggleButton>
            <ToggleButton value="week">{t('Неделя')}</ToggleButton>
          </ToggleButtonGroup>
        </Row>
        <Row label="Изменение в процентах"><Switch checked={d.showChangePct} onChange={(e) => set('display', { showChangePct: e.target.checked })} /></Row>
        <Row label="Изменение в пунктах"><Switch checked={d.showChangeAbs} onChange={(e) => set('display', { showChangeAbs: e.target.checked })} /></Row>
        <Row label="Стиль изменения">
          <ToggleButtonGroup exclusive size="small" value={d.changeStyle} onChange={(_, v) => v && set('display', { changeStyle: v })}>
            <ToggleButton value="chip">{t('Бейдж')}</ToggleButton>
            <ToggleButton value="text">{t('Цветной текст')}</ToggleButton>
          </ToggleButtonGroup>
        </Row>
        <Row label="Тикер под названием"><Switch checked={d.showTicker} onChange={(e) => set('display', { showTicker: e.target.checked })} /></Row>
        <Row label="Символ валюты (₽, $)"><Switch checked={d.showCurrency} onChange={(e) => set('display', { showCurrency: e.target.checked })} /></Row>
        <Row label="Строка статуса" hint="Время обновления и статус бирж (торги идут / закрыта)">
          <Switch checked={d.showFooter} onChange={(e) => set('display', { showFooter: e.target.checked })} />
        </Row>
        <Row label="Формат чисел">
          <ToggleButtonGroup exclusive size="small" value={d.numberLocale} onChange={(_, v) => v && set('display', { numberLocale: v })}>
            <ToggleButton value="ru">1 234,56</ToggleButton>
            <ToggleButton value="en">1,234.56</ToggleButton>
          </ToggleButtonGroup>
        </Row>
      </Section>
    </Stack>
  );
}
