import { useMemo } from 'react';
import { CssBaseline } from '@mui/material';
import { ThemeProvider } from '@mui/material/styles';
import { useConfig } from './config/useConfig';
import { useSystemDark } from './hooks/useWindowEffects';
import { buildTheme } from './theme/material';
import { currentView } from './platform';
import { Widget } from './widget/Widget';
import { SettingsWindow } from './settings/SettingsWindow';
import { setLang } from './i18n';

const view = currentView();

export function App() {
  const cfg = useConfig();
  const systemDark = useSystemDark(); // «Системная» тема следует за темой Windows
  const { config } = cfg;
  const appearance = config?.appearance;
  const theme = useMemo(
    () => (config ? buildTheme(config, systemDark) : null),
    // тема зависит только от внешнего вида — не пересобираем её при смене тикеров
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [appearance, systemDark],
  );
  if (!config || !theme) return null;
  setLang(config.display.language); // до рендера детей: t() читает текущий язык

  return (
    <ThemeProvider theme={theme}>
      {view === 'settings' ? (
        <>
          <CssBaseline />
          <SettingsWindow config={config} set={cfg.set} update={cfg.update} replace={cfg.replace} />
        </>
      ) : (
        <Widget config={config} set={cfg.set} />
      )}
    </ThemeProvider>
  );
}
