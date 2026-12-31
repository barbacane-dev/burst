/** One run of a search snippet's text, highlighted when it matched the query. */
export interface SnippetPart {
  text: string;
  match: boolean;
}

const ENTITIES: Record<string, string> = { "&lt;": "<", "&gt;": ">", "&quot;": '"', "&#39;": "'", "&amp;": "&" };

/**
 * The text of a search snippet, from the server's HTML: `<mark>` sets the
 * matches apart, and anything else, a tag included, is text.
 */
export function snippetParts(html: string): SnippetPart[] {
  const parts: SnippetPart[] = [];
  let match = false;
  for (const piece of html.split(/(<mark>|<\/mark>)/)) {
    if (piece === "<mark>") match = true;
    else if (piece === "</mark>") match = false;
    else if (piece) parts.push({ text: piece.replace(/&(?:lt|gt|quot|#39|amp);/g, (e) => ENTITIES[e]), match });
  }
  return parts;
}
