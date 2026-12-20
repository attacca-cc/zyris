import { useEffect, useReducer } from "react";
import { SettingsIcon } from "lucide-react";
import { Onboarding } from "./Onboarding";
import { PeerConfirm } from "./PeerConfirm";
import { SettingsView } from "./SettingsView";
import { Conversation } from "./Conversation";
import { UpdateNotice } from "./UpdateNotice";
import {
  fetchLatestEvent,
  fetchPendingPeer,
  initialState,
  reduce,
  subscribe,
  subscribeResync,
} from "./state";

export function App() {
  const [state, dispatch] = useReducer(reduce, initialState);

  useEffect(() => {
    // subscribe resolves to an unlisten function; React may run this effect twice in StrictMode,
    // so the cleanup has to cover a subscription that is still being set up.
    let unlisten: (() => void) | undefined;
    let cancelled = false;
    void subscribe(dispatch).then((fn) => {
      if (cancelled) {
        fn();
        return;
      }
      unlisten = fn;
      // The listener is now registered, but everything the core published before this instant
      // is already gone — `emit` only reaches listeners that exist, and nothing here replays a
      // send. Ask once for whatever the core last published and fold it in through the same
      // reducer; anything also delivered live through `subscribe` arrives twice, which `reduce`
      // is written to tolerate (see its comment in state.ts).
      void fetchLatestEvent().then((event) => {
        if (!cancelled && event) dispatch(event);
      });
      // And the other thing a window can arrive too late for. A peer question is published
      // transiently, so it is never in the one-slot value above — and this window may well have
      // been *raised by* that question, which means the core published it while the webview was
      // still starting. An event alone would lose it to exactly the case it exists for.
      //
      // Only a question is folded in, never the absence of one. `null` is what the command says
      // whenever nothing is waiting, which is almost always, and it is already the initial state
      // — so applying it would buy nothing and would cost a race: a question arriving live in the
      // gap between this call and its answer would be wiped out by an answer that predates it.
      // `Action` now says so as well: `peerQuestion` cannot carry an absence, and the one action
      // that clears a question has to name which one it is clearing.
      void fetchPendingPeer().then((question) => {
        if (!cancelled && question) dispatch({ kind: "peerQuestion", question });
      });
    });
    // The other channel, and the reason it is a channel at all: when the forwarder finds it has
    // fallen behind on the core's events it can name the catch-up value, the switch and a waiting
    // peer question, because each of those is held somewhere it can read — but not the MCP server
    // changes it dropped, which are published transiently and kept nowhere. This says only that
    // the window's idea of things is no longer worth anything, and the screens that read through
    // a command ask again.
    let unlistenResync: (() => void) | undefined;
    void subscribeResync(() => dispatch({ kind: "resync" })).then((fn) => {
      if (cancelled) fn();
      else unlistenResync = fn;
    });

    return () => {
      cancelled = true;
      unlisten?.();
      unlistenResync?.();
    };
  }, []);

  // Over everything, including onboarding, and it does not touch `screen`: the screen underneath
  // is handed back untouched the moment the question is answered. A dialog rather than a screen
  // of its own, so the person can see what they were doing when an agent asked — and it cannot
  // be dismissed except by answering, because an agent's send is blocked on it and refuses
  // itself if nobody answers.
  const overlays = (
    <>
      {state.question && <PeerConfirm question={state.question} dispatch={dispatch} />}
      <UpdateNotice />
    </>
  );

  if (state.screen === "onboarding") {
    return (
      <>
        <Onboarding state={state} />
        {overlays}
      </>
    );
  }
  // Settings are offered only once this machine is enrolled: before that there is nothing to
  // configure, and offering it is offering a way to miss the one thing they have to do.
  //
  // Named by what it is *not* — onboarding having already returned above, `starting` is the only
  // screen left that is not a tab — so that adding a `Tab` cannot drop through to the starting
  // screen. `pastEnrolment` in state.ts names the two it claims for the same reason.
  if (state.screen !== "starting") {
    const inSettings = state.screen !== "conversation";
    return (
      <div className="relative flex h-full overflow-hidden">
        {/* Mounted for the life of the window and hidden while settings are open: the turns live
            nowhere else, and what is said while settings are open still counts. */}
        <Conversation hidden={inSettings} connected={state.connected} />
        {state.screen !== "conversation" && (
          <SettingsView state={state} section={state.screen} dispatch={dispatch} />
        )}
        {!inSettings && (
          <button
            type="button"
            aria-label="Settings"
            title="Settings"
            onClick={() => dispatch({ kind: "navigate", to: "settings" })}
            className="absolute bottom-4 left-4 inline-flex size-10 items-center justify-center rounded-full border bg-card text-muted-foreground shadow-md transition-colors outline-none hover:text-heading focus-visible:ring-[3px] focus-visible:ring-ring/40 max-sm:bottom-[max(0.75rem,env(safe-area-inset-bottom))] max-sm:left-3"
          >
            <SettingsIcon className="size-[1.125rem]" aria-hidden="true" />
          </button>
        )}
        {overlays}
      </div>
    );
  }
  return (
    <main className="flex h-full items-center justify-center">
      <p className="text-muted-foreground">Starting…</p>
      {overlays}
    </main>
  );
}
