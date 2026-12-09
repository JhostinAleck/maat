import { createActor, createMachine } from "xstate";
import machineConfig from "../order.json";
import { configuration, maatInspector } from "../../src/trace";

const actor = createActor(createMachine(machineConfig as never), { inspect: maatInspector() });
const app = document.getElementById("app");

actor.subscribe((snapshot) => {
  app?.setAttribute("data-state", configuration(snapshot.value));
});
actor.start();

const buttons: Record<string, string> = {
  checkout: "CHECKOUT",
  pay: "PAY",
  decline: "DECLINE",
  retry: "RETRY",
  cancel: "CANCEL",
  ship: "SHIP",
  deliver: "DELIVER",
};
for (const [id, type] of Object.entries(buttons)) {
  document.getElementById(id)?.addEventListener("click", () => {
    actor.send({ type });
  });
}
