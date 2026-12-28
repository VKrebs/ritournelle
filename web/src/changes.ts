// Tells those who draw that something changed in how the app speaks: a language or a country.

const readers = new Set<() => void>();

export function subscribe(reader: () => void): () => void {
  readers.add(reader);
  return () => {
    readers.delete(reader);
  };
}

export function announce(): void {
  for (const reader of readers) {
    reader();
  }
}
