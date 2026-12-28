import type { MouseEvent } from "react";
import { api, type Trouble } from "../lib/api";
import { openHow } from "../lib/how";
import { useNav } from "../lib/nav";
import { USAGE_URL, useSignIn } from "./ChatGpt";
import { Button } from "./ui";

/** The button that leads to where a problem can be put right. `away`: what it stands in closes with it. */
export function Fix({ trouble, primary, away }: { trouble: Trouble; primary?: boolean; away?: boolean }) {
  const { go } = useNav();
  const shows = (e: MouseEvent<HTMLElement>, step?: string, find?: string) => (away ? go({ page: "meetings", how: { step, find } }) : openHow("meetings", { step, find, from: e.currentTarget }));
  const { signIn, busy } = useSignIn();
  switch (trouble.fix) {
    case "models":
      return (
        <Button primary={primary} onClick={(e) => shows(e)}>
          Choose a model
        </Button>
      );
    case "chatgpt":
      return (
        <Button primary={primary} busy={busy} onClick={() => signIn()}>
          Continue with ChatGPT
        </Button>
      );
    case "usage":
      return (
        <>
          <Button primary onClick={() => api.openUrl(USAGE_URL)}>
            Manage usage
          </Button>
          <Button onClick={(e) => shows(e)}>Use another model</Button>
        </>
      );
    case "microphone":
    case "system_audio": {
      const pane = trouble.fix;
      return (
        <Button primary={primary} onClick={() => api.openPrivacySettings(pane)}>
          Open System Settings
        </Button>
      );
    }
    case "folder":
      return (
        <Button primary={primary} onClick={(e) => shows(e, "keeps", "folder")}>
          Choose a folder
        </Button>
      );
    default:
      return null;
  }
}
