import type { ReactNode } from 'react';
import { Box, Paper, Slider, Stack, Typography } from '@mui/material';
import { useTheme } from '@mui/material/styles';
import type { AppConfig } from '../types';
import type { useConfig } from '../config/useConfig';
import { t } from '../i18n';

export interface TabProps {
  config: AppConfig;
  set: ReturnType<typeof useConfig>['set'];
  update: ReturnType<typeof useConfig>['update'];
  replace: ReturnType<typeof useConfig>['replace'];
  notify: (msg: string) => void;
}

/** Карточка-секция в стиле M3 (surface-container-low, скругление 16). */
export function Section({ title, subtitle, icon, action, children }: {
  title: string; subtitle?: string; icon?: ReactNode; action?: ReactNode; children: ReactNode;
}) {
  const { m3 } = useTheme();
  return (
    <Paper elevation={0} sx={{ p: 2.5, borderRadius: 4, bgcolor: m3.surfaceContainerLow, border: `1px solid ${m3.outlineVariant}` }}>
      <Stack direction="row" alignItems="center" spacing={1.5} sx={{ mb: 2 }}>
        {icon && <Box sx={{ color: m3.primary, display: 'flex' }}>{icon}</Box>}
        <Box sx={{ flex: 1 }}>
          <Typography variant="subtitle1" fontWeight={600}>{t(title)}</Typography>
          {subtitle && <Typography variant="body2" color="text.secondary">{t(subtitle)}</Typography>}
        </Box>
        {action}
      </Stack>
      <Stack spacing={2}>{children}</Stack>
    </Paper>
  );
}

/** Строка настройки: подпись + пояснение слева, контрол справа. */
export function Row({ label, hint, children }: { label: string; hint?: ReactNode; children: ReactNode }) {
  return (
    <Stack direction="row" alignItems="center" justifyContent="space-between" spacing={2}>
      <Box sx={{ minWidth: 0 }}>
        <Typography variant="body1">{t(label)}</Typography>
        {hint && <Typography variant="caption" color="text.secondary" component="div">{typeof hint === 'string' ? t(hint) : hint}</Typography>}
      </Box>
      <Box sx={{ flexShrink: 0 }}>{children}</Box>
    </Stack>
  );
}

export function SliderRow({ label, hint, value, min, max, step = 1, unit = '', onChange }: {
  label: string; hint?: string; value: number; min: number; max: number; step?: number; unit?: string;
  onChange: (v: number) => void;
}) {
  return (
    <Box>
      <Stack direction="row" justifyContent="space-between" alignItems="baseline">
        <Typography variant="body1">{t(label)}</Typography>
        <Typography variant="body2" color="primary" fontWeight={600} sx={{ fontVariantNumeric: 'tabular-nums' }}>
          {value}{t(unit)}
        </Typography>
      </Stack>
      {hint && <Typography variant="caption" color="text.secondary">{t(hint)}</Typography>}
      <Slider size="small" value={value} min={min} max={max} step={step} valueLabelDisplay="auto"
        onChange={(_, v) => onChange(v as number)} sx={{ mt: 0.5 }} />
    </Box>
  );
}

export const WEIGHTS = [
  { v: 300, label: '300 · Light' },
  { v: 400, label: '400 · Regular' },
  { v: 500, label: '500 · Medium' },
  { v: 600, label: '600 · SemiBold' },
  { v: 700, label: '700 · Bold' },
  { v: 800, label: '800 · ExtraBold' },
];
