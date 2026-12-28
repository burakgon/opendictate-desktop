// What there is to choose about dictations, meetings and commands is where they are. Many look for it in the settings first: from
// there a door leads to each of them, and says what is behind it.

import type { ReactNode } from "react";
import { HomeSolid, PeopleSolid, Right, StarSolid } from "../../components/icons";
import type { Place } from "../../lib/how";
import { useNav, type Route } from "../../lib/nav";

const DOORS: { of: Place; name: string; what: string; icon: ReactNode }[] = [
  { of: "home", name: "Dictation", what: "Models, microphone", icon: <HomeSolid size={17} /> },
  { of: "meetings", name: "Meetings", what: "Models, recordings", icon: <PeopleSolid size={17} /> },
  { of: "commands", name: "Commands", what: "Model, instructions", icon: <StarSolid size={17} /> },
];

export function Work() {
  const { go } = useNav();
  return (
    <div className="doors">
      {DOORS.map((d) => (
        <button key={d.of} type="button" onClick={() => go({ page: d.of, how: {} } as Route)}>
          {d.icon}
          <span>
            <b>{d.name}</b>
            <small>{d.what}</small>
          </span>
          <Right size={12} />
        </button>
      ))}
    </div>
  );
}
