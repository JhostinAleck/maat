import { saveOrder } from "../infrastructure/order-repository";

export interface Order {
  id: string;
  total: number;
}

export function confirm(order: Order): Order {
  saveOrder(order);
  return order;
}
