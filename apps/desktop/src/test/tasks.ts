import type { Task } from "../lib/types";

/** A task with only what a test names. */
export const task = (id: string, more: Partial<Task> = {}): Task => ({ id, title: id, priority: "p4", spent_min: 0, ...more });

/** A stand-in for the browser's drag data, which the test window does not make. */
export function drag() {
  const data: Record<string, string> = {};
  return {
    get types() {
      return Object.keys(data);
    },
    setData: (type: string, value: string) => (data[type] = value),
    getData: (type: string) => data[type] ?? "",
    effectAllowed: "all",
  };
}
