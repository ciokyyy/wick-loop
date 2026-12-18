let pending = $state<Record<string, string>>({});

export function insertIntoComposer(sessionId: string, text: string) {
  pending[sessionId] = text;
}

export function takeComposerInsert(sessionId: string): string | null {
  const text = pending[sessionId];
  if (text === undefined) return null;
  delete pending[sessionId];
  return text;
}
