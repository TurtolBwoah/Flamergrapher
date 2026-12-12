export class Profile {
  constructor(title?: string, rootName?: string);
  title: string;
  /** Wall-clock nanoseconds of the run; defaults to time since construction. */
  wallNs: number | null;
  setRootName(name: string): void;
  category(name: string): number;
  child(parent: number, name: string): number;
  add(node: number, ns: number | bigint, steps?: number | bigint, propagate?: boolean): void;
  addStack(path: string[], ns: number | bigint, steps?: number | bigint): number;
  setDetail(node: number, detail: string): void;
  setCategory(node: number, category: number | string): void;
  begin(name: string): void;
  end(): void;
  span<T>(name: string, fn: () => T): T;
  toBytes(): Uint8Array;
  write(path: string): Promise<void>;
}
