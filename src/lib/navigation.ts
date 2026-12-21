// Lets any screen or message ask the main window to open a page ("go to Speech
// models") without passing a callback through every component. App.tsx listens.

export const NAVIGATE_EVENT = "sotto:navigate";

/** Ask the main window to open a sidebar page, e.g. navigate("models"). */
export const navigate = (section: string): void => {
  window.dispatchEvent(new CustomEvent(NAVIGATE_EVENT, { detail: section }));
};

/** The page named in a navigate event, or null if the event carries none. */
export const sectionFromEvent = (event: Event): string | null => {
  const detail = (event as CustomEvent<unknown>).detail;
  return typeof detail === "string" && detail.length > 0 ? detail : null;
};
