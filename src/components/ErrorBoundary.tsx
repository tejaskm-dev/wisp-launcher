import { Component, type ErrorInfo, type ReactNode } from "react";
import { logUiError } from "../lib/appLog";

interface State {
  error: Error | null;
}

/** Catches fatal React render errors and records them in Wisp's unified log. */
export class ErrorBoundary extends Component<{ children: ReactNode }, State> {
  state: State = { error: null };

  static getDerivedStateFromError(error: Error): State {
    return { error };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    const detail = `${error.name}: ${error.message}\n${error.stack ?? ""}\nComponent stack:${info.componentStack ?? ""}`.trim();
    logUiError("ui::react", `UI crashed: ${error.message}`, detail);
  }

  render() {
    if (!this.state.error) return this.props.children;
    return (
      <div className="flex min-h-screen flex-col items-center justify-center gap-4 bg-ink-950 p-8 text-center text-cream">
        <h1 className="font-display text-2xl font-bold">Something went wrong</h1>
        <p className="max-w-md text-sm text-mute">
          Wisp ran into a display problem and wrote the details to your logs (Settings → Logs).
        </p>
        <pre className="max-w-xl overflow-auto rounded-xl border border-cream/10 bg-ink-900 p-4 text-left font-mono text-xs text-coral">
          {this.state.error.message}
        </pre>
        <button
          type="button"
          onClick={() => window.location.reload()}
          className="rounded-full bg-cream px-5 py-2 text-sm font-bold text-ink-900 hover:opacity-90"
        >
          Reload Wisp
        </button>
      </div>
    );
  }
}
