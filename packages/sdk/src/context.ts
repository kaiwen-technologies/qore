import type { ContextSnapshot } from "@qore/contracts";

/** What the host says about itself. The store adds the rest of the snapshot. */
export type ContextValues = Omit<ContextSnapshot, "schemaVersion" | "revision">;

function freeze<T>(value: T): T {
  if (typeof value === "object" && value !== null) {
    for (const part of Object.values(value)) freeze(part);
    Object.freeze(value);
  }
  return value;
}

/**
 * Holds the current context. Every real change gives a new snapshot with a new
 * revision, which is what makes earlier answers of the engine stale.
 */
export class ContextStore {
  #snapshot: ContextSnapshot;

  constructor(values: ContextValues) {
    this.#snapshot = freeze({ ...structuredClone(values), schemaVersion: 1, revision: 0 });
  }

  /** Cannot be changed. The same object until something changes. */
  get snapshot(): ContextSnapshot {
    return this.#snapshot;
  }

  /** Replaces the given values; `undefined` removes one. */
  update(change: { [K in keyof ContextValues]?: ContextValues[K] | undefined }): void {
    const old = this.#snapshot;
    const next: Record<string, unknown> = { ...old };
    let changed = false;
    for (const [name, value] of Object.entries(change)) {
      // Not for the caller to decide, whatever its types say.
      if (name === "schemaVersion" || name === "revision") continue;
      if (JSON.stringify(value) === JSON.stringify(next[name])) continue;
      changed = true;
      if (value === undefined) delete next[name];
      else next[name] = structuredClone(value);
    }
    if (changed) {
      this.#snapshot = freeze({ ...next, revision: old.revision + 1 } as ContextSnapshot);
    }
  }
}
