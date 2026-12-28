import React from 'react';
import { interpolate, spring, useCurrentFrame, useVideoConfig } from 'remotion';

interface KineticLineProps {
  text: string;
  startFrame: number;
  fontSize?: number;
  color?: string;
  gradient?: string;
  weight?: number;
  letterSpacingFrom?: number;
  letterSpacingTo?: number;
  style?: React.CSSProperties;
}

export const KineticLine: React.FC<KineticLineProps> = ({
  text,
  startFrame,
  fontSize = 112,
  color = '#f6f8ff',
  gradient,
  weight = 800,
  letterSpacingFrom = 0.08,
  letterSpacingTo = -0.04,
  style,
}) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const local = frame - startFrame;
  const p = spring({
    frame: Math.max(0, local),
    fps,
    config: { damping: 14, stiffness: 190, mass: 0.72 },
  });

  const translateY = interpolate(p, [0, 1], [68, 0]);
  const opacity = interpolate(local, [0, 7], [0, 1], {
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
  });
  const scale = interpolate(p, [0, 1], [0.92, 1]);
  const tracking = interpolate(p, [0, 1], [letterSpacingFrom, letterSpacingTo]);
  const blur = interpolate(local, [0, 8], [10, 0], {
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
  });

  return (
    <div style={{ overflow: 'hidden', padding: '6px 14px' }}>
      <div
        style={{
          fontFamily: '"Segoe UI Variable Display", "Segoe UI", system-ui, sans-serif',
          fontSize,
          fontWeight: weight,
          lineHeight: 1.02,
          letterSpacing: `${tracking}em`,
          transform: `translateY(${translateY}px) scale(${scale})`,
          opacity,
          filter: blur > 0.2 ? `blur(${blur}px)` : undefined,
          textAlign: 'center',
          ...(gradient
            ? {
                backgroundImage: gradient,
                WebkitBackgroundClip: 'text',
                WebkitTextFillColor: 'transparent',
                color: 'transparent',
              }
            : { color }),
          ...style,
        }}
      >
        {text}
      </div>
    </div>
  );
};

export const GlassPill: React.FC<{
  label: string;
  startFrame: number;
  accent?: string;
}> = ({ label, startFrame, accent = '#57c7ff' }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const local = Math.max(0, frame - startFrame);
  const p = spring({
    frame: local,
    fps,
    config: { damping: 16, stiffness: 180, mass: 0.65 },
  });
  const opacity = interpolate(frame - startFrame, [0, 8], [0, 1], {
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
  });

  return (
    <div
      style={{
        display: 'inline-flex',
        alignItems: 'center',
        gap: 10,
        padding: '12px 22px',
        borderRadius: 999,
        background: 'rgba(18, 25, 42, 0.72)',
        border: `1px solid ${accent}66`,
        boxShadow: `0 12px 32px rgba(0,0,0,0.42), inset 0 1px 0 rgba(255,255,255,0.22)`,
        color: '#f5f7ff',
        fontFamily: '"Segoe UI Variable", "Segoe UI", system-ui, sans-serif',
        fontSize: 24,
        fontWeight: 650,
        letterSpacing: '-0.01em',
        opacity,
        transform: `translateY(${interpolate(p, [0, 1], [24, 0])}px) scale(${interpolate(p, [0, 1], [0.92, 1])})`,
      }}
    >
      <span
        style={{
          width: 9,
          height: 9,
          borderRadius: '50%',
          background: accent,
          boxShadow: `0 0 12px ${accent}`,
        }}
      />
      {label}
    </div>
  );
};
