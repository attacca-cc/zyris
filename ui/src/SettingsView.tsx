import { XIcon } from "lucide-react";
import { Mcp } from "./Mcp";
import { Settings } from "./Settings";
import { Tools } from "./Tools";
import { Voice } from "./Voice";
import { SHOWN_TABS, type Action, type State, type Tab } from "./state";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";

// The settings tabs, in the order they are offered across the top.
const SECTIONS: { id: Exclude<Tab, "conversation">; label: string }[] = [
  { id: "settings", label: "General" },
  { id: "voice", label: "Voice" },
  { id: "mcp", label: "MCP" },
  { id: "tools", label: "Tools" },
];

// Everything but the conversation: a row of tabs on top, the chosen tab's items below.
export function SettingsView({
  state,
  section,
  dispatch,
}: {
  state: State;
  section: Exclude<Tab, "conversation">;
  dispatch: (action: Action) => void;
}) {
  const shown = SECTIONS.filter((s) => SHOWN_TABS.some((tab) => tab.id === s.id));
  return (
    <div className="flex min-w-0 flex-1 flex-col overflow-hidden">
      <div className="flex shrink-0 items-center gap-2 border-b border-sidebar-border px-4 py-2.5">
        <nav aria-label="Settings" className="flex flex-1 gap-1 overflow-x-auto">
          {shown.map((s) => (
            <button
              key={s.id}
              type="button"
              aria-current={s.id === section ? "page" : undefined}
              onClick={() => dispatch({ kind: "navigate", to: s.id })}
              className={cn(
                "h-8 shrink-0 rounded-md px-3 text-[0.8125rem] font-medium transition-colors outline-none focus-visible:ring-[3px] focus-visible:ring-ring/40",
                s.id === section ? "bg-secondary text-heading" : "text-muted-foreground hover:text-heading",
              )}
            >
              {s.label}
            </button>
          ))}
        </nav>
        <Button
          variant="ghost"
          size="icon-sm"
          aria-label="Close settings"
          title="Close settings"
          onClick={() => dispatch({ kind: "navigate", to: "conversation" })}
        >
          <XIcon />
        </Button>
      </div>
      {section === "settings" && <Settings state={state} />}
      {section === "voice" && <Voice />}
      {section === "mcp" && <Mcp state={state} />}
      {section === "tools" && <Tools state={state} dispatch={dispatch} />}
    </div>
  );
}
