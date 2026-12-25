// The few pictures the app uses, on a grid of 18 px.

import type { ReactNode } from "react";

function Line({ children, size = 18 }: { children: ReactNode; size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 18 18" fill="none" stroke="currentColor" strokeWidth="1.55" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      {children}
    </svg>
  );
}

function Solid({ children, size = 18 }: { children: ReactNode; size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 18 18" fill="currentColor" aria-hidden="true">
      {children}
    </svg>
  );
}

export const Play = () => (
  <Solid>
    <path d="M5.2 3.6v10.8c0 .9 1 1.4 1.7.9l7.7-5.3a1.2 1.2 0 0 0 0-2L6.9 2.7c-.7-.5-1.7 0-1.7.9Z" />
  </Solid>
);
export const Pause = () => (
  <Solid>
    <rect x="4" y="3" width="3.6" height="12" rx="1.3" />
    <rect x="10.4" y="3" width="3.6" height="12" rx="1.3" />
  </Solid>
);
export const Copy = () => (
  <Line>
    <rect x="6.2" y="6.2" width="8.6" height="8.6" rx="2.2" />
    <path d="M11.8 6V5a1.9 1.9 0 0 0-1.9-1.9H5.1A1.9 1.9 0 0 0 3.2 5v4.8a1.9 1.9 0 0 0 1.9 1.9H6" />
  </Line>
);
export const More = () => (
  <Solid>
    <circle cx="4" cy="9" r="1.45" />
    <circle cx="9" cy="9" r="1.45" />
    <circle cx="14" cy="9" r="1.45" />
  </Solid>
);
export const Gear = () => (
  <Line>
    <path d="M3 5.2h5.2M12.6 5.2H15M3 12.8h2.4M9.8 12.8H15" />
    <circle cx="10.4" cy="5.2" r="2.1" />
    <circle cx="7.6" cy="12.8" r="2.1" />
  </Line>
);
export const Search = () => (
  <Line size={16}>
    <circle cx="8" cy="8" r="4.6" />
    <path d="m11.5 11.5 3.2 3.2" />
  </Line>
);
export const Mic = () => (
  <Line>
    <rect x="6.6" y="2.4" width="4.8" height="8" rx="2.4" />
    <path d="M3.9 8.4a5.1 5.1 0 0 0 10.2 0M9 13.5v2.2" />
  </Line>
);
export const MicOff = () => (
  <Line>
    <path d="M6.6 6.6V8a2.4 2.4 0 0 0 4 1.8M11.4 8V4.8a2.4 2.4 0 0 0-4.6-.9M3.9 8.4a5.1 5.1 0 0 0 8.4 3.9M14.1 8.4c0 .5-.1 1-.2 1.4M9 13.5v2.2M3 3l12 12" />
  </Line>
);
export const Down = () => (
  <Line size={14}>
    <path d="m5.4 7.4 3.6 3.6 3.6-3.6" />
  </Line>
);
export const Back = () => (
  <Line>
    <path d="M10.8 4.2 6 9l4.8 4.8" />
  </Line>
);
export const Up = () => (
  <Line size={16}>
    <path d="M9 14.4V3.8M4.6 8.2 9 3.8l4.4 4.4" />
  </Line>
);
export const Close = () => (
  <Line size={14}>
    <path d="m5 5 8 8M13 5l-8 8" />
  </Line>
);
export const Tick = ({ size = 10 }: { size?: number }) => (
  <svg width={size} height={size} viewBox="0 0 10 10" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
    <path d="m2 5.3 2.1 2.1L8 3" />
  </svg>
);

/** The text cursor, which stands for dictations everywhere. */
export const Beam = () => (
  <svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="var(--rec)" strokeWidth="2" strokeLinecap="round" aria-hidden="true">
    <path d="M5.4 2.2h5.2M8 2.2v11.6M5.4 13.8h5.2" />
  </svg>
);

/** The logo: three bars, and the cursor they run into. */
export const Logo = ({ size = 16 }: { size?: number }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" aria-hidden="true">
    <g fill="currentColor">
      <rect x="0.6" y="5.4" width="2.2" height="5.2" rx="1.1" />
      <rect x="4" y="3" width="2.2" height="10" rx="1.1" />
      <rect x="7.4" y="4.6" width="2.2" height="6.8" rx="1.1" />
    </g>
    <path d="M11.4 2h3.4M13.1 2v12M11.4 14h3.4" fill="none" stroke="var(--rec)" strokeWidth="1.5" strokeLinecap="round" />
  </svg>
);

export const Minimize = () => (
  <Line size={14}>
    <path d="M4 9h10" />
  </Line>
);
export const Maximize = () => (
  <Line size={14}>
    <rect x="4" y="4" width="10" height="10" rx="1.2" />
  </Line>
);
export const Restore = () => (
  <Line size={14}>
    <path d="M6.4 6.2V4h7.6v7.6h-2.2M4 6.4h7.6V14H4z" />
  </Line>
);

/** OpenAI's mark, for the button their guidelines ask for. */
export const OpenAi = ({ size = 16 }: { size?: number }) => (
  <svg width={size} height={size} viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
    <path d="M22.2819 9.8211a5.9847 5.9847 0 0 0-.5157-4.9108 6.0462 6.0462 0 0 0-6.5098-2.9A6.0651 6.0651 0 0 0 4.9807 4.1818a5.9847 5.9847 0 0 0-3.9977 2.9 6.0462 6.0462 0 0 0 .7427 7.0966 5.98 5.98 0 0 0 .511 4.9107 6.051 6.051 0 0 0 6.5146 2.9001A5.9847 5.9847 0 0 0 13.2599 24a6.0557 6.0557 0 0 0 5.7718-4.2058 5.9894 5.9894 0 0 0 3.9977-2.9001 6.0557 6.0557 0 0 0-.7475-7.0729zm-9.022 12.6081a4.4755 4.4755 0 0 1-2.8764-1.0408l.1419-.0804 4.7783-2.7582a.7948.7948 0 0 0 .3927-.6813v-6.7369l2.02 1.1686a.071.071 0 0 1 .038.052v5.5826a4.504 4.504 0 0 1-4.4945 4.4944zm-9.6607-4.1254a4.4708 4.4708 0 0 1-.5346-3.0137l.142.0852 4.783 2.7582a.7712.7712 0 0 0 .7806 0l5.8428-3.3685v2.3324a.0804.0804 0 0 1-.0332.0615L9.74 19.9502a4.4992 4.4992 0 0 1-6.1408-1.6464zM2.3408 7.8956a4.485 4.485 0 0 1 2.3655-1.9728V11.6a.7664.7664 0 0 0 .3879.6765l5.8144 3.3543-2.0201 1.1685a.0757.0757 0 0 1-.071 0l-4.8303-2.7865A4.504 4.504 0 0 1 2.3408 7.872zm16.5963 3.8558L13.1038 8.364 15.1192 7.2a.0757.0757 0 0 1 .071 0l4.8303 2.7913a4.4944 4.4944 0 0 1-.6765 8.1042v-5.6772a.79.79 0 0 0-.407-.667zm2.0107-3.0231l-.142-.0852-4.7735-2.7818a.7759.7759 0 0 0-.7854 0L9.409 9.2297V6.8974a.0662.0662 0 0 1 .0284-.0615l4.8303-2.7866a4.4992 4.4992 0 0 1 6.6802 4.66zM8.3065 12.863l-2.02-1.1638a.0804.0804 0 0 1-.038-.0567V6.0742a4.4992 4.4992 0 0 1 7.3757-3.4537l-.142.0805L8.704 5.459a.7948.7948 0 0 0-.3927.6813zm1.0976-2.3654l2.602-1.4998 2.6069 1.4998v2.9994l-2.5974 1.4997-2.6067-1.4997Z" />
  </svg>
);
