import type { Batch } from "./commands";

export interface Position {
  file: string;
  line: number;
  column: number;
}
interface Diagnostic extends Position {
  code: string;
  message: string;
  related: Position[];
}
export interface Impact {
  references: [string, Position][];
  consumers: { name: string; location: Position }[];
}
export interface Entity {
  name: string;
  location: Position;
  fields: Record<string, string>;
}
export interface Parameter {
  name: string;
  ty: string;
}
export interface Operation {
  name: string;
  location: Position;
  signature: { input: Parameter[]; output: Parameter[] } | null;
}
export interface Module {
  name: string;
  location: Position;
  operations: Operation[];
}
export interface Call {
  caller: string | null;
  callee: string;
  context: string;
  location: Position;
}
export type Positions = Record<string, { x: number; y: number }>;
export interface Project {
  architecture: { modules: Module[]; calls: Call[] };
  strict: boolean;
  revision: number;
  project: string;
  files: Record<string, string>;
  sources: Record<string, string>;
  entities: Entity[];
  types: string[];
  diagnostics: Diagnostic[];
  valid: boolean;
}
export interface Preview {
  id: number;
  sources: Record<string, string>;
  changes: {
    diff: string;
    breaking: boolean;
    comparison: string[];
    diagnostics: Diagnostic[];
  };
}

if (location.hash) {
  sessionStorage.setItem("forma", location.hash.slice(1));
  history.replaceState(null, "", "/");
}

async function request<T>(path: string, body?: unknown): Promise<T> {
  const result = await fetch("/api/" + path, {
    method: body ? "POST" : "GET",
    headers: {
      "X-Forma-Token": sessionStorage.getItem("forma") ?? "",
      "Content-Type": "application/json",
    },
    body: JSON.stringify(body),
  });
  if (result.status === 403)
    throw Error("Откройте ссылку из терминала Forma Studio.");
  if (!result.ok) throw Error(await result.text());
  return result.json();
}

export const api = {
  layout: () => request<Positions>("layout"),
  saveLayout: (revision: number, positions: Positions) =>
    request("layout", { revision, positions }),
  project: () => request<Project>("project"),
  check: () => request<Project>("check", {}),
  impact: (revision: number, target: string) =>
    request<Impact>("impact", { revision, target }),
  plan: (revision: number, batch: Batch) =>
    request<Preview>("plan", { revision, batch }),
  apply: (id: number, allow_breaking: boolean) =>
    request<Project>("apply", { id, allow_breaking }),
};
