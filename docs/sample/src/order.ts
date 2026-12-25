export interface Order {
  id: string;
}

export function newOrder(id: string): Order {
  return { id };
}
