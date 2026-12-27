// Version 1 of the Qore wire contracts. The JSON Schemas in ./schemas are
// authoritative; these types are maintained by hand.

export type Locale = "tr" | "en";
export type Kind = "route" | "action" | "component";
export type Risk = "low" | "medium" | "high" | "critical";

export interface ParamSpec {
  name: string;
  type: "number" | "date" | "enum" | "bool" | "entity";
  required?: boolean;
  values?: { value: string; labels: Partial<Record<Locale, string[]>> }[];
  entityKind?: string;
  min?: number;
  max?: number;
}

export interface Definition {
  id: string;
  kind: Kind;
  parentId?: string;
  labels: Partial<Record<Locale, string>>;
  aliases?: Partial<Record<Locale, string[]>>;
  description?: string;
  params?: ParamSpec[];
  risk?: Risk;
  permissions?: string[];
  requiresConfirmation?: boolean;
  enabled?: boolean;
}

export interface ModuleRegistration {
  schemaVersion: 1;
  moduleId: string;
  names?: Partial<Record<Locale, string[]>>;
  definitions: Definition[];
}

export interface ContextSnapshot {
  schemaVersion: 1;
  workspaceId: string;
  locale: Locale;
  route?: string;
  modal?: string;
  focus?: string;
  selection?: { kind: string; id: string }[];
  items?: { kind: string; id: string; label: string }[];
  permissions?: string[];
  today?: string;
  revision: number;
}

export interface Stamp {
  workspaceId: string;
  graphRevision: number;
  contextRevision: number;
}

export type ParamValue =
  | { type: "number"; value: number }
  | { type: "date" | "enum" | "entity"; value: string }
  | { type: "bool"; value: boolean };

export type Intent =
  | { type: "navigation"; command: "back" | "forward" | "home" | "parent" }
  | {
      type: "invoke";
      targetId: string;
      moduleId: string;
      kind: Kind;
      params: Record<string, ParamValue>;
      instanceId?: string;
    };

export interface Candidate {
  targetId: string;
  requiresConfirmation: boolean;
  params?: Record<string, ParamValue>;
  missingParams?: string[];
  instanceIds?: string[];
}

/** What the user picked from a clarification. */
export interface Choice {
  targetId: string;
  params?: Record<string, ParamValue>;
  instanceId?: string;
}

export type Resolution = { stamp: Stamp } & (
  | {
      outcome: "resolved";
      intent: Intent;
      confirmation: "none" | "required";
      tier: "exact" | "fuzzy" | "chosen";
    }
  | {
      outcome: "clarify";
      reason: "ambiguous" | "partial" | "missingParameter" | "confirmRisky" | "semantic" | "uncertain";
      candidates: Candidate[];
    }
  | { outcome: "denied"; targetId: string; missingPermissions: string[] }
  | { outcome: "noMatch"; reason: "empty" | "tooLong" | "negated" | "multiStep" | "unrecognised" | "unsupportedContext" }
);

/** A component that is on screen. */
export interface Instance {
  instanceId: string;
  definitionId: string;
}

/** Why something resolved earlier no longer applies. */
export type Stale = "notResolved" | "workspace" | "graph" | "context" | "permission";

/** Why a choice does not answer a clarification. */
export type ChoiceError =
  | { code: "stale"; detail: Stale }
  /** Not a clarification, or it does not contain this target. */
  | { code: "notOffered" }
  /** Required parameters that neither the command nor the choice gives. */
  | { code: "missing"; detail: string[] }
  /** An unknown parameter, or a value that it does not allow. */
  | { code: "invalid"; detail: string }
  /** Several instances are mounted, or not the one that was chosen. */
  | { code: "instance" };
