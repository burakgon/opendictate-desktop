// Small drawings of one weight.

import type { ReactNode } from "react";

const draw = (d: ReactNode, box = 16) =>
  function Icon({ size = 16 }: { size?: number }) {
    return (
      <svg width={size} height={size} viewBox={`0 0 ${box} ${box}`} fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
        {d}
      </svg>
    );
  };

export const Search = draw(<><circle cx="7" cy="7" r="4.4" /><path d="m10.4 10.4 3 3" /></>);
export const Mic = draw(<><rect x="5.7" y="1.8" width="4.6" height="7.7" rx="2.3" /><path d="M3 7.6a5 5 0 0 0 10 0M8 12.6v1.7" /></>);
export const Copy = draw(<><rect x="5.5" y="5.5" width="8" height="8" rx="2.2" /><path d="M10.5 5.3V4.6a2.1 2.1 0 0 0-2.1-2.1H4.6a2.1 2.1 0 0 0-2.1 2.1v3.8a2.1 2.1 0 0 0 2.1 2.1h.7" /></>);
export const Out = draw(<path d="M8 9.7V2.1M5.1 4.9 8 2l2.9 2.9M5 7H4.4A1.7 1.7 0 0 0 2.7 8.7v3.4a1.7 1.7 0 0 0 1.7 1.7h7.2a1.7 1.7 0 0 0 1.7-1.7V8.7A1.7 1.7 0 0 0 11.6 7H11" />);
export const Waves = draw(<path d="M2.3 6.9v2.2M5.2 4.6v6.8M8 2.2v11.6M10.8 5.2v5.6M13.7 6.9v2.2" />);
export const More = draw(<g fill="currentColor" stroke="none"><circle cx="3.4" cy="8" r="1.25" /><circle cx="8" cy="8" r="1.25" /><circle cx="12.6" cy="8" r="1.25" /></g>);
export const Gear = draw(<><path d="M6.89 3.38L7.07 1.77A6.3 6.3 0 0 1 8.93 1.77L9.11 3.38L10.48 3.95L11.75 2.94A6.3 6.3 0 0 1 13.06 4.25L12.05 5.52L12.62 6.89L14.23 7.07A6.3 6.3 0 0 1 14.23 8.93L12.62 9.11L12.05 10.48L13.06 11.75A6.3 6.3 0 0 1 11.75 13.06L10.48 12.05L9.11 12.62L8.93 14.23A6.3 6.3 0 0 1 7.07 14.23L6.89 12.62L5.52 12.05L4.25 13.06A6.3 6.3 0 0 1 2.94 11.75L3.95 10.48L3.38 9.11L1.77 8.93A6.3 6.3 0 0 1 1.77 7.07L3.38 6.89L3.95 5.52L2.94 4.25A6.3 6.3 0 0 1 4.25 2.94L5.52 3.95Z" /><circle cx="8" cy="8" r="1.9" /></>);
export const Down = draw(<path d="m4.5 6.5 3.5 3.5 3.5-3.5" />);
export const Back = draw(<path d="M9.8 3.5 5.3 8l4.5 4.5" />);
export const Trash = draw(<path d="M2.8 4.3h10.4M6.2 4.1V3a1 1 0 0 1 1-1h1.6a1 1 0 0 1 1 1v1.1M4.2 4.5l.5 7.9a1.5 1.5 0 0 0 1.5 1.4h3.6a1.5 1.5 0 0 0 1.5-1.4l.5-7.9" />);
export const Again = draw(<path d="M13 8a5 5 0 1 1-1.6-3.7M13.2 2.3v2.6h-2.6" />);
export const Ask = draw(<><path d="M8 2.4c3.4 0 6.1 2.3 6.1 5.2s-2.7 5.2-6.1 5.2c-.700 0-1.4-.100-2-.300-.900.7-1.9 1.1-3.2 1.1.6-.600.9-1.3.9-2A4.8 4.8 0 0 1 1.9 7.6C1.9 4.7 4.6 2.4 8 2.4Z" /><path d="M5.6 7.6h.010M8 7.6h.010M10.4 7.6h.010" strokeWidth="1.8" /></>);
export const Return = draw(<path d="M12.8 3.6v3.6a1.9 1.9 0 0 1-1.9 1.9H3.4M6 6.4 3.3 9.1 6 11.8" />);
export const Pen = draw(<path d="m9.8 3.7 2.5 2.5M3 10.5l7.6-7.6a1.77 1.77 0 0 1 2.5 2.5L5.5 13l-3 .500.5-3Z" />);
export const Save = draw(<path d="M8 2.2v7.4M5 6.8l3 3 3-3M2.7 10.8v1.2a1.7 1.7 0 0 0 1.7 1.7h7.2a1.7 1.7 0 0 0 1.7-1.7v-1.2" />);
export const File = draw(<><path d="M4.3 2h4.9L13 5.8v6.5A1.7 1.7 0 0 1 11.3 14H4.7A1.7 1.7 0 0 1 3 12.3V3.3A1.3 1.3 0 0 1 4.3 2Z" /><path d="M9 2.2V6h3.8" /></>);
export const Sun = draw(<><circle cx="8" cy="8" r="2.9" /><path d="M8 1.5v1.3M8 13.2v1.3M1.5 8h1.3M13.2 8h1.3M3.4 3.4l.9.9M11.7 11.7l.9.9M3.4 12.6l.9-.9M11.7 4.3l.9-.9" /></>);
export const Night = draw(<path d="M13.2 9.6A5.7 5.7 0 0 1 6.4 2.8a5.7 5.7 0 1 0 6.8 6.8Z" />);
export const Wand = draw(<><path d="M3 13 9.8 6.2" /><path d="M11.5 1.8v3M10 3.3h3M13.6 7.3v2M12.6 8.3h2M6.6 2.3v1.8M5.7 3.2h1.8" /></>);
export const Someone = draw(<path d="M8 8.2a2.9 2.9 0 1 0 0-5.8 2.9 2.9 0 0 0 0 5.8ZM2.6 14.4c.500-2.7 2.7-4.3 5.4-4.3s4.9 1.6 5.4 4.3Z" fill="currentColor" stroke="none" />);
export const People = draw(<><circle cx="6" cy="5.3" r="2.5" /><path d="M1.7 13.2a4.3 4.3 0 0 1 8.6 0M10.6 3.1a2.5 2.5 0 0 1 0 4.5M12 9.5a4.3 4.3 0 0 1 2.3 3.7" /></>);
export const Chip = draw(<><rect x="4" y="4" width="8" height="8" rx="2" /><path d="M6.3 1.8v2M9.7 1.8v2M6.3 12.2v2M9.7 12.2v2M1.8 6.3h2M1.8 9.7h2M12.2 6.3h2M12.2 9.7h2" /></>);
export const Keys = draw(<><rect x="1.6" y="4" width="12.8" height="8" rx="2.2" /><path d="M4.4 6.8h.010M7 6.8h.010M9.6 6.8h.010M11.8 6.8h.010M5.5 9.4h5" /></>);
export const Typing = draw(<path d="M8 4.2v7.6M5.4 2.400c1.500 0 2.600.600 2.600 1.800 0-1.200 1.100-1.800 2.600-1.800M5.400 13.600c1.500 0 2.600-.600 2.600-1.800 0 1.200 1.100 1.800 2.600 1.800" />);
export const Info = draw(<><circle cx="8" cy="8" r="6" /><path d="M8 7.400v3.400M8 5.100h.010" /></>);
export const Tick = draw(<path d="m3.4 8.5 3 3 6.2-6.8" />);
export const Close = draw(<path d="m4.5 4.5 7 7M11.5 4.5l-7 7" />);
export const Plus = draw(<path d="M8 3.5v9M3.5 8h9" />);
export const UpDown = draw(<path d="m5.3 6.2 2.7-2.7 2.7 2.7M5.3 9.8l2.7 2.7 2.7-2.7" />);
export const Folder = draw(<path d="M2 11.8V4.7A1.5 1.5 0 0 1 3.5 3.2h2.3l1.5 1.6h5.2A1.5 1.5 0 0 1 14 6.3v5.5a1.5 1.5 0 0 1-1.5 1.5h-9A1.5 1.5 0 0 1 2 11.8Z" />);
export const Phone = draw(<><rect x="1.7" y="4.2" width="8.6" height="7.6" rx="2.2" /><path d="m10.5 7.3 3.8-2.1v5.6l-3.8-2.1" /></>);
export const MicOff = draw(<><path d="M3 3l10 10" /><path d="M5.7 5.7v1.5a2.3 2.3 0 0 0 3.5 2M10.3 7V4.1a2.3 2.3 0 0 0-4.3-1.2M3 7.6a5 5 0 0 0 7.6 4.2M13 7.6a5 5 0 0 1-.6 2.3M8 12.6v1.7" /></>);
export const Server = draw(<><rect x="2.3" y="2.7" width="11.4" height="4.5" rx="1.5" /><rect x="2.3" y="8.8" width="11.4" height="4.5" rx="1.5" /><path d="M5 4.95h.010M5 11.05h.010" /></>);
export const Goes = draw(<path d="M5.6 4.4h6v6M11.3 4.7 4.6 11.4" />);
export const Up = draw(<path d="M8 13V3.2M3.9 7.3 8 3.2l4.1 4.1" />);
export const Pin = draw(<path d="M8 1.8v3.4M8 10.8v3.4M1.8 8h3.4M10.8 8h3.4" />);
export const Minimize = draw(<path d="M4 8h8" />);
export const Maximize = draw(<rect x="4" y="4" width="8" height="8" rx="1.2" />);
export const Restore = draw(<path d="M6 5.7V3.9h6.1V10h-1.8M3.9 6.1H10v6H3.9z" />);
export const Warn = draw(<><path d="M8 2.6 14.2 13.2H1.8Z" /><path d="M8 6.6v3M8 11.4h.010" /></>);
export const Play = draw(<path d="M5.2 3.3v9.4l7.3-4.7Z" fill="currentColor" />);
export const Mail = draw(<><rect x="2" y="3.4" width="12" height="9.2" rx="2.2" /><path d="M2.6 5 8 9l5.4-4" /></>);
export const Note = draw(<><rect x="3" y="2" width="10" height="12" rx="2.2" /><path d="M5.7 5.4h4.6M5.7 8h4.6M5.7 10.6h2.4" /></>);
export const Code = draw(<path d="M5.4 4.6 2 8l3.4 3.4M10.6 4.6 14 8l-3.4 3.4M9.1 3.4 6.9 12.6" />);
export const Globe = draw(<><circle cx="8" cy="8" r="6" /><path d="M2.2 8h11.6M8 2c1.9 1.7 2.8 3.700 2.8 6S9.900 12.300 8 14c-1.900-1.700-2.800-3.700-2.800-6S6.100 3.700 8 2Z" /></>);
export const Days = draw(<><rect x="2.300" y="3.200" width="11.400" height="10.500" rx="2.200" /><path d="M2.500 6.700h11M5.400 1.900v2.300M10.600 1.900v2.300" /></>);
export const Book = draw(<path d="M8 4.1C6.6 3 4.7 2.6 2.3 2.7v9.6c2.4-.1 4.3.3 5.7 1.4 1.4-1.1 3.3-1.5 5.7-1.4V2.7C11.3 2.6 9.4 3 8 4.1ZM8 4.1v9.5" />);

/** The logo: three bars, and the cursor they run into. */
export const Logo = ({ size = 16 }: { size?: number }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" aria-hidden="true">
    <g fill="currentColor">
      <rect x="0.6" y="5.4" width="2.2" height="5.2" rx="1.1" />
      <rect x="4" y="3" width="2.2" height="10" rx="1.1" />
      <rect x="7.4" y="4.6" width="2.2" height="6.8" rx="1.1" />
    </g>
    <path d="M11.4 2h3.4M13.1 2v12M11.4 14h3.4" fill="none" stroke="var(--red)" strokeWidth="1.5" strokeLinecap="round" />
  </svg>
);
