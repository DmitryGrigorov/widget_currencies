import { useEffect, useState } from 'react';
import {
  Button, Dialog, DialogActions, DialogContent, DialogContentText, DialogTitle, Stack, Switch,
  ToggleButton, ToggleButtonGroup, Typography,
} from '@mui/material';
import { open as openDialog, save as saveDialog } from '@tauri-apps/plugin-dialog';
import UpdateRounded from '@mui/icons-material/UpdateRounded';
import PowerSettingsNewRounded from '@mui/icons-material/PowerSettingsNewRounded';
import WebAssetRounded from '@mui/icons-material/WebAssetRounded';
import SaveAltRounded from '@mui/icons-material/SaveAltRounded';
import FileUploadRounded from '@mui/icons-material/FileUploadRounded';
import FileDownloadRounded from '@mui/icons-material/FileDownloadRounded';
import RefreshRounded from '@mui/icons-material/RefreshRounded';
import RestartAltRounded from '@mui/icons-material/RestartAltRounded';
import { broadcast, call, isTauri, on } from '../platform';
import { defaultConfig, mergeConfig } from '../config/defaults';
import { Row, Section, SliderRow, type TabProps } from './ui';
import { t } from '../i18n';

const INTERVALS = [
  { v: 15, label: '15 сек' },
  { v: 60, label: '1 мин' },
  { v: 300, label: '5 мин' },
  { v: 900, label: '15 мин' },
  { v: 3600, label: '1 час' },
];

const JSON_FILTER = [{ name: 'JSON', extensions: ['json'] }];

export function SystemTab({ config, set, replace, notify }: TabProps) {
  const w = config.window;
  const [autostart, setAutostart] = useState(false);
  const [configPath, setConfigPath] = useState('');
  const [confirmReset, setConfirmReset] = useState(false);

  useEffect(() => {
    if (!isTauri) return;
    call<boolean>('get_autostart').then(setAutostart).catch(() => {});
    call<string>('get_config_path').then(setConfigPath).catch(() => {});
    const un = on<boolean>('autostart-changed', setAutostart); // переключили из трея
    return () => void un.then((f) => f());
  }, []);

  const toggleAutostart = async (enabled: boolean) => {
    try {
      setAutostart(await call<boolean>('set_autostart', { enabled }));
      notify(t(enabled ? 'Виджет будет запускаться вместе с Windows' : 'Автозапуск выключен'));
    } catch (e) {
      notify(t('Не удалось изменить автозапуск: {e}', { e: String(e) }));
    }
  };

  const exportJson = async () => {
    const text = JSON.stringify(config, null, 2);
    try {
      if (isTauri) {
        const path = await saveDialog({ defaultPath: 'quotes-widget-config.json', filters: JSON_FILTER });
        if (!path) return;
        await call('write_text_file', { path, contents: text });
        notify(t('Сохранено: {p}', { p: path }));
      } else {
        const a = document.createElement('a');
        a.href = URL.createObjectURL(new Blob([text], { type: 'application/json' }));
        a.download = 'quotes-widget-config.json';
        a.click();
      }
    } catch (e) {
      notify(t('Ошибка экспорта: {e}', { e: String(e) }));
    }
  };

  const importJson = async () => {
    try {
      let text: string | undefined;
      if (isTauri) {
        const path = await openDialog({ multiple: false, directory: false, filters: JSON_FILTER });
        if (!path || Array.isArray(path)) return;
        text = await call<string>('read_text_file', { path });
      } else {
        text = await new Promise<string | undefined>((res) => {
          const input = document.createElement('input');
          input.type = 'file';
          input.accept = '.json,application/json';
          input.onchange = () => input.files?.[0]?.text().then(res) ?? res(undefined);
          input.click();
        });
      }
      if (!text) return;
      const parsed = JSON.parse(text);
      if (!parsed || typeof parsed !== 'object') throw new Error(t('это не объект настроек'));
      replace(mergeConfig(parsed));
      notify(t('Настройки импортированы'));
    } catch (e) {
      notify(t('Ошибка импорта: {e}', { e: e instanceof Error ? e.message : String(e) }));
    }
  };

  return (
    <Stack spacing={2.5}>
      <Section title="Обновление котировок" icon={<UpdateRounded />}
        action={<Button variant="outlined" startIcon={<RefreshRounded />} onClick={() => { void broadcast('refresh-quotes'); notify(t('Запрошено обновление')); }}>{t('Обновить сейчас')}</Button>}>
        <ToggleButtonGroup exclusive value={config.update.intervalSec} onChange={(_, v) => v && set('update', { intervalSec: v })}>
          {INTERVALS.map((i) => <ToggleButton key={i.v} value={i.v}>{t(i.label)}</ToggleButton>)}
        </ToggleButtonGroup>
        <Row label="Экономия трафика в неторговое время" hint="Когда биржа закрыта, её тикеры опрашиваются не чаще раза в 30 минут">
          <Switch checked={config.update.saveTraffic} onChange={(e) => set('update', { saveTraffic: e.target.checked })} />
        </Row>
        <Typography variant="caption" color="text.secondary">
          {t('Мосбиржа без подписки отдаёт данные с задержкой ~15 мин; CoinGecko кэшируется минимум на минуту из-за лимитов бесплатного API.')}
        </Typography>
      </Section>

      <Section title="Система" icon={<PowerSettingsNewRounded />}>
        <Row label="Автозапуск при входе в Windows" hint="Запись в HKCU\…\CurrentVersion\Run; старт тихо, без консоли, сразу в трей">
          <Switch checked={autostart} disabled={!isTauri} onChange={(e) => void toggleAutostart(e.target.checked)} />
        </Row>
      </Section>

      <Section title="Поведение окна" icon={<WebAssetRounded />}>
        <Row label="Уровень окна">
          <ToggleButtonGroup exclusive size="small" value={w.level} onChange={(_, v) => v && set('window', { level: v })}>
            <ToggleButton value="top">{t('Поверх всех окон')}</ToggleButton>
            <ToggleButton value="normal">{t('Обычное')}</ToggleButton>
            <ToggleButton value="desktop">{t('На рабочем столе')}</ToggleButton>
          </ToggleButtonGroup>
        </Row>
        <Row label="Заблокировать позицию" hint="Клики проходят сквозь виджет. Разблокировать — здесь или в меню трея">
          <Switch checked={w.locked} onChange={(e) => set('window', { locked: e.target.checked })} />
        </Row>
        <Row label="Сбросить позицию" hint="Вернуть виджет в правый верхний угол основного монитора">
          <Button variant="outlined" startIcon={<RestartAltRounded />} disabled={!isTauri}
            onClick={() => call('reset_position').then(() => notify(t('Позиция сброшена'))).catch((e) => notify(String(e)))}>{t('Сбросить')}</Button>
        </Row>
        <Row label="Режим «Призрак»" hint="В заблокированном режиме виджет становится полупрозрачным под курсором">
          <Switch checked={w.ghost} onChange={(e) => set('window', { ghost: e.target.checked })} />
        </Row>
        {w.ghost && (
          <SliderRow label="Прозрачность при наведении" value={w.ghostOpacity} min={5} max={90} unit="%" onChange={(v) => set('window', { ghostOpacity: v })} />
        )}
      </Section>

      <Section title="Настройки и список тикеров" icon={<SaveAltRounded />}
        subtitle={configPath ? t('Автосохранение: {p}', { p: configPath }) : 'Изменения сохраняются автоматически'}>
        <Stack direction="row" spacing={1.5} flexWrap="wrap" useFlexGap>
          <Button variant="contained" startIcon={<FileDownloadRounded />} onClick={() => void exportJson()}>{t('Экспорт в JSON')}</Button>
          <Button variant="outlined" startIcon={<FileUploadRounded />} onClick={() => void importJson()}>{t('Импорт из JSON')}</Button>
          <Button color="error" startIcon={<RestartAltRounded />} onClick={() => setConfirmReset(true)}>{t('Сбросить всё')}</Button>
        </Stack>
      </Section>

      <Dialog open={confirmReset} onClose={() => setConfirmReset(false)} PaperProps={{ sx: { borderRadius: 7, p: 1 } }}>
        <DialogTitle>{t('Сбросить настройки?')}</DialogTitle>
        <DialogContent>
          <DialogContentText>{t('Список тикеров, тема и компоновка вернутся к значениям по умолчанию. Экспортируйте JSON, если хотите сохранить текущие.')}</DialogContentText>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setConfirmReset(false)}>{t('Отмена')}</Button>
          <Button color="error" variant="contained" onClick={() => { replace(defaultConfig()); setConfirmReset(false); notify(t('Настройки сброшены')); }}>{t('Сбросить')}</Button>
        </DialogActions>
      </Dialog>
    </Stack>
  );
}
