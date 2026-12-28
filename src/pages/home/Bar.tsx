// The title bar of another app, as this computer draws them.

import { isMac } from "../../lib/platform";

export function Bar({ title }: { title: string }) {
  return (
    <header>
      {isMac && [1, 2, 3].map((n) => <i key={n} />)}
      <b>{title}</b>
      {!isMac &&
        ["M0 5.500h10", "M.5.500h9v9h-9Z", "M.5.5l9 9M9.500.5l-9 9"].map((d) => (
          <svg key={d} viewBox="0 0 10 10" aria-hidden="true">
            <path d={d} />
          </svg>
        ))}
    </header>
  );
}
