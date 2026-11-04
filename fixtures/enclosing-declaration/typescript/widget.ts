export class Widget {
  constructor(private readonly id: string) {}

  @logged
  render(): string {
    return this.id;
  }

  get size(): number {
    return 1;
  }

  handle = () => {
    return 2;
  };
}
