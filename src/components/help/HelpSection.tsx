import React from "react";

/**
 * One block on the How to use page: a heading and its text. Slots for features
 * built by other people return one of these, so the page keeps one look.
 */
export const HelpSection: React.FC<{
  id: string;
  title: string;
  children: React.ReactNode;
}> = ({ id, title, children }) => (
  <section
    id={`help-${id}`}
    aria-labelledby={`help-${id}-title`}
    className="scroll-mt-4 rounded-panel border border-line bg-background px-5 py-4"
  >
    <h2 id={`help-${id}-title`} className="m-0 text-base font-semibold">
      {title}
    </h2>
    <div className="mt-2 flex flex-col gap-2 text-sm text-ink-2 [&_strong]:font-semibold [&_strong]:text-text">
      {children}
    </div>
  </section>
);
