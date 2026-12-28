// What kind of meeting it was. The summary is written to suit it, and it shows by itself.

import { Down, Tick } from "../../components/icons";
import { Swap } from "../../components/parts";
import { cx, MenuItem, MenuLine, Popover } from "../../components/ui";
import { api, meetings, type Meeting, type Template } from "../../lib/api";
import { openHow } from "../../lib/how";
import { failed } from "../../lib/say";
import { useTemplates } from "../../lib/store";

export function Kind({ m }: { m: Meeting }) {
  const all = useTemplates();
  const now = all.find((t) => t.id === m.summary?.template);
  if (!m.summary || !all.length) return null;
  const known = now && now.id !== "auto";
  const choose = async (t: Template) => {
    if (t.id === now?.id) return;
    if (m.edited && !(await api.confirm(`Write it again as “${t.name}”?`, "You have changed this summary. Your changes will be replaced.", "Write Again"))) return;
    meetings.summarize(m.id, t.id, null).catch(failed);
  };
  return (
    <>
      <i>·</i>
      <Popover
        most={420}
        className="kinds"
        button={(props) => (
          <button type="button" className={cx("kind", props["aria-expanded"] && "on")} aria-haspopup="menu" aria-label={`Meeting type: ${known ? now.name : "not known"}`} {...props}>
            <Swap text={known ? now.name : "Meeting type"} />
            <Down size={12} />
          </button>
        )}
        foot={<p className="hint">Another type writes the summary again.</p>}
      >
        {(close) => (
          <>
            {all
              .filter((t) => t.id !== "auto")
              .map((t) => (
                <button key={t.id} type="button" role="menuitemradio" aria-checked={t.id === now?.id} onClick={() => (close(), choose(t))}>
                  <span className="ticks">{t.id === now?.id && <Tick size={14} />}</span>
                  <span>{t.name || "Untitled"}</span>
                </button>
              ))}
            <MenuLine />
            <MenuItem icon={<span className="ticks" />} onClick={() => (close(), openHow("meetings", { step: "summary", find: "templates", from: document.querySelector<HTMLElement>(".kind") ?? undefined }))}>
              Add your own…
            </MenuItem>
          </>
        )}
      </Popover>
    </>
  );
}
