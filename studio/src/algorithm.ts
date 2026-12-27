import type { Operand, StepSpec } from "./commands";
import type { Project } from "./api";
export interface Slot {
  path: number[];
  index: number;
}
export function list(steps: StepSpec[], path: number[]): StepSpec[] {
  for (let i = 0; i < path.length; i += 2) {
    const parent = steps[path[i]];
    if (parent.kind === "match") steps = parent.arms[path[i + 1]].steps;
    else if (parent.kind === "when") steps = parent.body;
    else throw Error("Позиция шага устарела");
  }
  return steps;
}
export function locked(step: StepSpec): boolean {
  return (
    step.kind === "original" ||
    (step.kind === "when" && step.body.some(locked)) ||
    (step.kind === "match" && step.arms.some((a) => a.steps.some(locked)))
  );
}
export function catalog(model: Project) {
  return model.architecture.modules.flatMap((m) =>
    m.operations.map((o) => ({ ...o, key: m.name + "." + o.name })),
  );
}
export const labels = {
  call: "Вызов",
  let: "Переменная",
  match: "Выбор варианта",
  when: "Условие",
  return: "Возврат",
  original: "Только чтение",
};
export const kinds = {
  reference: "Значение",
  present: "Задано",
  missing: "Отсутствует",
  not: "Отрицание",
  string: "Строка",
  number: "Число",
  bool: "Логическое",
  variant: "Вариант",
  null: "Пустое значение",
};
export function show(v: Operand) {
  switch (v.kind) {
    case "reference":
    case "bool":
    case "number":
    case "variant":
      return v.value;
    case "string":
      return "«" + v.value + "»";
    case "null":
      return "null";
    default:
      return kinds[v.kind] + " · " + v.value;
  }
}
export function summary(s: StepSpec) {
  switch (s.kind) {
    case "call":
      return (
        (s.result ? s.result + " ← " : "") +
        s.operation +
        (s.result ? "(" + s.args.map(show).join(", ") + ")" : "")
      );
    case "let":
      return s.name + " ← " + show(s.value);
    case "when":
      return show(s.condition);
    case "return":
      return (
        s.fields.map((f) => f.name + " ← " + show(f.value)).join(", ") ||
        "Без данных"
      );
    case "match":
      return s.reference;
  }
}
