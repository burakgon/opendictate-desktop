import { Component, type ReactNode } from "react";
import { Button, Notice } from "./ui";

/** Keeps a mistake in one part of the window from taking the rest of it along: without this,
 *  React removes everything. */
export class Safe extends Component<{ children: ReactNode; className?: string }, { failed: boolean }> {
  state = { failed: false };

  static getDerivedStateFromError() {
    return { failed: true };
  }

  componentDidCatch(e: unknown) {
    console.error(e);
  }

  render() {
    if (!this.state.failed) return this.props.children;
    return (
      <div className={this.props.className}>
        <Notice className="broken" title="This can’t be shown" action={<Button onClick={() => this.setState({ failed: false })}>Try again</Button>}>
          Something in OpenDictate went wrong. Nothing you have recorded or written is lost.
        </Notice>
      </div>
    );
  }
}
