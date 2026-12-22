import { Component, type ErrorInfo, type ReactNode } from "react";

// Catches render errors so one broken panel never blanks the whole app.

interface Props {
  children: ReactNode;
}

interface State {
  error: Error | null;
}

export class ErrorBoundary extends Component<Props, State> {
  state: State = { error: null };

  static getDerivedStateFromError(error: Error): State {
    return { error };
  }

  componentDidCatch(error: Error, info: ErrorInfo): void {
    // Keep the stack for debugging; the UI shows the message.
    console.error("panel crashed", error, info.componentStack);
  }

  render(): ReactNode {
    if (this.state.error) {
      return (
        <section className="panel" role="alert">
          <h2 className="panel-title">Something went wrong in this panel</h2>
          <pre className="error">{String(this.state.error)}</pre>
          <button className="btn" onClick={() => this.setState({ error: null })}>
            Try again
          </button>
        </section>
      );
    }
    return this.props.children;
  }
}
