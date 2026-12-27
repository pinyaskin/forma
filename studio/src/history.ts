import { computed, shallowRef } from "vue";
import type { Project } from "./api";

type Sources = Project["sources"];
type Change = { before: Sources; after: Sources };
function matches(change: Sources, snapshot: Sources) {
  return (
    Object.keys(change).length === Object.keys(snapshot).length &&
    Object.entries(change).every(([file, text]) => text === snapshot[file])
  );
}

// Only keep changed files. A new disk revision ends this browser's history.
export function useHistory() {
  const past = shallowRef<Change[]>([]);
  const future = shallowRef<Change[]>([]);
  function clear() {
    past.value = [];
    future.value = [];
  }
  function record(from: Project, to: Project) {
    if (!from.valid || from.revision + 1 !== to.revision) {
      clear();
      return;
    }
    const files = Object.keys(from.files).filter(
      (file) => from.sources[file] !== to.sources[file],
    );
    if (!files.length) return;
    const subset = (project: Project) =>
      Object.fromEntries(files.map((file) => [file, project.sources[file]]));
    const change = { before: subset(from), after: subset(to) };
    const previous = past.value.at(-1);
    const next = future.value.at(-1);
    if (previous && matches(previous.before, change.after)) {
      past.value = past.value.slice(0, -1);
      future.value = [...future.value, previous];
    } else if (next && matches(next.after, change.after)) {
      future.value = future.value.slice(0, -1);
      past.value = [...past.value, next];
    } else {
      past.value = [...past.value.slice(-19), change];
      future.value = [];
    }
  }
  return {
    clear,
    record,
    previous: computed(() => past.value.at(-1)?.before),
    next: computed(() => future.value.at(-1)?.after),
  };
}
