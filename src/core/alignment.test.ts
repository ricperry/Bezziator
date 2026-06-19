import { describe, expect, it } from "vitest";
import { applyAlignmentOperation, alignPointForRef } from "./alignment";
import { refKey } from "./refs";
import { makeTestDocument } from "./testUtils";
import type { SelectionState } from "./types";
import { vec } from "./vec";

const selection = (activeKey: string, ...keys: string[]): SelectionState => {
  const selected = new Set([activeKey, ...keys]);
  const activeParts = activeKey.split(":");
  const active =
    activeParts[0] === "anchor" && activeParts[1] && activeParts[2]
      ? { kind: "anchor" as const, pathId: activeParts[1], nodeId: activeParts[2] }
      : null;
  return { selected, active };
};

describe("alignment operations", () => {
  it("aligns selected anchors in X to the active anchor", () => {
    const document = makeTestDocument();
    const result = applyAlignmentOperation(
      document,
      selection(
        refKey({ kind: "anchor", pathId: "path", nodeId: "b" }),
        refKey({ kind: "anchor", pathId: "path", nodeId: "a" }),
        refKey({ kind: "anchor", pathId: "path", nodeId: "c" })
      ),
      "align-x"
    );
    expect(result.document.paths[0]!.nodes.map((node) => node.position.x)).toEqual([90, 90, 90]);
  });

  it("aligns selected anchors in Y to the active anchor", () => {
    const document = makeTestDocument();
    const result = applyAlignmentOperation(
      document,
      selection(
        refKey({ kind: "anchor", pathId: "path", nodeId: "c" }),
        refKey({ kind: "anchor", pathId: "path", nodeId: "a" }),
        refKey({ kind: "anchor", pathId: "path", nodeId: "b" })
      ),
      "align-y"
    );
    expect(result.document.paths[0]!.nodes.map((node) => node.position.y)).toEqual([60, 60, 60]);
  });

  it("evenly spaces selected anchors in X within their current bounds", () => {
    const document = makeTestDocument();
    document.paths[0]!.nodes[1]!.position = vec(30, 0);
    const result = applyAlignmentOperation(
      document,
      selection(
        refKey({ kind: "anchor", pathId: "path", nodeId: "a" }),
        refKey({ kind: "anchor", pathId: "path", nodeId: "b" }),
        refKey({ kind: "anchor", pathId: "path", nodeId: "c" })
      ),
      "space-x"
    );
    expect(result.document.paths[0]!.nodes.map((node) => node.position.x)).toEqual([0, 90, 180]);
  });

  it("randomly distributes selected anchors within their current Y bounds", () => {
    const document = makeTestDocument();
    const result = applyAlignmentOperation(
      document,
      selection(
        refKey({ kind: "anchor", pathId: "path", nodeId: "a" }),
        refKey({ kind: "anchor", pathId: "path", nodeId: "b" }),
        refKey({ kind: "anchor", pathId: "path", nodeId: "c" })
      ),
      "random-y",
      () => 0.5
    );
    expect(result.document.paths[0]!.nodes.map((node) => node.position.y)).toEqual([30, 30, 30]);
  });

  it("moves selected handle endpoints and converts edited handles to free", () => {
    const document = makeTestDocument();
    document.paths[0]!.nodes[1]!.handleOutBehavior = "auto";
    const firstHandleRef = { kind: "handle-out" as const, pathId: "path", nodeId: "a" };
    const secondHandleRef = { kind: "handle-out" as const, pathId: "path", nodeId: "b" };
    const result = applyAlignmentOperation(
      document,
      { selected: new Set([refKey(firstHandleRef), refKey(secondHandleRef)]), active: null },
      "align-y"
    );
    expect(alignPointForRef(result.document, firstHandleRef)?.y).toBe(10);
    expect(alignPointForRef(result.document, secondHandleRef)?.y).toBe(10);
    expect(result.document.paths[0]!.nodes[1]!.handleOutBehavior).toBe("free");
  });
});
