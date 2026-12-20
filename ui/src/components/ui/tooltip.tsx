import type * as React from "react";
import { Tooltip as TooltipPrimitive } from "radix-ui";
import { InfoIcon } from "lucide-react";
import { cn } from "@/lib/utils";

// An (i) beside a label; the detail shows on hover or focus. The text is also in the DOM for
// screen readers, since Radix only mounts the bubble while it is open.
function Info({ children, className }: { children: React.ReactNode; className?: string }) {
  return (
    <TooltipPrimitive.Provider delayDuration={150}>
      <TooltipPrimitive.Root>
        <TooltipPrimitive.Trigger asChild>
          <button
            type="button"
            className={cn(
              "inline-flex size-4 shrink-0 cursor-help items-center justify-center rounded-full align-middle text-subtle outline-none hover:text-heading focus-visible:ring-[3px] focus-visible:ring-ring/40",
              className,
            )}
          >
            <InfoIcon className="size-3.5" aria-hidden="true" />
            <span className="sr-only">{children}</span>
          </button>
        </TooltipPrimitive.Trigger>
        <TooltipPrimitive.Portal>
          <TooltipPrimitive.Content
            sideOffset={6}
            collisionPadding={8}
            className="z-50 max-w-xs rounded-md border bg-popover px-3 py-2 text-xs leading-relaxed font-normal text-popover-foreground shadow-md"
          >
            {children}
          </TooltipPrimitive.Content>
        </TooltipPrimitive.Portal>
      </TooltipPrimitive.Root>
    </TooltipPrimitive.Provider>
  );
}

export { Info };
