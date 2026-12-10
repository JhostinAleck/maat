import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import type { PolicyChange } from "../generated/policy-edit-request";
import type { PolicyEditResult } from "../generated/policy-edit-result";
import type { PolicyView as Policy } from "../generated/policy-view";
import { LocaleProvider } from "../i18n/context";
import { PolicyView, type PolicyActions } from "./PolicyView";

const policy = (editable: boolean): Policy => ({
  file: ".maat/maat.toml",
  editable,
  rules: [
    {
      id: "architecture.layers",
      plugin: "architecture",
      requirement: "mandatory",
      locked: true,
      defined_by: "policies/organization.toml",
      last_changed_by: "policies/organization.toml",
      exceptions: [],
    },
    {
      id: "features.anchors",
      plugin: "features",
      requirement: "mandatory",
      locked: false,
      defined_by: "policies/organization.toml",
      last_changed_by: "policies/organization.toml",
      exceptions: [
        {
          paths: ["legacy/**"],
          reason: "migration",
          expires: "2027-01-31",
          source: ".maat/maat.toml",
          expired: false,
        },
      ],
    },
  ],
});

const result = (overrides: Partial<PolicyEditResult>): PolicyEditResult => ({
  valid: true,
  applied: false,
  errors: [],
  weakenings: [],
  descriptions: [],
  ...overrides,
});

function setup(editable: boolean, responses: PolicyEditResult[] = []) {
  const sent: [string, PolicyChange[]][] = [];
  const queue = [...responses];
  const next = (kind: string) => (changes: PolicyChange[]) => {
    sent.push([kind, changes]);
    const r = queue.shift();
    return r ? Promise.resolve(r) : Promise.reject(new Error("unexpected call"));
  };
  let applied = 0;
  const actions: PolicyActions = {
    preview: next("preview"),
    apply: next("apply"),
    applied: () => {
      applied += 1;
    },
  };
  render(
    <LocaleProvider locale="en">
      <PolicyView policy={policy(editable)} actions={actions} />
    </LocaleProvider>,
  );
  return { sent, applied: () => applied };
}

test("read-only mode shows the policy without controls", () => {
  setup(false);
  expect(screen.getByText(/maat ui --edit/)).toBeInTheDocument();
  expect(screen.queryByRole("combobox")).not.toBeInTheDocument();
  expect(screen.queryByRole("button")).not.toBeInTheDocument();
  expect(screen.getByText("legacy/**")).toBeInTheDocument();
  expect(screen.getByText("locked")).toBeInTheDocument();
});

test("lowering a rule previews the weakening, then applies", async () => {
  const { sent, applied } = setup(true, [
    result({ descriptions: ["rule `features.anchors` was lowered from Mandatory to Recommended"] }),
    result({ applied: true }),
  ]);
  expect(screen.queryByLabelText("Level architecture.layers")).not.toBeInTheDocument();
  const apply = screen.getByRole("button", { name: "Apply to .maat/maat.toml" });
  expect(apply).toBeDisabled();
  fireEvent.change(screen.getByLabelText("Level features.anchors"), {
    target: { value: "recommended" },
  });
  expect(screen.getByRole("status")).toHaveTextContent("1 pending change");
  fireEvent.click(screen.getByRole("button", { name: "Preview" }));
  expect(await screen.findByText(/will need approval in CI/)).toBeInTheDocument();
  expect(screen.getByText(/was lowered from Mandatory/)).toBeInTheDocument();
  fireEvent.click(apply);
  expect(await screen.findByText("Saved to .maat/maat.toml.")).toBeInTheDocument();
  expect(sent).toEqual([
    ["preview", [{ op: "set_requirement", rule: "features.anchors", requirement: "recommended" }]],
    ["apply", [{ op: "set_requirement", rule: "features.anchors", requirement: "recommended" }]],
  ]);
  expect(applied()).toBe(1);
});

test("exceptions are added from the form and invalid changes are explained", async () => {
  const { sent } = setup(true, [result({ valid: false, errors: ["the date is in the past"] })]);
  fireEvent.change(screen.getByLabelText("Paths (comma-separated globs)"), {
    target: { value: "a/**, b/**" },
  });
  fireEvent.change(screen.getByLabelText("Reason"), { target: { value: "spike" } });
  fireEvent.change(screen.getByLabelText("Expires"), { target: { value: "2027-02-01" } });
  fireEvent.click(screen.getByRole("button", { name: "Add" }));
  fireEvent.click(screen.getByRole("button", { name: "Preview" }));
  expect(await screen.findByText("the date is in the past")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Apply to .maat/maat.toml" })).toBeDisabled();
  expect(sent[0]?.[1]).toEqual([
    {
      op: "add_exception",
      rule: "features.anchors",
      paths: ["a/**", "b/**"],
      reason: "spike",
      expires: "2027-02-01",
    },
  ]);
  fireEvent.click(screen.getByRole("button", { name: "Discard" }));
  await waitFor(() => {
    expect(screen.getByRole("status")).toHaveTextContent("0 pending changes");
  });
});
