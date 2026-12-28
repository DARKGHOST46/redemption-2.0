import React from 'react';
import {
  AbsoluteFill,
  Audio,
  Easing,
  Img,
  Sequence,
  interpolate,
  spring,
  staticFile,
  useCurrentFrame,
  useVideoConfig,
} from 'remotion';
import { GlassBackdrop } from './components/GlassBackdrop';
import { GlassPill, KineticLine } from './components/KineticText';

const FONT = '"Segoe UI Variable Display", "Segoe UI", system-ui, sans-serif';

const SceneFade: React.FC<{ duration: number; children: React.ReactNode }> = ({
  duration,
  children,
}) => {
  const frame = useCurrentFrame();
  const fadeOut = interpolate(frame, [duration - 14, duration], [1, 0], {
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
  });
  return <AbsoluteFill style={{ opacity: fadeOut }}>{children}</AbsoluteFill>;
};

const SpecularSweep: React.FC<{ startFrame: number; duration?: number }> = ({
  startFrame,
  duration = 44,
}) => {
  const frame = useCurrentFrame();
  const local = frame - startFrame;
  if (local < 0 || local > duration) return null;
  const x = interpolate(local, [0, duration], [-45, 135], {
    easing: Easing.bezier(0.22, 1, 0.36, 1),
  });
  return (
    <div
      style={{
        position: 'absolute',
        inset: 0,
        pointerEvents: 'none',
        overflow: 'hidden',
      }}
    >
      <div
        style={{
          position: 'absolute',
          top: '-20%',
          bottom: '-20%',
          left: `${x}%`,
          width: '28%',
          transform: 'skewX(-22deg)',
          background:
            'linear-gradient(90deg, rgba(255,255,255,0) 0%, rgba(255,255,255,0.20) 50%, rgba(255,255,255,0) 100%)',
        }}
      />
    </div>
  );
};

const PingRing: React.FC<{
  x: number | string;
  y: number | string;
  size: number;
  color: string;
  startFrame: number;
  duration?: number;
}> = ({ x, y, size, color, startFrame, duration = 36 }) => {
  const frame = useCurrentFrame();
  const local = frame - startFrame;
  if (local < 0 || local > duration) return null;
  const p = interpolate(local, [0, duration], [0, 1], {
    easing: Easing.out(Easing.cubic),
  });
  const scale = interpolate(p, [0, 1], [0.55, 2.2]);
  const opacity = interpolate(p, [0, 0.25, 1], [0.95, 0.72, 0]);
  return (
    <div
      style={{
        position: 'absolute',
        left: x,
        top: y,
        width: size,
        height: size,
        borderRadius: '50%',
        border: `3px solid ${color}`,
        boxShadow: `0 0 28px ${color}, inset 0 0 18px ${color}66`,
        opacity,
        pointerEvents: 'none',
        transform: `translate(-50%, -50%) scale(${scale})`,
      }}
    />
  );
};

// Scene 1: Title Ignition (0..180, 3.0s)
const SceneTitle: React.FC = () => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();

  const phase1Opacity = interpolate(frame, [88, 104], [1, 0], {
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
  });
  const logoSpring = spring({
    frame: Math.max(0, frame - 98),
    fps,
    config: { damping: 12, stiffness: 150, mass: 0.8 },
  });
  const logoScale = interpolate(logoSpring, [0, 1], [0.45, 1]);
  const logoOpacity = interpolate(frame, [98, 112], [0, 1], {
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
  });

  return (
    <SceneFade duration={180}>
      <GlassBackdrop accent="ember" />
      {/* Kinetic punch lines */}
      <AbsoluteFill
        style={{
          justifyContent: 'center',
          alignItems: 'center',
          opacity: phase1Opacity,
        }}
      >
        <KineticLine text="WINDOWS 11." startFrame={8} fontSize={122} />
        <KineticLine
          text="REFORGED"
          startFrame={26}
          fontSize={148}
          gradient="linear-gradient(135deg, #ffe37a 0%, #ff7a1f 55%, #ff2e4c 100%)"
        />
        <KineticLine text="IN SAFE RUST." startFrame={44} fontSize={98} color="#9cd9ff" />
      </AbsoluteFill>

      {/* Fire-with-X logo reveal */}
      <AbsoluteFill
        style={{
          justifyContent: 'center',
          alignItems: 'center',
          opacity: logoOpacity,
        }}
      >
        <PingRing x="50%" y="42%" size={210} color="#ff7a1f" startFrame={106} duration={40} />
        <PingRing x="50%" y="42%" size={210} color="#ffd45c" startFrame={116} duration={42} />
        <div
          style={{
            display: 'flex',
            flexDirection: 'column',
            alignItems: 'center',
            gap: 24,
            transform: `scale(${logoScale})`,
          }}
        >
          <Img
            src={staticFile('redemption-logo.svg')}
            style={{
              width: 190,
              height: 190,
              filter: 'drop-shadow(0 28px 64px rgba(255, 107, 26, 0.55))',
            }}
          />
          <KineticLine
            text="REDEMPTION 2.0"
            startFrame={106}
            fontSize={114}
            gradient="linear-gradient(135deg, #ffffff 0%, #ffe6c4 52%, #7fd4ff 100%)"
          />
          <div style={{ display: 'flex', gap: 14, alignItems: 'center' }}>
            <span
              style={{
                padding: '7px 18px',
                borderRadius: 999,
                fontFamily: FONT,
                fontSize: 22,
                fontWeight: 800,
                letterSpacing: '0.1em',
                color: '#1b1002',
                background: 'linear-gradient(135deg, #ffe066, #ff8f1f)',
                boxShadow: '0 0 28px rgba(255,160,40,0.48)',
              }}
            >
              BETA
            </span>
            <span
              style={{
                fontFamily: FONT,
                fontSize: 26,
                fontWeight: 500,
                color: '#c7d2eb',
              }}
            >
              Liquid-Glass Desktop Shell · Local Qwen3 AI
            </span>
          </div>
        </div>
      </AbsoluteFill>
    </SceneFade>
  );
};

// Scene 2: 8-Stage Thick Liquid Glass (180..390, 3.5s)
const SceneGlass: React.FC = () => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const enter = spring({
    frame,
    fps,
    config: { damping: 16, stiffness: 130, mass: 0.9 },
  });
  const y = interpolate(enter, [0, 1], [110, 0]);
  const scale = interpolate(frame, [0, 210], [0.95, 1.03]);

  return (
    <SceneFade duration={210}>
      <GlassBackdrop accent="cyan" />
      <AbsoluteFill style={{ alignItems: 'center', paddingTop: 58 }}>
        <KineticLine
          text="THICK LIQUID GLASS."
          startFrame={4}
          fontSize={88}
          gradient="linear-gradient(135deg, #ffffff 0%, #99dcff 100%)"
        />
        <div style={{ display: 'flex', gap: 14, marginTop: 18 }}>
          <GlassPill label="DirectComposition · ~10 ms" startFrame={22} accent="#57c7ff" />
          <GlassPill label="G2 Squircle Math" startFrame={42} accent="#ffd45c" />
          <GlassPill label="HostBackdrop Blur(24)" startFrame={62} accent="#ff6b1a" />
          <GlassPill label="0 Unsafe in UI" startFrame={82} accent="#3bd286" />
        </div>
      </AbsoluteFill>

      <AbsoluteFill
        style={{
          justifyContent: 'flex-end',
          alignItems: 'center',
          transform: `translateY(${y}px) scale(${scale})`,
          paddingBottom: 0,
        }}
      >
        <div style={{ position: 'relative', width: 1920, height: 1080 }}>
          <Img
            src={staticFile('ui/preview-tray.png')}
            style={{ width: 1920, height: 1080, objectFit: 'contain' }}
          />
          <SpecularSweep startFrame={48} duration={56} />
        </div>
      </AbsoluteFill>
    </SceneFade>
  );
};

// Scene 3: MoState™ Dynamic Island (390..660, 4.5s)
const SceneMoState: React.FC = () => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const drop = spring({
    frame: Math.max(0, frame - 8),
    fps,
    config: { damping: 14, stiffness: 150, mass: 0.8 },
  });
  const y = interpolate(drop, [0, 1], [-180, 0]);
  const cursorOpacity = interpolate(frame, [95, 108, 225, 240], [0, 1, 1, 0], {
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
  });
  const cursorX = interpolate(frame, [100, 138, 175, 210], [820, 882, 995, 995], {
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
    easing: Easing.bezier(0.22, 1, 0.36, 1),
  });
  const cursorY = interpolate(frame, [100, 138, 175, 210], [420, 290, 290, 290], {
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
    easing: Easing.bezier(0.22, 1, 0.36, 1),
  });
  const clickPulse =
    (frame >= 134 && frame <= 146) || (frame >= 179 && frame <= 191) ? 0.72 : 1;

  return (
    <SceneFade duration={270}>
      <GlassBackdrop accent="crimson" />
      <AbsoluteFill
        style={{
          justifyContent: 'flex-start',
          alignItems: 'center',
          transform: `translateY(${y}px)`,
        }}
      >
        <div style={{ position: 'relative', width: 1920, height: 1080 }}>
          <Img
            src={staticFile('ui/preview-mostate.png')}
            style={{ width: 1920, height: 1080, objectFit: 'contain' }}
          />
          <SpecularSweep startFrame={44} duration={50} />
          <PingRing x={960} y={32} size={110} color="#ff5a36" startFrame={22} duration={36} />
          <PingRing x={882} y={290} size={74} color="#ff4655" startFrame={135} duration={32} />
          <PingRing x={995} y={290} size={74} color="#57c7ff" startFrame={180} duration={32} />
          {/* Animated cursor hovering Pause / Next controls */}
          <div
            style={{
              position: 'absolute',
              left: cursorX,
              top: cursorY,
              width: 34,
              height: 34,
              borderRadius: '50%',
              background: 'rgba(255,255,255,0.25)',
              border: '2px solid rgba(255,255,255,0.9)',
              boxShadow: '0 0 24px rgba(255,70,85,0.7)',
              opacity: cursorOpacity,
              transform: `translate(-50%, -50%) scale(${clickPulse})`,
            }}
          />
        </div>
      </AbsoluteFill>

      <AbsoluteFill
        style={{
          justifyContent: 'center',
          alignItems: 'center',
          paddingTop: 280,
          pointerEvents: 'none',
        }}
      >
        <KineticLine
          text="MEET MoState™"
          startFrame={10}
          fontSize={106}
          gradient="linear-gradient(135deg, #ffffff 0%, #ffb3b8 50%, #ff6b1a 100%)"
        />
        <div style={{ display: 'flex', gap: 14, marginTop: 20 }}>
          <GlassPill label="YouTube & Spotify SMTC" startFrame={30} accent="#ff3b4c" />
          <GlassPill label="Smart Auto-Hide" startFrame={48} accent="#57c7ff" />
          <GlassPill label="Synthesized Whoosh SFX" startFrame={66} accent="#ffd45c" />
        </div>
      </AbsoluteFill>
    </SceneFade>
  );
};

// Scene 4: Auto-Hide 44×44 Orb (660..840, 3.0s)
const SceneOrb: React.FC = () => {
  const frame = useCurrentFrame();
  const ringPulse = interpolate(Math.sin((frame - 45) / 8), [-1, 1], [1, 1.38]);
  const ringOpacity = interpolate(frame, [40, 56], [0, 0.9], {
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
  });

  return (
    <SceneFade duration={180}>
      <GlassBackdrop accent="ember" />
      <AbsoluteFill>
        <Img
          src={staticFile('ui/preview-orb.png')}
          style={{ width: 1920, height: 1080, objectFit: 'contain' }}
        />
        {/* Double concentric sonar ping rings around the right-edge 44px orb */}
        <PingRing x={1888} y={540} size={64} color="#ff7a1f" startFrame={48} duration={40} />
        <PingRing x={1888} y={540} size={64} color="#ffd45c" startFrame={81} duration={40} />
        <div
          style={{
            position: 'absolute',
            right: 10,
            top: 540,
            width: 82,
            height: 82,
            borderRadius: '50%',
            border: '3px solid #ff8b33',
            boxShadow: '0 0 36px rgba(255,123,36,0.85)',
            transform: `translate(10px, -50%) scale(${ringPulse})`,
            opacity: ringOpacity,
          }}
        />
      </AbsoluteFill>

      <AbsoluteFill
        style={{
          justifyContent: 'center',
          alignItems: 'center',
          paddingRight: 120,
        }}
      >
        <KineticLine text="ZERO CLUTTER." startFrame={6} fontSize={114} />
        <KineticLine
          text="ONE 44px ORB."
          startFrame={26}
          fontSize={122}
          gradient="linear-gradient(135deg, #ffe270 0%, #ff6b1a 100%)"
        />
        <div style={{ marginTop: 22 }}>
          <GlassPill
            label="Hides bar & MoState™ when apps are open"
            startFrame={46}
            accent="#ff8b33"
          />
        </div>
      </AbsoluteFill>
    </SceneFade>
  );
};

// Scene 5: Guarded Qwen3-1.7B Help Bot (840..1110, 4.5s)
const SceneQwen: React.FC = () => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const slide = spring({
    frame,
    fps,
    config: { damping: 16, stiffness: 135, mass: 0.9 },
  });
  const x = interpolate(slide, [0, 1], [-120, 0]);

  return (
    <SceneFade duration={270}>
      <GlassBackdrop accent="ember" />
      <AbsoluteFill
        style={{
          flexDirection: 'row',
          alignItems: 'center',
          padding: '0 64px',
          gap: 36,
        }}
      >
        <div
          style={{
            position: 'relative',
            flex: '0 0 1080px',
            height: 760,
            borderRadius: 28,
            overflow: 'hidden',
            border: '1px solid rgba(255,255,255,0.16)',
            boxShadow: '0 38px 90px rgba(0,0,0,0.58)',
            background: 'rgba(9,13,24,0.4)',
            transform: `translateX(${x}px)`,
          }}
        >
          <Img
            src={staticFile('ui/preview-qwen-chat.png')}
            style={{
              width: 1920,
              height: 1080,
              maxWidth: 'none',
              transform: 'translate(-12px, -310px) scale(0.96)',
              transformOrigin: 'top left',
            }}
          />
          <SpecularSweep startFrame={90} duration={54} />
          <PingRing x={220} y={560} size={96} color="#ffd45c" startFrame={147} duration={38} />
        </div>

        <div
          style={{
            flex: 1,
            display: 'flex',
            flexDirection: 'column',
            alignItems: 'flex-start',
            gap: 18,
          }}
        >
          <KineticLine
            text="OFFLINE AI."
            startFrame={10}
            fontSize={86}
            style={{ textAlign: 'left' }}
          />
          <KineticLine
            text="LOCKED DOWN."
            startFrame={26}
            fontSize={86}
            gradient="linear-gradient(135deg, #ffd45c 0%, #ff6b1a 100%)"
            style={{ textAlign: 'left' }}
          />
          <div style={{ display: 'flex', flexDirection: 'column', gap: 12, marginTop: 14 }}>
            <GlassPill label="Qwen3-1.7B · 127.0.0.1 Loopback" startFrame={46} accent="#57c7ff" />
            <GlassPill label="NO PHOTOS · NO VIDEOS" startFrame={66} accent="#ff4655" />
            <GlassPill label="NO SYSTEM FILES · NO SHELLS" startFrame={84} accent="#ff4655" />
            <GlassPill label="1-Click Approve · 0 MB Idle RAM" startFrame={102} accent="#3bd286" />
          </div>
        </div>
      </AbsoluteFill>
    </SceneFade>
  );
};

// Scene 6: System Intelligence Center (1110..1320, 3.5s)
const SceneIntel: React.FC = () => {
  const frame = useCurrentFrame();
  const scale = interpolate(frame, [0, 210], [0.95, 1.02]);

  return (
    <SceneFade duration={210}>
      <GlassBackdrop accent="cyan" />
      <AbsoluteFill style={{ alignItems: 'center', paddingTop: 48 }}>
        <KineticLine text="WATCHES ALWAYS." startFrame={4} fontSize={88} />
        <KineticLine
          text="EVEN WITHOUT AI."
          startFrame={20}
          fontSize={72}
          gradient="linear-gradient(135deg, #57c7ff 0%, #3bd286 100%)"
        />
        <div style={{ display: 'flex', gap: 14, marginTop: 18 }}>
          <GlassPill label="Impact Scoring (0–100)" startFrame={34} accent="#ffd45c" />
          <GlassPill label="Memory Leak Watch" startFrame={48} accent="#ff4655" />
          <GlassPill label="512 KiB Rotating Alert Journal" startFrame={62} accent="#57c7ff" />
        </div>
      </AbsoluteFill>
      <AbsoluteFill
        style={{
          justifyContent: 'flex-end',
          alignItems: 'center',
          paddingBottom: 0,
          transform: `scale(${scale})`,
        }}
      >
        <div style={{ position: 'relative', width: 1920, height: 1080 }}>
          <Img
            src={staticFile('ui/preview-intelligence.png')}
            style={{ width: 1920, height: 1080, objectFit: 'contain' }}
          />
          <SpecularSweep startFrame={60} duration={54} />
          <PingRing x={1010} y={715} size={92} color="#ff4655" startFrame={78} duration={40} />
        </div>
      </AbsoluteFill>
    </SceneFade>
  );
};

// Scene 7: Explorer + Inline Wi-Fi (1320..1500, 3.0s)
const SceneTools: React.FC = () => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const p = spring({
    frame,
    fps,
    config: { damping: 15, stiffness: 140, mass: 0.85 },
  });
  const leftX = interpolate(p, [0, 1], [-140, 0]);
  const rightX = interpolate(p, [0, 1], [140, 0]);

  return (
    <SceneFade duration={180}>
      <GlassBackdrop accent="emerald" />
      <AbsoluteFill style={{ alignItems: 'center', paddingTop: 62 }}>
        <KineticLine
          text="EVERY TOOL. ONE SHELL."
          startFrame={4}
          fontSize={92}
          gradient="linear-gradient(135deg, #ffffff 0%, #86f0be 100%)"
        />
      </AbsoluteFill>
      <AbsoluteFill
        style={{
          flexDirection: 'row',
          justifyContent: 'center',
          alignItems: 'center',
          gap: 38,
          paddingTop: 140,
        }}
      >
        <div
          style={{
            position: 'relative',
            width: 860,
            height: 580,
            borderRadius: 26,
            overflow: 'hidden',
            border: '1px solid rgba(255,255,255,0.20)',
            boxShadow: '0 32px 72px rgba(0,0,0,0.52)',
            background: 'rgba(10,16,30,0.58)',
            transform: `translateX(${leftX}px) rotate(-1.5deg)`,
          }}
        >
          <Img
            src={staticFile('ui/preview-explorer.png')}
            style={{
              width: 1920,
              height: 1080,
              maxWidth: 'none',
              transform: 'translate(-180px, -480px) scale(1.06)',
              transformOrigin: 'top left',
            }}
          />
        </div>
        <div
          style={{
            position: 'relative',
            width: 720,
            height: 580,
            borderRadius: 26,
            overflow: 'hidden',
            border: '1px solid rgba(255,255,255,0.20)',
            boxShadow: '0 32px 72px rgba(0,0,0,0.52)',
            background: 'rgba(10,16,30,0.58)',
            transform: `translateX(${rightX}px) rotate(1.5deg)`,
          }}
        >
          <Img
            src={staticFile('ui/preview-wifi.png')}
            style={{
              width: 1920,
              height: 1080,
              maxWidth: 'none',
              transform: 'translate(-1125px, -468px) scale(1.04)',
              transformOrigin: 'top left',
            }}
          />
        </div>
      </AbsoluteFill>
      <AbsoluteFill
        style={{
          justifyContent: 'flex-end',
          alignItems: 'center',
          paddingBottom: 56,
        }}
      >
        <div style={{ display: 'flex', gap: 14 }}>
          <GlassPill label="This PC Drive Cards" startFrame={26} accent="#3bd286" />
          <GlassPill label="Inline Wi-Fi & Bluetooth Flyouts" startFrame={42} accent="#57c7ff" />
        </div>
      </AbsoluteFill>
    </SceneFade>
  );
};

// Scene 8: Finale & CTA (1500..1680, 3.0s)
const SceneFinale: React.FC = () => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const logoSpring = spring({
    frame: Math.max(0, frame - 8),
    fps,
    config: { damping: 14, stiffness: 145, mass: 0.85 },
  });

  return (
    <AbsoluteFill>
      <GlassBackdrop accent="ember" />
      <AbsoluteFill
        style={{
          justifyContent: 'center',
          alignItems: 'center',
          gap: 24,
        }}
      >
        <Img
          src={staticFile('redemption-logo.svg')}
          style={{
            width: 156,
            height: 156,
            transform: `scale(${interpolate(logoSpring, [0, 1], [0.6, 1])})`,
            filter: 'drop-shadow(0 26px 56px rgba(255,107,26,0.52))',
          }}
        />
        <KineticLine
          text="REDEMPTION 2.0"
          startFrame={10}
          fontSize={118}
          gradient="linear-gradient(135deg, #ffffff 0%, #ffe6c4 52%, #80d4ff 100%)"
        />
        <div style={{ display: 'flex', gap: 14, flexWrap: 'wrap', justifyContent: 'center' }}>
          <GlassPill label="~1.9 MiB Portable" startFrame={22} accent="#ffd45c" />
          <GlassPill label="10 Rust Crates" startFrame={32} accent="#ff6b1a" />
          <GlassPill label="75 Tests Passing" startFrame={42} accent="#3bd286" />
          <GlassPill label="Defender Safe" startFrame={52} accent="#57c7ff" />
        </div>
        <div
          style={{
            marginTop: 18,
            padding: '14px 30px',
            borderRadius: 999,
            background: 'linear-gradient(135deg, #ffe066, #ff6b1a)',
            color: '#1a0e03',
            fontFamily: FONT,
            fontSize: 28,
            fontWeight: 800,
            letterSpacing: '-0.015em',
            boxShadow: '0 16px 40px rgba(255,107,26,0.40)',
            opacity: interpolate(frame, [40, 62], [0, 1], {
              extrapolateLeft: 'clamp',
              extrapolateRight: 'clamp',
            }),
          }}
        >
          github.com/DARKGHOST46/redemption-2.0
        </div>
      </AbsoluteFill>
    </AbsoluteFill>
  );
};

export const Trailer: React.FC = () => {
  return (
    <AbsoluteFill style={{ backgroundColor: '#060911' }}>
      <Audio src={staticFile('soundtrack.wav')} volume={0.95} />
      <Sequence from={0} durationInFrames={180}>
        <SceneTitle />
      </Sequence>
      <Sequence from={180} durationInFrames={210}>
        <SceneGlass />
      </Sequence>
      <Sequence from={390} durationInFrames={270}>
        <SceneMoState />
      </Sequence>
      <Sequence from={660} durationInFrames={180}>
        <SceneOrb />
      </Sequence>
      <Sequence from={840} durationInFrames={270}>
        <SceneQwen />
      </Sequence>
      <Sequence from={1110} durationInFrames={210}>
        <SceneIntel />
      </Sequence>
      <Sequence from={1320} durationInFrames={180}>
        <SceneTools />
      </Sequence>
      <Sequence from={1500} durationInFrames={180}>
        <SceneFinale />
      </Sequence>
    </AbsoluteFill>
  );
};
