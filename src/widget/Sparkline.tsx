import { useId } from 'react';

interface Props {
  values?: number[];
  width?: number;
  height?: number;
  color: string;
  strokeWidth?: number;
  fill?: boolean;
  /** Цена закрытия предыдущего дня — пунктир. */
  baseline?: number;
  shadow?: string;
}

/** Тонкая SVG-линия тренда. Без библиотек: ~90 точек — одна <path>. */
export function Sparkline({ values, width = 64, height = 22, color, strokeWidth = 1.5, fill = true, baseline, shadow }: Props) {
  const gid = useId().replace(/:/g, '');
  if (!values || values.length < 2) {
    return <svg width={width} height={height} aria-hidden />;
  }
  const withBase = baseline !== undefined && Number.isFinite(baseline);
  let min = Math.min(...values);
  let max = Math.max(...values);
  if (withBase) {
    // Пунктир показываем, только если он не сплющит саму линию
    const span0 = max - min || Math.abs(max) * 0.001 || 1;
    if (baseline! > min - span0 && baseline! < max + span0) {
      min = Math.min(min, baseline!);
      max = Math.max(max, baseline!);
    }
  }
  const span = max - min || 1;
  const pad = strokeWidth;
  const x = (i: number) => (i / (values.length - 1)) * width;
  const y = (v: number) => pad + (1 - (v - min) / span) * (height - pad * 2);
  const d = values.map((v, i) => `${i ? 'L' : 'M'}${x(i).toFixed(1)},${y(v).toFixed(1)}`).join('');
  const baseY = withBase ? y(baseline!) : undefined;

  return (
    <svg width={width} height={height} viewBox={`0 0 ${width} ${height}`} aria-hidden
      style={{ display: 'block', overflow: 'visible', filter: shadow }}>
      {fill && (
        <>
          <defs>
            <linearGradient id={gid} x1="0" y1="0" x2="0" y2="1">
              <stop offset="0%" stopColor={color} stopOpacity={0.28} />
              <stop offset="100%" stopColor={color} stopOpacity={0} />
            </linearGradient>
          </defs>
          <path d={`${d}L${width},${height}L0,${height}Z`} fill={`url(#${gid})`} />
        </>
      )}
      {baseY !== undefined && baseY >= 0 && baseY <= height && (
        <line x1={0} x2={width} y1={baseY} y2={baseY} stroke={color} strokeOpacity={0.45}
          strokeWidth={1} strokeDasharray="2 3" />
      )}
      <path d={d} fill="none" stroke={color} strokeWidth={strokeWidth} strokeLinejoin="round" strokeLinecap="round" />
      <circle cx={x(values.length - 1)} cy={y(values[values.length - 1])} r={strokeWidth + 0.6} fill={color} />
    </svg>
  );
}
