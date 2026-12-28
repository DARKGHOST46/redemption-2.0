import React from 'react';
import { AbsoluteFill, interpolate, useCurrentFrame } from 'remotion';

export const GlassBackdrop: React.FC<{ accent?: 'ember' | 'cyan' | 'crimson' | 'emerald' }> = ({
  accent = 'ember',
}) => {
  const frame = useCurrentFrame();
  const driftA = Math.sin(frame / 95) * 42;
  const driftB = Math.cos(frame / 110) * 48;
  const driftC = Math.sin(frame / 140) * 34;

  const orb1 =
    accent === 'cyan'
      ? 'rgba(87, 199, 255, 0.34)'
      : accent === 'crimson'
        ? 'rgba(224, 41, 62, 0.34)'
        : accent === 'emerald'
          ? 'rgba(59, 210, 134, 0.28)'
          : 'rgba(255, 107, 26, 0.34)';

  const orb2 =
    accent === 'cyan'
      ? 'rgba(255, 107, 26, 0.24)'
      : 'rgba(62, 178, 255, 0.30)';

  const gridOpacity = interpolate(Math.sin(frame / 120), [-1, 1], [0.035, 0.065]);

  return (
    <AbsoluteFill
      style={{
        background: 'linear-gradient(155deg, #060911 0%, #0b1120 48%, #070a14 100%)',
        overflow: 'hidden',
      }}
    >
      {/* Parallax liquid aurora orbs */}
      <div
        style={{
          position: 'absolute',
          left: -180 + driftA,
          top: -200 + driftB * 0.5,
          width: 1120,
          height: 920,
          borderRadius: '50%',
          background: `radial-gradient(circle, ${orb1} 0%, rgba(255,107,26,0) 68%)`,
          filter: 'blur(40px)',
        }}
      />
      <div
        style={{
          position: 'absolute',
          right: -180 - driftB,
          top: -120 + driftA * 0.6,
          width: 1180,
          height: 960,
          borderRadius: '50%',
          background: `radial-gradient(circle, ${orb2} 0%, rgba(62,178,255,0) 68%)`,
          filter: 'blur(44px)',
        }}
      />
      <div
        style={{
          position: 'absolute',
          left: 360 + driftC,
          bottom: -260 - driftA * 0.4,
          width: 1100,
          height: 760,
          borderRadius: '50%',
          background:
            'radial-gradient(circle, rgba(224, 41, 62, 0.24) 0%, rgba(224,41,62,0) 68%)',
          filter: 'blur(48px)',
        }}
      />
      {/* Subtle architectural perspective grid */}
      <div
        style={{
          position: 'absolute',
          inset: 0,
          backgroundImage:
            'linear-gradient(rgba(255,255,255,0.45) 1px, transparent 1px), linear-gradient(90deg, rgba(255,255,255,0.45) 1px, transparent 1px)',
          backgroundSize: '88px 88px',
          opacity: gridOpacity,
          maskImage: 'radial-gradient(ellipse 75% 75% at 50% 50%, black 15%, transparent 100%)',
          WebkitMaskImage:
            'radial-gradient(ellipse 75% 75% at 50% 50%, black 15%, transparent 100%)',
        }}
      />
      {/* Deep cinematic edge vignette */}
      <div
        style={{
          position: 'absolute',
          inset: 0,
          background:
            'radial-gradient(ellipse 80% 78% at 50% 50%, transparent 45%, rgba(2,4,9,0.72) 100%)',
        }}
      />
    </AbsoluteFill>
  );
};
