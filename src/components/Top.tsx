// The top of a page says what the page is about, in the same place and as tall on every one of them. Beside it is the light
// (src/light), which says the same without words.

import { useState, type ReactNode } from "react";
import { useLight, type What } from "../light/Light";
import { cx } from "./ui";

/** The bar above says how the page is called. This says what it does. */
export function Top({ title, text, light, children, className }: { title: ReactNode; text: ReactNode; light: What; children?: ReactNode; className?: string }) {
  const [near, setNear] = useState(false);
  useLight({ near, ...light });
  return (
    <header className={cx("page-top", className)} onPointerEnter={() => setNear(true)} onPointerLeave={() => setNear(false)}>
      <h2>{title}</h2>
      <p>{text}</p>
      {children && <div className="page-does">{children}</div>}
    </header>
  );
}
