import { Sheet } from "../components/Sheet";
import { Entry, cx } from "../components/ui";
import { useNav, type Tab } from "../lib/nav";
import { useStore } from "../lib/store";
import { CommandSettings } from "./settings/Commands";
import { DictationSettings } from "./settings/Dictation";
import { GeneralSettings } from "./settings/General";
import { MeetingSettings } from "./settings/Meetings";
import { ModelSettings } from "./settings/Models";

const TABS: { tab: Tab; name: string }[] = [
  { tab: "dictation", name: "Dictation" },
  { tab: "commands", name: "Commands" },
  { tab: "meetings", name: "Meetings" },
  { tab: "models", name: "Models" },
  { tab: "general", name: "General" },
];

export function SettingsPage({ tab }: { tab: Tab }) {
  const { go } = useNav();
  const { saveError } = useStore();
  return (
    <Sheet key={tab} name={`settings/${tab}`}>
      <Entry className="mb-5">
        <div className="-ml-2.5 flex gap-1" role="tablist">
          {TABS.map((t) => (
            <button
              key={t.tab}
              type="button"
              role="tab"
              aria-selected={tab === t.tab}
              className={cx("rounded-md px-2.5 py-1", tab === t.tab ? "bg-well font-medium" : "text-ink-2 hover:text-ink")}
              onClick={() => go({ page: "settings", tab: t.tab })}
            >
              {t.name}
            </button>
          ))}
        </div>
        {saveError && <p className="mt-3 text-amber">Your settings could not be saved: {saveError}</p>}
      </Entry>
      {tab === "dictation" && <DictationSettings />}
      {tab === "commands" && <CommandSettings />}
      {tab === "meetings" && <MeetingSettings />}
      {tab === "models" && <ModelSettings />}
      {tab === "general" && <GeneralSettings />}
    </Sheet>
  );
}
