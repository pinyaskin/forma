import type { Command, TypeSpec } from "./commands";

export type Action =
  Exclude<Command["kind"], "save_algorithm" | "save_deployment"> | "impact";
export const titles: Record<Action, string> = {
  add_module: "Новый модуль",
  rename_module: "Переименование модуля",
  add_operation: "Новая операция",
  set_signature: "Сигнатура операции",
  add_entity: "Новая сущность",
  add_field: "Новое поле",
  set_field: "Изменение типа",
  rename_entity: "Переименование сущности",
  rename_field: "Переименование поля",
  remove_entity: "Удаление сущности",
  remove_field: "Удаление поля",
  impact: "Зависимости",
};
export const short = (name: string) => name.split(".").pop()!;
export const base = (path: string) => path.split(/[\\/]/).pop()!;
export const primitives = [
  "string",
  "long",
  "decimal",
  "bool",
  "date",
  "datetime",
] as const;
export function fieldType(value = "string") {
  return {
    name: short(value.replaceAll("list[", "").replace(/[\]?]/g, "")),
    depth: value.split("list[").length - 1,
    optional: value.endsWith("?"),
  };
}
export type FieldType = ReturnType<typeof fieldType>;
export function spec(type: FieldType): TypeSpec {
  const builtin = primitives.find((t) => t === type.name);
  let result: TypeSpec = builtin
    ? { kind: builtin }
    : { kind: "named", name: type.name };
  for (let i = 0; i < type.depth; i++) result = { kind: "list", item: result };
  return type.optional ? { kind: "optional", item: result } : result;
}
