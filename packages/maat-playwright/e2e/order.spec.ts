import type { Page } from "@playwright/test";
import { replayPaths } from "../src/replay";

const click = (id: string) => async (page: Page) => {
  await page.locator(`#${id}`).click();
};

replayPaths({
  machine: "e2e/order.json",
  start: async (page) => {
    await page.goto("/");
  },
  actions: {
    CHECKOUT: click("checkout"),
    PAY: click("pay"),
    DECLINE: click("decline"),
    RETRY: click("retry"),
    CANCEL: click("cancel"),
    SHIP: click("ship"),
    DELIVER: click("deliver"),
  },
  currentState: async (page) => (await page.locator("#app").getAttribute("data-state")) ?? "",
});
