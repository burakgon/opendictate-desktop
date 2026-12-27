// How things move: like something with weight, and never longer than it takes to look there.

export const quick = { type: "spring", stiffness: 620, damping: 46 } as const;
export const soft = { type: "spring", stiffness: 320, damping: 34 } as const;
export const rise = (i = 0) =>
  ({
    initial: { opacity: 0, y: 10, filter: "blur(3px)" },
    animate: { opacity: 1, y: 0, filter: "blur(0px)" },
    transition: { type: "spring", stiffness: 340, damping: 34, delay: i * 0.03, opacity: { duration: 0.2, ease: "easeOut", delay: i * 0.03 } },
  }) as const;
/** The first thing on a page. It is there at once, so that going through a list never flickers. */
export const lands = { ...rise(0), initial: { opacity: 0.4, y: 6, filter: "blur(2px)" } } as const;
export const fade = {
  initial: { opacity: 0, filter: "blur(6px)" },
  animate: { opacity: 1, filter: "blur(0px)" },
  exit: { opacity: 0, filter: "blur(6px)", transition: { duration: 0.12 } },
  transition: { duration: 0.26 },
} as const;
