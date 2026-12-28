import React from 'react';
import { Composition } from 'remotion';
import { Trailer } from './Trailer';

export const RemotionRoot: React.FC = () => {
  return (
    <Composition
      id="RedemptionTrailer"
      component={Trailer}
      durationInFrames={1680}
      fps={60}
      width={1920}
      height={1080}
    />
  );
};
