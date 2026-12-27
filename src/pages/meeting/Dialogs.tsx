import { useEffect, useState } from "react";
import { Pick } from "../../components/controls";
import { Area, Button, Dialog, Switch, Text } from "../../components/ui";
import { meetings, type Meeting, type Template } from "../../lib/api";
import { isEnter } from "../../lib/keys";
import { failed, say } from "../../lib/say";
import { useStore } from "../../lib/store";

/** The summary again, in another form. */
export function Rewrite({ m, onClose }: { m: Meeting; onClose: () => void }) {
  const { settings } = useStore();
  const [templates, setTemplates] = useState<Template[]>([]);
  const [template, setTemplate] = useState(m.template || settings.meetings.template || "auto");
  const [wishes, setWishes] = useState(m.wishes);
  useEffect(() => void meetings.templates().then(setTemplates, failed), []);
  const start = () => {
    onClose();
    meetings.summarize(m.id, template, wishes).catch(failed);
  };
  return (
    <Dialog
      title={m.summary ? "Write the summary again" : "Write a summary"}
      onClose={onClose}
      actions={
        <>
          <Button quiet onClick={onClose}>
            Cancel
          </Button>
          <Button primary onClick={start}>
            Write
          </Button>
        </>
      }
    >
      <div className="asks-for">
        <span>Kind of meeting</span>
        <Pick label="Kind of meeting" value={template} set={setTemplate} options={templates.map((t) => ({ value: t.id, name: t.name }))} />
      </div>
      <label className="asks-below">
        <span>Anything it should pay attention to?</span>
        <Area minRows={3} value={wishes} placeholder="Shorter, please. And keep all the prices." onChange={(e) => setWishes(e.target.value)} />
      </label>
      {m.edited && <p className="warns">You have changed this summary. Your changes will be replaced.</p>}
    </Dialog>
  );
}

/** A word that was misheard: right in the transcript, the summary, and from now on. */
export function Correct({ m, picked, onClose }: { m: Meeting; picked: string; onClose: () => void }) {
  const { settings, update } = useStore();
  const [from, setFrom] = useState(picked.length <= 60 && !picked.includes("\n") ? picked : "");
  const [to, setTo] = useState("");
  const [learn, setLearn] = useState(true);
  // Only where it stands as a word of its own. The backend knows best where that is.
  const [places, setPlaces] = useState<number | null>(null);
  const word = from.trim();
  useEffect(() => {
    let live = true;
    setPlaces(null);
    if (word) meetings.places(m.id, word).then((n) => live && setPlaces(n), console.error);
    return () => {
      live = false;
    };
  }, [word, m.id]);
  const found = () => {
    if (!word) return "Upper and lower case matter.";
    if (places === null) return " ";
    if (places) return `Found in ${places === 1 ? "one place" : `${places} places`}.`;
    const inside = m.lines.some((l) => l.text.includes(word)) || JSON.stringify(m.summary ?? "").includes(word);
    return inside ? "Only found inside longer words, which stay as they are." : "That isn’t in this meeting.";
  };
  const ready = !!places && !!to.trim();
  const correct = async () => {
    onClose();
    try {
      const count = await meetings.replace(m.id, from, to);
      const terms = settings.dictation.vocabulary;
      if (learn && !terms.toLowerCase().includes(to.trim().toLowerCase())) update((s) => void (s.dictation.vocabulary = [terms.trim().replace(/[,;]$/, ""), to.trim()].filter(Boolean).join(", ")));
      say(count === 1 ? "Corrected in one place" : `Corrected in ${count} places`);
    } catch (e) {
      failed(e);
    }
  };
  return (
    <Dialog
      title="Correct a word everywhere"
      onClose={onClose}
      actions={
        <>
          <Button quiet onClick={onClose}>
            Cancel
          </Button>
          <Button primary disabled={!ready} onClick={correct}>
            Correct
          </Button>
        </>
      }
    >
      <label className="asks-for">
        <span>It says</span>
        <Text className="wide" data-start={from ? undefined : true} value={from} onChange={(e) => setFrom(e.target.value)} />
      </label>
      <label className="asks-for">
        <span>It should say</span>
        <Text className="wide" data-start={from ? true : undefined} value={to} onChange={(e) => setTo(e.target.value)} onKeyDown={(e) => isEnter(e) && ready && correct()} />
      </label>
      <p className="hint">{found()}</p>
      <div className="asks-for">
        <span>Listen for the right word from now on</span>
        <Switch label="Listen for the right word from now on" checked={learn} onChange={setLearn} />
      </div>
    </Dialog>
  );
}
