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
export const House = draw(<path d="M2.500 7.200 8 2.500l5.500 4.700M4 6.200v6.300c0 .55.45 1 1 1h6c.55 0 1-.45 1-1V6.200M6.700 13.300V9.700h2.600v3.600" />);
/** The star of commands, as in the strip. */
export const Star = draw(<path d="M8 1.6c.5 3.700 2.700 5.900 6.400 6.400C10.700 8.500 8.500 10.700 8 14.400 7.500 10.700 5.300 8.500 1.600 8 5.300 7.500 7.500 5.300 8 1.600Z" fill="currentColor" stroke="none" />);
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


/* Things one can go to are solid, with a second tone behind: they are told apart at a glance. */
const cut = (d: ReactNode) =>
  function Solid({ size = 18 }: { size?: number }) {
    return (
      <svg width={size} height={size} viewBox="0 0 20 20" fill="currentColor" className="solid" aria-hidden="true">
        {d}
      </svg>
    );
  };
const turn = [0, 45, 90, 135, 180, 225, 270, 315];
export const HomeSolid = cut(<><path className="behind" d="M4.200 8.200h11.600v6.900a2.500 2.500 0 0 1-2.500 2.500H6.700a2.500 2.500 0 0 1-2.500-2.500Z" /><path d="M8.560 2.630a2.200 2.200 0 0 1 2.880 0l6.130 5.260c.98.84.39 2.450-.91 2.450H3.340c-1.300 0-1.890-1.610-.91-2.450Z" /><path d="M8.100 17.600v-3.100a1.900 1.900 0 0 1 3.800 0v3.100Z" /></>);
export const PeopleSolid = cut(<><g className="behind"><circle cx="14" cy="6.900" r="2.650" /><path d="M13.700 11.200c2.900 0 5.200 1.850 5.200 4.450 0 .85-.62 1.450-1.450 1.450h-3.100c.18-.4.27-.84.27-1.300 0-1.820-.88-3.400-2.260-4.450.43-.1.88-.15 1.340-.15Z" /></g><circle cx="7.300" cy="6.100" r="3.250" /><path d="M7.300 10.900c-3.400 0-6.100 2.050-6.100 4.850 0 .85.62 1.450 1.450 1.450h9.300c.83 0 1.450-.6 1.450-1.450 0-2.800-2.700-4.850-6.100-4.850Z" /></>);
export const StarSolid = cut(<path d="M10 1.300c.62 4.800 3.300 7.900 8.700 8.700-5.400.8-8.080 3.900-8.700 8.700-.62-4.800-3.300-7.900-8.700-8.700 5.400-.8 8.080-3.900 8.700-8.700Z" />);
export const BookSolid = cut(<><path className="behind" d="M5.700 2.200h1.700v15.600H5.700a2.500 2.500 0 0 1-2.500-2.500V4.700a2.500 2.500 0 0 1 2.500-2.500Z" /><path fillRule="evenodd" d="M6.900 2.200h7.400a2.500 2.500 0 0 1 2.500 2.500v10.600a2.500 2.500 0 0 1-2.500 2.500H6.900ZM11.150 6.300c-.27-.72-1.290-.72-1.560 0l-2.500 6.700h1.560l.52-1.480h2.400l.52 1.480h1.560Zm-.78 1.900.77 2.070H9.600Z" transform="translate(1.250 0)" /></>);
export const GearSolid = cut(<><g className="behind">{turn.map((a) => <rect key={a} x="8.450" y="1.300" width="3.100" height="5" rx="1.250" transform={`rotate(${a} 10 10)`} />)}</g><path fillRule="evenodd" d="M10 3.700a6.300 6.300 0 1 0 0 12.600 6.300 6.300 0 0 0 0-12.600Zm0 3.750a2.550 2.550 0 1 1 0 5.100 2.550 2.550 0 0 1 0-5.100Z" /></>);
export const KeysSolid = cut(<><rect className="behind" x="1.200" y="4.300" width="17.600" height="11.400" rx="3" /><path d="M4 6.900h1.900v1.900H4ZM7.350 6.900h1.900v1.900h-1.900ZM10.700 6.900h1.900v1.900h-1.900ZM14.050 6.900H16v1.900h-1.950ZM6.200 11.300h7.600v1.900H6.200Z" /></>);
export const MicSolid = cut(<><path className="behind" d="M4.300 8.500a.85.85 0 0 1 1.700 0v.7a4 4 0 0 0 8 0v-.7a.85.85 0 0 1 1.700 0v.7a5.700 5.700 0 0 1-4.850 5.630v1.970h1.700a.85.85 0 0 1 0 1.700h-5.100a.85.85 0 0 1 0-1.700h1.700v-1.970A5.700 5.700 0 0 1 4.300 9.200Z" /><rect x="7" y="1.500" width="6" height="10.300" rx="3" /></>);
export const ChipSolid = cut(<><path className="behind" d="M6.700 1.300h1.700v17.400H6.700ZM11.600 1.300h1.700v17.400h-1.700ZM1.300 6.700h17.400v1.700H1.300ZM1.300 11.600h17.400v1.700H1.300Z" /><path fillRule="evenodd" d="M6.400 3.700h7.200a2.700 2.700 0 0 1 2.700 2.700v7.200a2.700 2.700 0 0 1-2.700 2.700H6.400a2.700 2.700 0 0 1-2.700-2.700V6.400a2.700 2.700 0 0 1 2.700-2.700Zm1.500 3.400a.8.8 0 0 0-.8.8v4.200c0 .44.36.8.8.8h4.200a.8.8 0 0 0 .8-.8V7.900a.8.8 0 0 0-.8-.8Z" /></>);
export const Shorter = draw(<path d="M2.500 4.200h11M2.500 8h6.800M2.500 11.800h3.600M13.700 8l-2 2M13.700 8l-2-2" />);
export const List = draw(<><path d="M6.300 4.200h7.200M6.300 8h7.200M6.300 11.800h7.200" /><path d="M2.800 4.200h.010M2.800 8h.010M2.800 11.800h.010" strokeWidth="2.200" /></>);
export const Smile = draw(<><circle cx="8" cy="8" r="6" /><path d="M5.500 9.400a3 3 0 0 0 5 0M6 6.300h.010M10 6.300h.010" /></>);
export const Quote = draw(<path d="M6.500 5.200c-2 .3-3.200 1.600-3.200 3.500v1.900h3.200V7.900H4.900M12.700 5.200c-2 .3-3.200 1.600-3.200 3.500v1.900h3.200V7.900h-1.600" />);
export const Loud = draw(<><path d="M2.600 6.300v3.400h2.300l3.300 2.700V3.600L4.900 6.300Z" fill="currentColor" /><path d="M10.700 6a2.900 2.900 0 0 1 0 4M12.600 4.100a5.500 5.500 0 0 1 0 7.800" /></>);
export const Eye = draw(<><path d="M1.700 8S4 3.800 8 3.800 14.300 8 14.300 8 12 12.200 8 12.200 1.700 8 1.700 8Z" /><circle cx="8" cy="8" r="1.900" /></>);
export const Right = draw(<path d="m6.200 3.500 4.500 4.500-4.500 4.500" />);
export const Arrow = draw(<path d="M2.800 8h10M9.300 4.500 12.800 8l-3.500 3.500" />);

/** The moon of the app's icon, small: the same lines as in the system tray (src-tauri/src/tray/moon.rs). */
export const Logo = ({ size = 16 }: { size?: number }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" fill="currentColor" aria-hidden="true">
    {[8, 12, 14, 12, 8].map((w, i) => (
      <rect key={i} x={8 - w / 2} y={1 + 3 * i} width={w} height="2" rx="1" />
    ))}
  </svg>
);
