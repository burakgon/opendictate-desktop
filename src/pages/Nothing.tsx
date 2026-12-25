import { Issues } from "../components/Issues";
import { Page } from "../components/Page";
import { useRecording } from "../components/Recorder";
import { Button, Link } from "../components/ui";
import { useNav } from "../lib/nav";
import { computer } from "../lib/platform";

/** Before the first meeting. */
export function Nothing() {
  const { record, open, busy } = useRecording();
  const { go } = useNav();
  const ways = [
    { name: "Record a call", what: `Hears what this ${computer} plays and your microphone, so it works with every app. Nobody else joins the call.`, start: () => record("computer") },
    { name: "Record the room", what: `Put the ${computer} on the table. The voices around it are told apart.`, start: () => record("room") },
    { name: "Open a recording…", what: "From your phone, a recorder or the meeting app: audio or video.", start: open },
  ];
  return (
    <Page view="nothing" top={<b className="small">Meetings</b>}>
      <article className="doc narrow">
        <header>
          <h1>Record a meeting</h1>
        </header>
        <Issues page="meetings" />
        <p className="lead">
          OpenDictate writes down who said what, and sums it up: what was decided, who does what by when, and what is still open. Every point leads to the moment it was said.
        </p>
        <div className="card">
          {ways.map((w) => (
            <div key={w.name} className="set">
              <div>
                <b>{w.name.replace("…", "")}</b>
                <p>{w.what}</p>
              </div>
              <Button busy={busy} onClick={w.start}>
                {w.name === "Open a recording…" ? "Open…" : "Record"}
              </Button>
            </div>
          ))}
        </div>
        <p className="hint">
          Tell the others that you are recording. Everything is kept on this {computer}. Only the providers you chose get to hear the sound and read the transcript.{" "}
          <Link onClick={() => go({ page: "settings", tab: "meetings" })}>Settings for meetings</Link>
        </p>
      </article>
    </Page>
  );
}
