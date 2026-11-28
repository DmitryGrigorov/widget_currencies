import { useEffect, useRef, type MouseEvent } from 'react';
import { useTheme } from '@mui/material/styles';
import type { AppConfig } from '../types';
import { call, isTauri, startDrag } from '../platform';
import { useQuotes } from '../hooks/useQuotes';
import { useAutoSize, useCursorOver } from '../hooks/useWindowEffects';
import { hexToRgb } from '../theme/material';
import type { useConfig } from '../config/useConfig';
import { WidgetView } from './WidgetView';

/** Поля вокруг карточки, чтобы мягкая тень не обрезалась краем прозрачного окна. */
const SHADOW_PAD = 12;

interface Props {
  config: AppConfig;
  set: ReturnType<typeof useConfig>['set'];
}

export function Widget({ config, set }: Props) {
  const { quotes, errors, status, refresh } = useQuotes(config, true);
  const { m3 } = useTheme();
  const ref = useRef<HTMLDivElement>(null);
  useAutoSize(ref, true);

  const locked = config.window.locked;
  const ghostOn = locked && config.window.ghost;
  const over = useCursorOver(ghostOn);
  const glass = config.appearance.glass;

  // Нативное стекло Windows (Acrylic/Blur/Mica) с тонировкой цветом поверхности темы.
  useEffect(() => {
    if (!isTauri) return;
    const { r, g, b } = hexToRgb(m3.surfaceContainer);
    call('set_glass', { kind: glass, r, g, b, a: Math.round(config.appearance.bgOpacity * 2.55), dark: m3.dark })
      .catch((e) => console.warn('set_glass:', e));
  }, [glass, m3.surfaceContainer, m3.dark, config.appearance.bgOpacity]);

  // Перетаскивание за любую область карточки, кроме кнопок и вкладок.
  const onMouseDown = (e: MouseEvent) => {
    if (locked || e.button !== 0) return;
    if ((e.target as HTMLElement).closest('button, [role="tab"], input, a')) return;
    void startDrag();
  };

  return (
    <div
      ref={ref}
      onMouseDown={onMouseDown}
      style={{
        display: 'inline-block',
        width: 'max-content',
        padding: glass !== 'none' ? 0 : SHADOW_PAD,
        opacity: ghostOn && over ? config.window.ghostOpacity / 100 : 1,
        transition: 'opacity .25s ease',
      }}
    >
      <WidgetView
        config={config}
        quotes={quotes}
        errors={errors}
        status={status}
        interactive={!locked}
        glassActive={glass !== 'none'}
        onRefresh={() => void refresh(true)}
        onSettings={() => void call('open_settings').catch(() => (location.hash = '#settings'))}
        onLock={() => set('window', { locked: true })}
      />
    </div>
  );
}
