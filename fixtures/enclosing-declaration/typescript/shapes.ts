export namespace Ship {
  export const name = "ship";
}

export interface Hull {
  seal(): void;
}

export enum Deck {
  Main,
}

export type Load = string;

export default function () {
  return 1;
}
