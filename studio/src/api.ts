import type { Batch, DeploymentSpec, AlgorithmSpec, Operand } from "./commands";
export interface AlgorithmView {
  name: string;
  location: Position;
  source: string;
  algorithm: AlgorithmSpec;
  fragments: Record<
    string,
    { source: string; binding: string | null; ty: string | null }
  >;
}
export interface Context {
  operations: string[];
  references: Record<string, string>;
  variants: Record<string, string[]>;
  compatible: string[];
  expression_type: string | null;
}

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
export type Level = "logical" | "deployment" | "implementation";
export interface DeploymentView {
  location: Position;
  item: DeploymentSpec;
  custom_input: boolean;
}
export interface Project {
  deployment: DeploymentView[];
  buses: string[];
  algorithms: AlgorithmView[];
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
  context: (
    revision: number,
    file: string,
    algorithm: AlgorithmSpec,
    path: number[],
    index: number,
    expression?: Operand,
    expected?: string,
  ) =>
    request<Context>("context", {
      revision,
      cursor: { file, algorithm, path, index, expression, expected },
    }),
  diagram: (revision: number, view: AlgorithmView, flowchart: boolean) =>
    request<{ markdown: string }>("render", {
      revision,
      name: view.name,
      scenario: !!view.algorithm.scenario,
      flowchart,
    }),
  layout: () => request<Positions>("layout"),
  saveLayout: (revision: number, positions: Positions) =>
    request("layout", { revision, positions }),
  project: () => request<Project>("project"),
  revision: () => request<number>("revision"),
  check: (
    level: Level = "logical",
    revision?: number,
    sources?: Record<string, string>,
  ) => request<Project>("check", { level, revision, sources }),
  planSources: (
    revision: number,
    sources: Record<string, string>,
    level: Level,
  ) => request<Preview>("plan", { revision, sources, level }),
  impact: (revision: number, target: string) =>
    request<Impact>("impact", { revision, target }),
  plan: (revision: number, batch: Batch, level: Level = "logical") =>
    request<Preview>("plan", { revision, batch, level }),
  validate: (revision: number, batch: Batch) =>
    request("validate", { revision, batch }),
  apply: (id: number, allow_breaking: boolean) =>
    request<Project>("apply", { id, allow_breaking }),
};
