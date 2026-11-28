import { useCallback, useEffect, useRef, useState, type ReactNode } from 'react';
import { Avatar, Box, Snackbar, Stack, Tab, Tabs, ToggleButton, ToggleButtonGroup, Tooltip, Typography } from '@mui/material';
import { useTheme } from '@mui/material/styles';
import ShowChartRounded from '@mui/icons-material/ShowChartRounded';
import CurrencyExchangeRounded from '@mui/icons-material/CurrencyExchangeRounded';
import PaletteRounded from '@mui/icons-material/PaletteRounded';
import TextFieldsRounded from '@mui/icons-material/TextFieldsRounded';
import SettingsSuggestRounded from '@mui/icons-material/SettingsSuggestRounded';
import { useQuotes } from '../hooks/useQuotes';
import { WidgetView } from '../widget/WidgetView';
import { InstrumentsTab } from './InstrumentsTab';
import { ThemeTab } from './ThemeTab';
import { LayoutTab } from './LayoutTab';
import { SystemTab } from './SystemTab';
import type { TabProps } from './ui';
import { t } from '../i18n';

const TABS = [
  { label: 'Валюты и тикеры', icon: <CurrencyExchangeRounded />, C: InstrumentsTab },
  { label: 'Тема и прозрачность', icon: <PaletteRounded />, C: ThemeTab },
  { label: 'Шрифты и компоновка', icon: <TextFieldsRounded />, C: LayoutTab },
  { label: 'Обновление и система', icon: <SettingsSuggestRounded />, C: SystemTab },
];

const WALLPAPERS = {
  dark: 'linear-gradient(135deg, #0f2027 0%, #203a43 45%, #6a3093 100%)',
  light: 'linear-gradient(135deg, #fdfbfb 0%, #dfe9f3 50%, #c3cfe2 100%)',
  photo: 'radial-gradient(circle at 20% 30%, #f9d423 0, transparent 35%), radial-gradient(circle at 80% 70%, #2b5876 0, transparent 45%), linear-gradient(160deg, #4e4376, #ff4e50)',
  checker: 'repeating-conic-gradient(#8a8a8a 0 25%, #b5b5b5 0 50%) 50% / 18px 18px',
};

/** Превью показывает виджет в натуральную величину, а если он шире панели — уменьшает (CSS zoom). */
function FitToWidth({ children }: { children: ReactNode }) {
  const outer = useRef<HTMLDivElement>(null);
  const inner = useRef<HTMLDivElement>(null);
  const [zoom, setZoom] = useState(1);
  const zoomRef = useRef(1);
  useEffect(() => {
    const o = outer.current;
    const i = inner.current;
    if (!o || !i) return;
    const ro = new ResizeObserver(() => {
      // Видимая ширина уже умножена на текущий zoom — делим обратно, получаем натуральную.
      // Иначе масштаб влияет сам на себя и превью «дёргается» между двумя значениями.
      const natural = i.getBoundingClientRect().width / zoomRef.current;
      if (!natural) return;
      const next = Math.min(1, Math.floor((o.clientWidth / natural) * 100) / 100);
      if (Math.abs(next - zoomRef.current) >= 0.02) {
        zoomRef.current = next;
        setZoom(next);
      }
    });
    ro.observe(o);
    ro.observe(i);
    return () => ro.disconnect();
  }, []);
  return (
    <Box ref={outer} sx={{ width: '100%', display: 'flex', justifyContent: 'center' }}>
      <Box sx={{ zoom }}>
        <Box ref={inner} sx={{ width: 'max-content' }}>{children}</Box>
      </Box>
    </Box>
  );
}

export function SettingsWindow(props: Omit<TabProps, 'notify'>) {
  const { m3 } = useTheme();
  const [tab, setTab] = useState(0);
  const [msg, setMsg] = useState<string | null>(null);
  const [wall, setWall] = useState<keyof typeof WALLPAPERS>('photo');
  // превью читает кэш котировок, который пишет окно виджета
  const { quotes, errors, status } = useQuotes(props.config, false);
  const notify = useCallback((m: string) => setMsg(m), []);
  const Current = TABS[tab].C;

  return (
    <Box sx={{ height: '100vh', display: 'flex', flexDirection: 'column', bgcolor: m3.surface }}>
      <Stack direction="row" alignItems="center" spacing={2} sx={{ px: 3, pt: 2.5, pb: 1 }}>
        <Avatar sx={{ bgcolor: m3.primaryContainer, color: m3.onPrimaryContainer, width: 44, height: 44, borderRadius: 3.5 }}>
          <ShowChartRounded />
        </Avatar>
        <Box>
          <Typography variant="h6" fontWeight={600} lineHeight={1.2}>{t('Виджет котировок')}</Typography>
          <Typography variant="body2" color="text.secondary">{t('Изменения применяются сразу и автоматически сохраняются в config.json')}</Typography>
        </Box>
        <Box sx={{ flex: 1 }} />
        <Tooltip title={t('Язык интерфейса')}>
          <ToggleButtonGroup exclusive size="small" value={props.config.display.language}
            onChange={(_, v) => v && props.set('display', { language: v, numberLocale: v })}
            sx={{ '& .MuiToggleButton-root': { px: 1.5, fontWeight: 600 } }}>
            <ToggleButton value="ru">RU</ToggleButton>
            <ToggleButton value="en">EN</ToggleButton>
          </ToggleButtonGroup>
        </Tooltip>
      </Stack>

      <Tabs value={tab} onChange={(_, v) => setTab(v)} variant="scrollable" sx={{ px: 2, borderBottom: `1px solid ${m3.outlineVariant}` }}>
        {TABS.map((x) => <Tab key={x.label} label={t(x.label)} icon={x.icon} iconPosition="start" />)}
      </Tabs>

      <Box sx={{ flex: 1, minHeight: 0, display: 'flex' }}>
        <Box sx={{ flex: 1, minWidth: 0, overflow: 'auto', p: 3 }}>
          <Box sx={{ maxWidth: 820, mx: 'auto' }}>
            <Current {...props} notify={notify} />
          </Box>
        </Box>

        <Box sx={{
          width: 400, flexShrink: 0, borderLeft: `1px solid ${m3.outlineVariant}`, bgcolor: m3.surfaceContainerLow,
          display: 'none', '@media (min-width: 1040px)': { display: 'flex' }, flexDirection: 'column',
        }}>
          <Stack direction="row" alignItems="center" justifyContent="space-between" sx={{ px: 2, py: 1.5 }}>
            <Typography variant="subtitle2" fontWeight={600}>Live Preview</Typography>
            <ToggleButtonGroup exclusive size="small" value={wall} onChange={(_, v) => v && setWall(v)}
              sx={{ '& .MuiToggleButton-root': { px: 1, py: 0.25, fontSize: 12 } }}>
              <ToggleButton value="photo">{t('Обои')}</ToggleButton>
              <ToggleButton value="dark">{t('Тёмные')}</ToggleButton>
              <ToggleButton value="light">{t('Светлые')}</ToggleButton>
              <ToggleButton value="checker">▦</ToggleButton>
            </ToggleButtonGroup>
          </Stack>
          <Box sx={{ flex: 1, overflow: 'auto', scrollbarGutter: 'stable', m: 2, mt: 0, borderRadius: 4, background: WALLPAPERS[wall], p: 2.5, display: 'flex', alignItems: 'flex-start', justifyContent: 'center' }}>
            <FitToWidth>
              <WidgetView config={props.config} quotes={quotes} errors={errors} status={status} interactive={false} />
            </FitToWidth>
          </Box>
          {props.config.appearance.glass !== 'none' && (
            <Typography variant="caption" color="text.secondary" sx={{ px: 2, pb: 1.5 }}>
              {t('Стекло Windows видно только на самом рабочем столе.')}
            </Typography>
          )}
        </Box>
      </Box>

      <Snackbar open={!!msg} autoHideDuration={2600} onClose={() => setMsg(null)} message={msg}
        anchorOrigin={{ vertical: 'bottom', horizontal: 'left' }} />
    </Box>
  );
}
