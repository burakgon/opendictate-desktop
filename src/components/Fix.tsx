import { openUrl } from "@tauri-apps/plugin-opener";
import { api, type Trouble } from "../lib/api";
import { useNav } from "../lib/nav";
import { USAGE_URL, useSignIn } from "./ChatGpt";
import { Button } from "./ui";

/** The button that leads to where a problem can be put right. */
export function Fix({ trouble, primary }: { trouble: Trouble; primary?: boolean }) {
  const { go } = useNav();
  const { signIn, busy } = useSignIn();
  switch (trouble.fix) {
    case "models":
      return (
        <Button primary={primary} onClick={() => go({ page: "settings", tab: "models" })}>
          Open Models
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
          <Button primary onClick={() => openUrl(USAGE_URL)}>
            Manage usage
          </Button>
          <Button onClick={() => go({ page: "settings", tab: "models" })}>Use another model</Button>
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
        <Button primary={primary} onClick={() => go({ page: "settings", tab: "meetings" })}>
          Choose another folder
        </Button>
      );
    default:
      return null;
  }
}
