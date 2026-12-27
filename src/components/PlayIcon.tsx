import { motion } from "motion/react";

/** A triangle that becomes two bars. */
export function PlayIcon({ playing, size = 16 }: { playing: boolean; size?: number }) {
  const move = { initial: false as const, transition: { duration: 0.2, ease: [0.3, 0, 0.1, 1] as const }, stroke: "currentColor", strokeWidth: 1, strokeLinejoin: "round" as const };
  return (
    <svg width={size} height={size} viewBox="0 0 16 16" fill="currentColor" aria-hidden="true">
      <motion.path {...move} animate={{ d: playing ? "M4 3.2 L6.6 3.2 L6.6 12.8 L4 12.8 Z" : "M4.6 2.9 L8.8 5.45 L8.8 10.55 L4.6 13.1 Z" }} />
      <motion.path {...move} animate={{ d: playing ? "M9.4 3.2 L12 3.2 L12 12.8 L9.4 12.8 Z" : "M8.7 5.4 L13 8 L13 8 L8.7 10.6 Z" }} />
    </svg>
  );
}
