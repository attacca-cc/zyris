import type * as React from "react";
import { cn } from "@/lib/utils";
import { Info } from "./tooltip";

function Card({ className, ...props }: React.ComponentProps<"section">) {
  return (
    <section
      data-slot="card"
      className={cn(
        "flex flex-col gap-4 rounded-xl border bg-card px-5 py-5 max-sm:px-4 text-card-foreground",
        className,
      )}
      {...props}
    />
  );
}

function CardHeader({ className, ...props }: React.ComponentProps<"div">) {
  return (
    <div data-slot="card-header" className={cn("action-row items-start gap-3", className)} {...props} />
  );
}

// `info` is the detail behind the title, shown on hover beside it rather than under it.
function CardTitle({ className, info, children, ...props }: React.ComponentProps<"h2"> & { info?: React.ReactNode }) {
  return (
    <h2
      data-slot="card-title"
      className={cn("flex items-center gap-1.5 text-[0.9375rem] font-semibold leading-snug text-heading", className)}
      {...props}
    >
      {children}
      {info && <Info>{info}</Info>}
    </h2>
  );
}

function CardContent({ className, ...props }: React.ComponentProps<"div">) {
  return <div data-slot="card-content" className={cn("flex flex-col gap-3", className)} {...props} />;
}

export { Card, CardContent, CardHeader, CardTitle };
