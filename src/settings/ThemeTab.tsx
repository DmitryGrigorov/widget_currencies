import { Box, ButtonBase, Chip, MenuItem, Select, Stack, Switch, TextField, ToggleButton, ToggleButtonGroup, Tooltip, Typography } from '@mui/material';
import { alpha, useTheme } from '@mui/material/styles';
import LightModeRounded from '@mui/icons-material/LightModeRounded';
import DarkModeRounded from '@mui/icons-material/DarkModeRounded';
import BrightnessAutoRounded from '@mui/icons-material/BrightnessAutoRounded';
import PaletteRounded from '@mui/icons-material/PaletteRounded';
import CheckRounded from '@mui/icons-material/CheckRounded';
import TrendingUpRounded from '@mui/icons-material/TrendingUpRounded';
import OpacityRounded from '@mui/icons-material/OpacityRounded';
import ContrastRounded from '@mui/icons-material/ContrastRounded';
import { SEED_PRESETS } from '../theme/material';
import { Row, Section, SliderRow, type TabProps } from './ui';
import { t } from '../i18n';

function ColorInput({ value, onChange, label }: { value: string; onChange: (v: string) => void; label: string }) {
  return (
    <Stack direction="row" spacing={1} alignItems="center">
      <Box component="label" sx={{ width: 36, height: 36, borderRadius: '50%', bgcolor: value, border: '2px solid', borderColor: 'divider', cursor: 'pointer', position: 'relative', overflow: 'hidden' }}>
        <input type="color" value={value} onChange={(e) => onChange(e.target.value)} aria-label={label}
          style={{ position: 'absolute', inset: 0, opacity: 0, cursor: 'pointer' }} />
      </Box>
      <TextField size="small" label={label} value={value} sx={{ width: 120 }}
        onChange={(e) => /^#[0-9a-fA-F]{0,6}$/.test(e.target.value) && onChange(e.target.value)} />
    </Stack>
  );
}

export function ThemeTab({ config, set }: TabProps) {
  const { m3 } = useTheme();
  const a = config.appearance;
  const isPreset = SEED_PRESETS.some((p) => p.color.toLowerCase() === a.seed.toLowerCase());

  const roles: Array<[string, string, string]> = [
    ['Primary', m3.primary, m3.onPrimary],
    ['Primary container', m3.primaryContainer, m3.onPrimaryContainer],
    ['Secondary container', m3.secondaryContainer, m3.onSecondaryContainer],
    ['Surface container', m3.surfaceContainer, m3.onSurface],
    ['Surface highest', m3.surfaceContainerHighest, m3.onSurface],
  ];

  return (
    <Stack spacing={2.5}>
      <Section title="Режим темы" icon={<ContrastRounded />}>
        <ToggleButtonGroup exclusive value={a.mode} onChange={(_, v) => v && set('appearance', { mode: v })}>
          <ToggleButton value="light"><LightModeRounded sx={{ mr: 1 }} fontSize="small" />{t('Светлая')}</ToggleButton>
          <ToggleButton value="dark"><DarkModeRounded sx={{ mr: 1 }} fontSize="small" />{t('Тёмная')}</ToggleButton>
          <ToggleButton value="system"><BrightnessAutoRounded sx={{ mr: 1 }} fontSize="small" />{t('Системная')}</ToggleButton>
        </ToggleButtonGroup>
        <Typography variant="caption" color="text.secondary">{t('«Системная» следует за темой приложений Windows (Параметры → Персонализация → Цвета).')}</Typography>
      </Section>

      <Section title="Dynamic Color" subtitle="Из одного исходного цвета строится вся тональная палитра Material You" icon={<PaletteRounded />}>
        <Stack direction="row" spacing={1.5} flexWrap="wrap" useFlexGap>
          {SEED_PRESETS.map((p) => {
            const active = p.color.toLowerCase() === a.seed.toLowerCase();
            return (
              <Tooltip key={p.name} title={p.name}>
                <ButtonBase onClick={() => set('appearance', { seed: p.color })} sx={{
                  width: 48, height: 48, borderRadius: active ? 3 : '50%', bgcolor: p.color, transition: 'border-radius .2s',
                  outline: active ? `3px solid ${m3.primary}` : 'none', outlineOffset: 2, color: '#fff',
                }}>
                  {active && <CheckRounded />}
                </ButtonBase>
              </Tooltip>
            );
          })}
          <Box sx={{ ml: 1 }}>
            <ColorInput label={t(isPreset ? 'Свой цвет' : 'Свой цвет ✓')} value={a.seed} onChange={(v) => v.length === 7 && set('appearance', { seed: v })} />
          </Box>
        </Stack>
        <Box>
          <Typography variant="caption" color="text.secondary">{t('Тональная палитра primary (0 → 100)')}</Typography>
          <Stack direction="row" sx={{ mt: 0.5, borderRadius: 2, overflow: 'hidden', height: 28 }}>
            {m3.tones.map((c, i) => <Box key={i} sx={{ flex: 1, bgcolor: c }} title={c} />)}
          </Stack>
        </Box>
        <Stack direction="row" spacing={1} flexWrap="wrap" useFlexGap>
          {roles.map(([n, bg, fg]) => (
            <Box key={n} sx={{ px: 1.5, py: 1, borderRadius: 2, bgcolor: bg, color: fg, fontSize: 12, fontWeight: 500, border: `1px solid ${m3.outlineVariant}` }}>{n}</Box>
          ))}
        </Stack>
      </Section>

      <Section title="Цвета роста и падения" icon={<TrendingUpRounded />}>
        <ToggleButtonGroup exclusive size="small" value={a.trend} onChange={(_, v) => v && set('appearance', { trend: v })}>
          <ToggleButton value="classic">{t('Классика')}</ToggleButton>
          <ToggleButton value="pastel">{t('Пастель Material You')}</ToggleButton>
          <ToggleButton value="mono">{t('Монохром')}</ToggleButton>
          <ToggleButton value="custom">{t('Свои цвета')}</ToggleButton>
        </ToggleButtonGroup>
        {a.trend === 'custom' && (
          <Stack direction="row" spacing={3}>
            <ColorInput label={t('Рост')} value={a.upColor} onChange={(v) => v.length === 7 && set('appearance', { upColor: v })} />
            <ColorInput label={t('Падение')} value={a.downColor} onChange={(v) => v.length === 7 && set('appearance', { downColor: v })} />
          </Stack>
        )}
        <Stack direction="row" spacing={1}>
          <Chip label="▲ +1,45%" sx={{ color: m3.up, bgcolor: alpha(m3.up, 0.16), fontWeight: 600 }} />
          <Chip label="▼ −0,82%" sx={{ color: m3.down, bgcolor: alpha(m3.down, 0.16), fontWeight: 600 }} />
        </Stack>
      </Section>

      <Section title="Прозрачность и стекло" subtitle="0% фона — видны только «парящие» цифры с тенью" icon={<OpacityRounded />}>
        <SliderRow label="Непрозрачность фона карточки" value={a.bgOpacity} min={0} max={100} unit="%" onChange={(v) => set('appearance', { bgOpacity: v })} />
        <SliderRow label="Непрозрачность текста" value={a.textOpacity} min={20} max={100} unit="%" onChange={(v) => set('appearance', { textOpacity: v })} />
        <SliderRow label="Тень под текстом" hint="Читаемость на любых обоях при прозрачном фоне" value={a.textShadow} min={0} max={100} unit="%" onChange={(v) => set('appearance', { textShadow: v })} />
        <SliderRow label="Размытие (backdrop-filter: blur)" hint="CSS-размытие подложки. Обои за окном размывает «Стекло Windows» ниже"
          value={a.blur} min={0} max={40} unit=" px" onChange={(v) => set('appearance', { blur: v })} />
        <Row label="Стекло Windows (матовая подложка)" hint="Нативный эффект DWM: размывает рабочий стол под виджетом. Mica — только Windows 11">
          <Select size="small" value={a.glass} onChange={(e) => set('appearance', { glass: e.target.value as typeof a.glass })} sx={{ width: 170 }}>
            <MenuItem value="none">{t('Нет')}</MenuItem>
            <MenuItem value="acrylic">Acrylic</MenuItem>
            <MenuItem value="blur">Blur (Win 10)</MenuItem>
            <MenuItem value="mica">Mica (Win 11)</MenuItem>
          </Select>
        </Row>
        <Row label="Тень карточки (elevation)"><Switch checked={a.cardShadow} onChange={(e) => set('appearance', { cardShadow: e.target.checked })} /></Row>
      </Section>
    </Stack>
  );
}
