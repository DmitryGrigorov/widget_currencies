import { useEffect, useState } from 'react';
import { Autocomplete, Box, MenuItem, Select, Stack, Switch, TextField, ToggleButton, ToggleButtonGroup, Typography } from '@mui/material';
import TextFieldsRounded from '@mui/icons-material/TextFieldsRounded';
import ViewListRounded from '@mui/icons-material/ViewListRounded';
import TableRowsRounded from '@mui/icons-material/TableRowsRounded';
import ViewWeekRounded from '@mui/icons-material/ViewWeekRounded';
import GridViewRounded from '@mui/icons-material/GridViewRounded';
import DashboardCustomizeRounded from '@mui/icons-material/DashboardCustomizeRounded';
import type { AppConfig } from '../types';
import { call, isTauri } from '../platform';
import { FONT_PRESETS, fontStack } from '../theme/material';
import { Row, Section, SliderRow, WEIGHTS, type TabProps } from './ui';
import { t } from '../i18n';

const FALLBACK_SYSTEM = ['Segoe UI', 'Segoe UI Variable', 'Bahnschrift', 'Consolas', 'Cascadia Code', 'Cascadia Mono', 'Calibri', 'Arial', 'Verdana', 'Tahoma', 'Trebuchet MS'];

interface FontOpt { name: string; group: string }

type Typo = AppConfig['typography'];

function TypoBlock({ title, sample, size, weight, family, onSize, onWeight }: {
  title: string; sample: string; size: number; weight: number; family: string;
  onSize: (v: number) => void; onWeight: (v: number) => void;
}) {
  return (
    <Box>
      <Stack direction="row" alignItems="center" justifyContent="space-between" sx={{ mb: 0.5 }}>
        <Typography variant="body1" fontWeight={500}>{t(title)}</Typography>
        <Typography sx={{ fontFamily: fontStack(family), fontSize: size, fontWeight: weight, fontVariantNumeric: 'tabular-nums' }}>{sample}</Typography>
      </Stack>
      <Stack direction="row" spacing={2} alignItems="center">
        <Box sx={{ flex: 1 }}><SliderRow label="Размер" value={size} min={9} max={32} unit=" px" onChange={onSize} /></Box>
        <Select size="small" value={weight} onChange={(e) => onWeight(Number(e.target.value))} sx={{ width: 170 }}>
          {WEIGHTS.map((w) => <MenuItem key={w.v} value={w.v} sx={{ fontWeight: w.v }}>{w.label}</MenuItem>)}
        </Select>
      </Stack>
    </Box>
  );
}

export function LayoutTab({ config, set }: TabProps) {
  const ty0 = config.typography;
  const L = config.layout;
  const [system, setSystem] = useState<string[]>(FALLBACK_SYSTEM);

  useEffect(() => {
    if (isTauri) call<string[]>('list_system_fonts').then((f) => f.length && setSystem(f)).catch(() => {});
  }, []);

  const options: FontOpt[] = [
    ...FONT_PRESETS.map((f) => ({ name: f.name, group: t('Встроенные') })),
    ...system.filter((s) => !FONT_PRESETS.some((f) => f.name === s)).map((name) => ({ name, group: t('Шрифты Windows') })),
  ];
  const ty = (p: Partial<Typo>) => set('typography', p);

  return (
    <Stack spacing={2.5}>
      <Section title="Шрифт" subtitle="Встроенные шрифты работают офлайн; можно ввести имя любого установленного шрифта" icon={<TextFieldsRounded />}>
        <Autocomplete<FontOpt, false, true, true>
          freeSolo
          disableClearable
          options={options}
          groupBy={(o) => o.group}
          value={options.find((o) => o.name === ty0.family) ?? { name: ty0.family, group: t('Свой') }}
          getOptionLabel={(o) => (typeof o === 'string' ? o : o.name)}
          isOptionEqualToValue={(a, b) => a.name === b.name}
          onChange={(_, v) => { const name = typeof v === 'string' ? v : v?.name; if (name) ty({ family: name }); }}
          renderOption={(props, o) => {
            const { key, ...rest } = props as typeof props & { key: string };
            return <li key={key} {...rest} style={{ fontFamily: fontStack(o.name) }}>{o.name}</li>;
          }}
          renderInput={(p) => <TextField {...p} label={t('Семейство шрифта')} />}
        />
        <Typography variant="caption" color="text.secondary">{t('«Google Sans» не распространяется свободно — используется, если установлен в системе.')}</Typography>
        <TypoBlock title="Тикеры и названия" sample={t('Сбербанк')} family={ty0.family} size={ty0.tickerSize} weight={ty0.tickerWeight}
          onSize={(v) => ty({ tickerSize: v })} onWeight={(v) => ty({ tickerWeight: v })} />
        <TypoBlock title="Цены" sample="285,73 ₽" family={ty0.family} size={ty0.priceSize} weight={ty0.priceWeight}
          onSize={(v) => ty({ priceSize: v })} onWeight={(v) => ty({ priceWeight: v })} />
        <TypoBlock title="Изменение" sample="+1,45%" family={ty0.family} size={ty0.changeSize} weight={ty0.changeWeight}
          onSize={(v) => ty({ changeSize: v })} onWeight={(v) => ty({ changeWeight: v })} />
      </Section>

      <Section title="Компоновка" icon={<DashboardCustomizeRounded />}>
        <Row label="Раскладка">
          <ToggleButtonGroup exclusive size="small" value={L.mode} onChange={(_, v) => v && set('layout', { mode: v })}>
            <ToggleButton value="list"><ViewListRounded fontSize="small" sx={{ mr: 0.75 }} />{t('Список')}</ToggleButton>
            <ToggleButton value="table"><TableRowsRounded fontSize="small" sx={{ mr: 0.75 }} />{t('Таблица')}</ToggleButton>
            <ToggleButton value="ticker"><ViewWeekRounded fontSize="small" sx={{ mr: 0.75 }} />{t('Лента')}</ToggleButton>
            <ToggleButton value="grid"><GridViewRounded fontSize="small" sx={{ mr: 0.75 }} />{t('Сетка')}</ToggleButton>
          </ToggleButtonGroup>
        </Row>
        <Row label="Группировка" hint="«Валюты», «Акции РФ (₽)», «Акции США ($)», «Крипто»">
          <ToggleButtonGroup exclusive size="small" value={L.grouping} onChange={(_, v) => v && set('layout', { grouping: v })}>
            <ToggleButton value="none">{t('Без групп')}</ToggleButton>
            <ToggleButton value="blocks">{t('Блоки')}</ToggleButton>
            <ToggleButton value="tabs">{t('Вкладки')}</ToggleButton>
          </ToggleButtonGroup>
        </Row>
        <SliderRow label="Внутренние отступы (padding)" value={L.padding} min={0} max={32} unit=" px" onChange={(v) => set('layout', { padding: v })} />
        <SliderRow label="Расстояние между элементами (gap)" value={L.gap} min={0} max={24} unit=" px" onChange={(v) => set('layout', { gap: v })} />
        <SliderRow label="Скругление углов (border-radius)" value={L.radius} min={0} max={40} unit=" px" onChange={(v) => set('layout', { radius: v })} />
        {L.mode === 'grid' && (
          <SliderRow label="Колонок в сетке" value={L.columns} min={1} max={6} onChange={(v) => set('layout', { columns: v })} />
        )}
        {L.mode === 'ticker' && (
          <>
            <Row label="Бегущая строка" hint="Выключено — статичная горизонтальная лента">
              <Switch checked={L.tickerAnimate} onChange={(e) => set('layout', { tickerAnimate: e.target.checked })} />
            </Row>
            <SliderRow label="Ширина ленты" value={L.tickerWidth} min={240} max={1920} step={10} unit=" px" onChange={(v) => set('layout', { tickerWidth: v })} />
            {L.tickerAnimate && (
              <SliderRow label="Скорость прокрутки" value={L.tickerSpeed} min={10} max={150} unit=" px/с" onChange={(v) => set('layout', { tickerSpeed: v })} />
            )}
          </>
        )}
      </Section>
    </Stack>
  );
}
