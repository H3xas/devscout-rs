class C {
  constructor /* static get set async */ () {
    const marker = "static get set async";
  }
  static constructor() {}
  get constructor() { return 1; }
  set constructor(value) {}
  ["constructor"]() {}
  get value() { return "constructor"; }
  static run() {}
}
const handlers = { constructor() {} };
interface I { constructor(): void; }
type T = { constructor(): void };
