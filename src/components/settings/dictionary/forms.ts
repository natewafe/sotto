/** "clawed, claud ,, cloud code" becomes the list of forms, trimmed. */
export const splitForms = (text: string): string[] => {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const part of text.split(/[,;\n]/)) {
    const form = part.trim().replace(/\s+/g, " ");
    const key = form.toLowerCase();
    if (form && !seen.has(key)) {
      seen.add(key);
      out.push(form);
    }
  }
  return out;
};
