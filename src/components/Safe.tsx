import { Component, type ReactNode } from "react";
import { isMac } from "../lib/platform";
import { Button, Notice } from "./ui";
import { PlainButtons } from "./WindowButtons";

/** Keeps a mistake in one part of the window from taking the rest of it along: without this,
 *  React removes everything. `whole`: it is around all of them, and brings the frame of the window
 *  along. */
export class Safe extends Component<{ children: ReactNode; className?: string; whole?: boolean }, { failed: boolean }> {
  state = { failed: false };

  static getDerivedStateFromError() {
    return { failed: true };
  }

  componentDidCatch(e: unknown) {
    console.error(e);
  }

  render() {
    const { children, className, whole } = this.props;
    if (!this.state.failed) return children;
    const instead = (
      <div className={className}>
        {whole && <i className="grip" data-tauri-drag-region />}
        <div className="broken">
          <Notice title="This can’t be shown" action={<Button onClick={() => this.setState({ failed: false })}>Try again</Button>}>
            Something in OpenDictate went wrong. Nothing you have recorded or written is lost.
          </Notice>
        </div>
      </div>
    );
    if (!whole) return instead;
    return (
      <div className="win" data-tauri-drag-region>
        {instead}
        {!isMac && <PlainButtons />}
      </div>
    );
  }
}
