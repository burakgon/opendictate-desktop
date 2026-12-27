// Something the whole window shares, kept outside React because much of it changes many times a
// second. Only what is asked for causes a new rendering.

import { useSyncExternalStore } from "react";

export class Cell<T> {
  private heard = new Set<() => void>();
  constructor(public value: T) {}
  set(next: T | ((now: T) => T)) {
    const value = typeof next === "function" ? (next as (now: T) => T)(this.value) : next;
    if (Object.is(value, this.value)) return;
    this.value = value;
    this.heard.forEach((f) => f());
  }
  subscribe = (f: () => void) => {
    this.heard.add(f);
    return () => void this.heard.delete(f);
  };
  use(): T {
    return useSyncExternalStore(this.subscribe, () => this.value);
  }
}

export function useCell<T, R>(cell: Cell<T>, pick: (value: T) => R): R {
  return useSyncExternalStore(cell.subscribe, () => pick(cell.value));
}
