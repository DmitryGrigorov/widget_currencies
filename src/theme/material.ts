/**
 * Material You (M3) Dynamic Color → тема MUI.
 * Из одного seed-цвета алгоритм Google (SchemeTonalSpot — как в Android 12+) строит
 * тональные палитры и все роли M3, включая surface-container-тона.
 */
import {
  argbFromHex, hexFromArgb, Hct, MaterialDynamicColors as C, SchemeTonalSpot, TonalPalette,
} from '@material/material-color-utilities';
import { alpha, createTheme, type Theme } from '@mui/material/styles';
import type { AppConfig, TrendPalette } from '../types';

export interface M3Tokens {
  dark: boolean;
  primary: string; onPrimary: string; primaryContainer: string; onPrimaryContainer: string;
  secondaryContainer: string; onSecondaryContainer: string; tertiary: string;
  surface: string; surfaceContainerLowest: string; surfaceContainerLow: string; surfaceContainer: string;
  surfaceContainerHigh: string; surfaceContainerHighest: string;
  onSurface: string; onSurfaceVariant: string; outline: string; outlineVariant: string;
  inverseSurface: string; inverseOnSurface: string; error: string;
  up: string; down: string;
  /** Тональная палитра primary 0..100 — для превью в настройках. */
  tones: string[];
}

declare module '@mui/material/styles' {
  interface Theme { m3: M3Tokens }
  interface ThemeOptions { m3?: M3Tokens }
}

export const SEED_PRESETS: Array<{ name: string; color: string }> = [
  { name: 'Indigo', color: '#3F51B5' },
  { name: 'Teal', color: '#009688' },
  { name: 'Emerald', color: '#2E7D5B' },
  { name: 'Deep Purple', color: '#673AB7' },
  { name: 'Amber', color: '#FFB300' },
];

export const FONT_PRESETS: Array<{ name: string; stack: string }> = [
  { name: 'Roboto', stack: 'Roboto, "Segoe UI", sans-serif' },
  { name: 'Roboto Mono', stack: '"Roboto Mono", Consolas, monospace' },
  { name: 'Google Sans', stack: '"Google Sans", "Google Sans Text", "Product Sans", "Segoe UI Variable Display", Roboto, sans-serif' },
  { name: 'Inter', stack: 'Inter, "Segoe UI", sans-serif' },
  { name: 'JetBrains Mono', stack: '"JetBrains Mono", Consolas, monospace' },
];

export function fontStack(family: string) {
  return FONT_PRESETS.find((f) => f.name === family)?.stack ?? `"${family}", "Segoe UI", Roboto, sans-serif`;
}

function trendColors(kind: TrendPalette, dark: boolean, onSurface: string, onSurfaceVariant: string, cfg: AppConfig['appearance']) {
  switch (kind) {
    case 'classic':
      return dark ? { up: '#4ADE80', down: '#F87171' } : { up: '#15803D', down: '#DC2626' };
    case 'pastel': {
      // Приглушённые M3-тона: зелёный и красный из HCT с умеренной хромой
      const tone = dark ? 80 : 40;
      return {
        up: hexFromArgb(TonalPalette.fromHueAndChroma(145, 42).tone(tone)),
        down: hexFromArgb(TonalPalette.fromHueAndChroma(25, 58).tone(tone)),
      };
    }
    case 'mono':
      return { up: onSurface, down: onSurfaceVariant };
    case 'custom':
      return { up: cfg.upColor, down: cfg.downColor };
  }
}

export function buildTokens(seedHex: string, dark: boolean, a: AppConfig['appearance']): M3Tokens {
  let argb: number;
  try {
    argb = argbFromHex(seedHex);
  } catch {
    argb = argbFromHex('#3F51B5');
  }
  const s = new SchemeTonalSpot(Hct.fromInt(argb), dark, 0);
  const g = (c: { getArgb: (s: SchemeTonalSpot) => number }) => hexFromArgb(c.getArgb(s));
  const onSurface = g(C.onSurface);
  const onSurfaceVariant = g(C.onSurfaceVariant);
  const trend = trendColors(a.trend, dark, onSurface, onSurfaceVariant, a);
  return {
    dark,
    primary: g(C.primary), onPrimary: g(C.onPrimary),
    primaryContainer: g(C.primaryContainer), onPrimaryContainer: g(C.onPrimaryContainer),
    secondaryContainer: g(C.secondaryContainer), onSecondaryContainer: g(C.onSecondaryContainer),
    tertiary: g(C.tertiary),
    surface: g(C.surface),
    surfaceContainerLowest: g(C.surfaceContainerLowest), surfaceContainerLow: g(C.surfaceContainerLow),
    surfaceContainer: g(C.surfaceContainer), surfaceContainerHigh: g(C.surfaceContainerHigh),
    surfaceContainerHighest: g(C.surfaceContainerHighest),
    onSurface, onSurfaceVariant,
    outline: g(C.outline), outlineVariant: g(C.outlineVariant),
    inverseSurface: g(C.inverseSurface), inverseOnSurface: g(C.inverseOnSurface),
    error: g(C.error),
    up: trend.up, down: trend.down,
    tones: [0, 10, 20, 30, 40, 50, 60, 70, 80, 90, 95, 99, 100].map((t) => hexFromArgb(s.primaryPalette.tone(t))),
  };
}

export function buildTheme(cfg: AppConfig, systemDark: boolean): Theme {
  const dark = cfg.appearance.mode === 'system' ? systemDark : cfg.appearance.mode === 'dark';
  const t = buildTokens(cfg.appearance.seed, dark, cfg.appearance);
  return createTheme({
    m3: t,
    palette: {
      mode: dark ? 'dark' : 'light',
      primary: { main: t.primary, contrastText: t.onPrimary },
      secondary: { main: t.tertiary },
      error: { main: t.error },
      success: { main: t.up },
      background: { default: t.surface, paper: t.surfaceContainerLow },
      text: { primary: t.onSurface, secondary: t.onSurfaceVariant },
      divider: t.outlineVariant,
    },
    // базовая единица 4 px: в sx borderRadius: 4 → 16 px (M3 «large»), 7 → 28 px («extra-large»)
    shape: { borderRadius: 4 },
    typography: {
      fontFamily: fontStack('Roboto'),
      button: { textTransform: 'none', fontWeight: 500, letterSpacing: 0.1 },
    },
    components: {
      MuiPaper: { styleOverrides: { root: { backgroundImage: 'none' } } },
      MuiButton: { styleOverrides: { root: { borderRadius: 20, paddingInline: 20 } } },
      MuiToggleButton: {
        styleOverrides: {
          root: {
            textTransform: 'none', borderColor: t.outline, color: t.onSurface, paddingInline: 14,
            '&.Mui-selected, &.Mui-selected:hover': { backgroundColor: t.secondaryContainer, color: t.onSecondaryContainer },
          },
        },
      },
      MuiToggleButtonGroup: {
        styleOverrides: {
          root: {
            borderRadius: 20,
            '& .MuiToggleButton-root:first-of-type': { borderTopLeftRadius: 20, borderBottomLeftRadius: 20 },
            '& .MuiToggleButton-root:last-of-type': { borderTopRightRadius: 20, borderBottomRightRadius: 20 },
          },
        },
      },
      MuiTab: { styleOverrides: { root: { textTransform: 'none', fontWeight: 500, minHeight: 56 } } },
      MuiTabs: { styleOverrides: { indicator: { height: 3, borderRadius: '3px 3px 0 0' } } },
      MuiChip: { styleOverrides: { root: { borderRadius: 8, fontWeight: 500 } } },
      MuiSlider: { styleOverrides: { thumb: { width: 18, height: 18 }, track: { height: 6 }, rail: { height: 6, opacity: 1, backgroundColor: t.secondaryContainer } } },
      // M3-переключатель: крупная дорожка и ползунок, меняющий размер
      MuiSwitch: {
        styleOverrides: {
          root: { width: 58, height: 38, padding: 6 },
          switchBase: {
            padding: 9,
            '&.Mui-checked': { transform: 'translateX(20px)', color: t.onPrimary },
            '&.Mui-checked + .MuiSwitch-track': { backgroundColor: t.primary, opacity: 1, border: 0 },
          },
          thumb: { width: 20, height: 20, boxShadow: 'none' },
          track: { borderRadius: 13, backgroundColor: t.surfaceContainerHighest, border: `2px solid ${t.outline}`, opacity: 1 },
        },
      },
      MuiOutlinedInput: { styleOverrides: { root: { borderRadius: 8 } } },
      MuiTooltip: { styleOverrides: { tooltip: { backgroundColor: t.inverseSurface, color: t.inverseOnSurface } } },
      MuiCard: { styleOverrides: { root: { borderRadius: 16, backgroundColor: t.surfaceContainerLow } } },
      MuiListSubheader: { styleOverrides: { root: { backgroundColor: 'transparent' } } },
    },
  });
}

export const hexToRgb = (hex: string) => {
  const n = parseInt(hex.replace('#', '').slice(0, 6), 16);
  return { r: (n >> 16) & 255, g: (n >> 8) & 255, b: n & 255 };
};

export { alpha };
