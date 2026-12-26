import type { Definition, ModuleRegistration, ParamSpec } from "@qore/contracts";

type ValueOf<S extends ParamSpec> = S["type"] extends "number"
  ? number
  : S["type"] extends "bool"
    ? boolean
    : S extends { type: "enum"; values: { value: infer V }[] }
      ? V
      : string;

type Flat<T> = { [K in keyof T]: T[K] };

/** The parameters of a definition as its handler gets them. */
export type ParamsOf<D extends Definition> = D extends { params: infer P extends ParamSpec[] }
  ? Flat<
      {
        [S in P[number] as S extends { required: true } ? S["name"] : never]: ValueOf<S>;
      } & {
        [S in P[number] as S extends { required: true } ? never : S["name"]]?: ValueOf<S>;
      }
    >
  : Record<never, never>;

export interface Invocation<P> {
  params: P;
  /** The component that was meant, for definitions of that kind. */
  instanceId?: string;
}

export type Handler<P> = (invocation: Invocation<P>) => unknown;

/** A module as the host adds it: what can be said, and what happens then. */
export interface HostModule {
  readonly registration: ModuleRegistration;
  readonly handlers: ReadonlyMap<string, Handler<Record<string, unknown>>>;
}

/**
 * Puts a registration and one handler for each of its definitions together. The
 * types of the parameters come from the registration.
 */
export function defineModule<const R extends ModuleRegistration>(
  registration: R,
  handlers: {
    [I in R["definitions"][number]["id"]]: Handler<
      ParamsOf<Extract<R["definitions"][number], { id: I }>>
    >;
  },
): HostModule {
  const given = new Map(Object.entries<unknown>(handlers));
  const ids = registration.definitions.map((definition) => definition.id);
  for (const id of new Set([...ids, ...given.keys()])) {
    if (typeof given.get(id) !== "function") throw new TypeError(`${id} has no handler`);
    if (!ids.includes(id)) throw new TypeError(`${id} is not in the registration`);
  }
  return { registration, handlers: given as Map<string, Handler<Record<string, unknown>>> };
}
