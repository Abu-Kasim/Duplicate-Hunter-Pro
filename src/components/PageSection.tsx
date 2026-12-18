import type { ReactNode } from "react";

interface PageSectionProps {
  title: string;
  description?: string;
  children?: ReactNode;
}

/** Standard page header plus content container. */
export function PageSection({ title, description, children }: PageSectionProps) {
  return (
    <section className="space-y-6">
      <header>
        <h1 className="text-xl font-semibold tracking-tight">{title}</h1>
        {description !== undefined && (
          <p className="mt-1 max-w-3xl text-sm text-text-secondary">{description}</p>
        )}
      </header>
      {children}
    </section>
  );
}
