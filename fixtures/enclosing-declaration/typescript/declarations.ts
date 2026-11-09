export abstract class Base {
  abstract run(): void;
}

export function* stream() {
  yield 1;
}

export function overload(value: string): string;
export function overload(value: number): number;
export function overload(value: unknown): unknown {
  return value;
}

declare function declared(): void;

module Legacy {
  export const x = 1;
}

declare module "x" {
  export const y: number;
}

const C = class {
  go() {
    return 1;
  }
};
