import { describe, expect, it } from "vitest";
import { createNode, createPath } from "./document";
import { refKey } from "./refs";
import { applyTopologyOperation, beginEndpointExtrude, beginExtrude } from "./topology";
import type { SelectionState } from "./types";
import { makeTestDocument } from "./testUtils";
import { length, normalize, subtract, vec, vecAlmostEqual } from "./vec";

const selection = (...keys: string[]): SelectionState => ({
  selected: new Set(keys),
  active: null
});

describe("topology operations", () => {
  it("begins endpoint extrusion by duplicating the endpoint in place", () => {
    const document = makeTestDocument();
    const result = beginEndpointExtrude(
      document,
      selection(refKey({ kind: "anchor", pathId: "path", nodeId: "c" }))
    );
    expect(result.changedCount).toBe(1);
    expect(result.document.paths[0]!.nodes).toHaveLength(4);
    expect(result.document.paths[0]!.nodes.at(-1)!.position).toEqual({ x: 180, y: 60 });
    expect(result.startPoint).toEqual({ x: 180, y: 60 });
    expect(result.selection.selected.size).toBe(1);
  });

  it("begins multi-node extrusion as a closed duplicate strip", () => {
    const document = makeTestDocument();
    const result = beginExtrude(
      document,
      selection(
        refKey({ kind: "anchor", pathId: "path", nodeId: "a" }),
        refKey({ kind: "anchor", pathId: "path", nodeId: "b" }),
        refKey({ kind: "anchor", pathId: "path", nodeId: "c" })
      )
    );

    expect(result.changedCount).toBe(3);
    expect(result.document.paths).toHaveLength(2);
    expect(result.document.paths[0]!.nodes.map((node) => node.id)).toEqual(["a", "b", "c"]);
    const extruded = result.document.paths[1]!;
    expect(extruded.closed).toBe(true);
    expect(extruded.nodes.map((node) => node.position)).toEqual([
      vec(0, 0),
      vec(90, 0),
      vec(180, 60),
      vec(180, 60),
      vec(90, 0),
      vec(0, 0)
    ]);
    expect(extruded.nodes[2]!.handleOut).toEqual(vec());
    expect(extruded.nodes[2]!.handleOutBehavior).toBe("vector");
    expect(extruded.nodes[3]!.handleIn).toEqual(vec());
    expect(extruded.nodes[3]!.handleInBehavior).toBe("vector");
    expect(extruded.nodes[5]!.handleOut).toEqual(vec());
    expect(extruded.nodes[5]!.handleOutBehavior).toBe("vector");
    expect(extruded.nodes[0]!.handleIn).toEqual(vec());
    expect(extruded.nodes[0]!.handleInBehavior).toBe("vector");
    expect(extruded.nodes[3]!.handleOut).toEqual(vec(-30, -20));
    expect(extruded.nodes[5]!.handleIn).toEqual(vec(30, 0));
    expect(result.selection.selected.size).toBe(3);
    expect([...result.selection.selected]).toEqual(
      extruded.nodes.slice(3).map((node) => refKey({ kind: "anchor", pathId: extruded.id, nodeId: node.id }))
    );
  });

  it("extrudes disconnected selected nodes as separate straight line paths", () => {
    const document = makeTestDocument();
    const result = beginExtrude(
      document,
      selection(
        refKey({ kind: "anchor", pathId: "path", nodeId: "a" }),
        refKey({ kind: "anchor", pathId: "path", nodeId: "c" })
      )
    );

    expect(result.changedCount).toBe(2);
    expect(result.document.paths).toHaveLength(3);
    const firstLine = result.document.paths[1]!;
    const secondLine = result.document.paths[2]!;
    expect(firstLine.closed).toBe(false);
    expect(secondLine.closed).toBe(false);
    expect(firstLine.nodes.map((node) => node.position)).toEqual([vec(0, 0), vec(0, 0)]);
    expect(secondLine.nodes.map((node) => node.position)).toEqual([vec(180, 60), vec(180, 60)]);
    expect(firstLine.nodes[0]!.handleOutBehavior).toBe("vector");
    expect(firstLine.nodes[1]!.handleInBehavior).toBe("vector");
    expect(secondLine.nodes[0]!.handleOutBehavior).toBe("vector");
    expect(secondLine.nodes[1]!.handleInBehavior).toBe("vector");
    expect([...result.selection.selected]).toEqual([
      refKey({ kind: "anchor", pathId: firstLine.id, nodeId: firstLine.nodes[1]!.id }),
      refKey({ kind: "anchor", pathId: secondLine.id, nodeId: secondLine.nodes[1]!.id })
    ]);
  });

  it("deletes a selected node", () => {
    const document = makeTestDocument();
    const result = applyTopologyOperation(
      document,
      selection(refKey({ kind: "anchor", pathId: "path", nodeId: "b" })),
      "delete-selection"
    );
    expect(result.changedCount).toBe(1);
    expect(result.document.paths[0]!.nodes.map((node) => node.id)).toEqual(["a", "c"]);
  });

  it("fits adjacent handle magnitudes when deleting a middle node", () => {
    const a = createNode(vec(0, 0));
    const b = createNode(vec(50, 0));
    const c = createNode(vec(100, 0));
    a.id = "a";
    b.id = "b";
    c.id = "c";
    a.handleOut = vec(50 / 3, 0);
    b.handleIn = vec(-50 / 3, 0);
    b.handleOut = vec(50 / 3, 0);
    c.handleIn = vec(-50 / 3, 0);
    const path = createPath([a, b, c], false);
    path.id = "path";
    const result = applyTopologyOperation(
      { ...makeTestDocument(), paths: [path] },
      selection(refKey({ kind: "anchor", pathId: "path", nodeId: "b" })),
      "delete-selection"
    );
    const [start, end] = result.document.paths[0]!.nodes;
    expect(start!.position).toEqual(vec(0, 0));
    expect(end!.position).toEqual(vec(100, 0));
    expect(start!.handleOut.x).toBeCloseTo(100 / 3, 5);
    expect(start!.handleOut.y).toBeCloseTo(0, 5);
    expect(end!.handleIn.x).toBeCloseTo(-100 / 3, 5);
    expect(end!.handleIn.y).toBeCloseTo(0, 5);
  });

  it("fits across multiple deleted adjacent nodes in one operation", () => {
    const a = createNode(vec(0, 0));
    const b = createNode(vec(50, 0));
    const c = createNode(vec(100, 0));
    const d = createNode(vec(150, 0));
    a.id = "a";
    b.id = "b";
    c.id = "c";
    d.id = "d";
    a.handleOut = vec(50 / 3, 0);
    b.handleIn = vec(-50 / 3, 0);
    b.handleOut = vec(50 / 3, 0);
    c.handleIn = vec(-50 / 3, 0);
    c.handleOut = vec(50 / 3, 0);
    d.handleIn = vec(-50 / 3, 0);
    const path = createPath([a, b, c, d], false);
    path.id = "path";
    const result = applyTopologyOperation(
      { ...makeTestDocument(), paths: [path] },
      selection(
        refKey({ kind: "anchor", pathId: "path", nodeId: "b" }),
        refKey({ kind: "anchor", pathId: "path", nodeId: "c" })
      ),
      "delete-selection"
    );
    const [start, end] = result.document.paths[0]!.nodes;
    expect(result.changedCount).toBe(2);
    expect(result.document.paths[0]!.nodes.map((node) => node.id)).toEqual(["a", "d"]);
    expect(start!.handleOut.x).toBeCloseTo(50, 5);
    expect(start!.handleOut.y).toBeCloseTo(0, 5);
    expect(end!.handleIn.x).toBeCloseTo(-50, 5);
    expect(end!.handleIn.y).toBeCloseTo(0, 5);
  });

  it("infers useful fit directions for zero-length free handles adjacent to a deleted node", () => {
    const a = createNode(vec(0, 0));
    const b = createNode(vec(50, 50));
    const c = createNode(vec(100, 0));
    a.id = "a";
    b.id = "b";
    c.id = "c";
    a.handleOut = vec();
    b.handleIn = vec(-20, 0);
    b.handleOut = vec(20, 0);
    c.handleIn = vec();
    const path = createPath([a, b, c], false);
    path.id = "path";
    const result = applyTopologyOperation(
      { ...makeTestDocument(), paths: [path] },
      selection(refKey({ kind: "anchor", pathId: "path", nodeId: "b" })),
      "delete-selection"
    );
    const [start, end] = result.document.paths[0]!.nodes;
    expect(length(start!.handleOut)).toBeGreaterThan(0);
    expect(length(end!.handleIn)).toBeGreaterThan(0);
    expect(vecAlmostEqual(normalize(start!.handleOut), normalize(subtract(b.position, a.position)))).toBe(true);
    expect(vecAlmostEqual(normalize(end!.handleIn), normalize(subtract(b.position, c.position)))).toBe(true);
  });

  it("preserves adjacent node positions and handle angles when fitting a deleted node", () => {
    const document = makeTestDocument();
    const originalStart = document.paths[0]!.nodes[0]!;
    const originalEnd = document.paths[0]!.nodes[2]!;
    const originalStartDirection = normalize(originalStart.handleOut);
    const originalEndDirection = normalize(originalEnd.handleIn);
    const result = applyTopologyOperation(
      document,
      selection(refKey({ kind: "anchor", pathId: "path", nodeId: "b" })),
      "delete-selection"
    );
    const [start, end] = result.document.paths[0]!.nodes;
    expect(start!.position).toEqual(originalStart.position);
    expect(end!.position).toEqual(originalEnd.position);
    expect(vecAlmostEqual(normalize(start!.handleOut), originalStartDirection)).toBe(true);
    expect(vecAlmostEqual(normalize(end!.handleIn), originalEndDirection)).toBe(true);
    expect(length(start!.handleOut)).not.toBeCloseTo(length(originalStart.handleOut), 5);
    expect(length(end!.handleIn)).not.toBeCloseTo(length(originalEnd.handleIn), 5);
  });

  it("deletes a selected segment by removing the connection", () => {
    const document = makeTestDocument();
    const result = applyTopologyOperation(
      document,
      selection(refKey({ kind: "segment", pathId: "path", startNodeId: "a" })),
      "delete-selection"
    );
    expect(result.changedCount).toBe(1);
    expect(result.document.paths).toHaveLength(1);
    expect(result.document.paths[0]!.nodes.map((node) => node.id)).toEqual(["b", "c"]);
  });

  it("collapses selected handles without changing handle behavior or node type", () => {
    const document = makeTestDocument();
    const node = document.paths[0]!.nodes[1]!;
    node.handleOutBehavior = "auto";
    node.pairConstraint = "smooth";
    const result = applyTopologyOperation(
      document,
      selection(refKey({ kind: "handle-out", pathId: "path", nodeId: "b" })),
      "delete-selection"
    );
    const updatedNode = result.document.paths[0]!.nodes[1]!;
    expect(result.changedCount).toBe(1);
    expect(updatedNode.handleOut).toEqual({ x: 0, y: 0 });
    expect(updatedNode.handleOutBehavior).toBe("auto");
    expect(updatedNode.pairConstraint).toBe("smooth");
    expect(result.document.paths[0]!.nodes.map((candidate) => candidate.id)).toEqual(["a", "b", "c"]);
  });

  it("closes an affected open path", () => {
    const document = makeTestDocument();
    const result = applyTopologyOperation(
      document,
      selection(refKey({ kind: "anchor", pathId: "path", nodeId: "b" })),
      "close-path"
    );
    expect(result.changedCount).toBe(1);
    expect(result.document.paths[0]!.closed).toBe(true);
  });

  it("joins two selected endpoints from different paths with a new segment", () => {
    const document = makeTestDocument();
    const d = createNode(vec(300, 60));
    const e = createNode(vec(390, 60));
    d.id = "d";
    e.id = "e";
    const secondPath = createPath([d, e], false);
    secondPath.id = "second";
    document.paths.push(secondPath);

    const result = applyTopologyOperation(
      document,
      selection(
        refKey({ kind: "anchor", pathId: "path", nodeId: "c" }),
        refKey({ kind: "anchor", pathId: "second", nodeId: "d" })
      ),
      "close-path"
    );

    expect(result.changedCount).toBe(1);
    expect(result.document.paths).toHaveLength(1);
    expect(result.document.paths[0]!.closed).toBe(false);
    expect(result.document.paths[0]!.nodes.map((node) => node.id)).toEqual(["a", "b", "c", "d", "e"]);
    expect(result.document.paths[0]!.nodes[2]!.handleOut).toEqual({ x: 40, y: 0 });
    expect(result.document.paths[0]!.nodes[3]!.handleIn).toEqual({ x: -40, y: 0 });
    expect([...result.selection.selected]).toEqual([refKey({ kind: "segment", pathId: "path", startNodeId: "c" })]);
  });

  it("preserves nonzero outgoing endpoint handles when joining paths", () => {
    const document = makeTestDocument();
    document.paths[0]!.nodes[2]!.handleOut = vec(25, -30);
    document.paths[0]!.nodes[2]!.handleOutBehavior = "free";
    const d = createNode(vec(300, 60));
    const e = createNode(vec(390, 60));
    d.id = "d";
    e.id = "e";
    d.handleIn = vec(-15, 40);
    d.handleInBehavior = "free";
    const secondPath = createPath([d, e], false);
    secondPath.id = "second";
    document.paths.push(secondPath);

    const result = applyTopologyOperation(
      document,
      selection(
        refKey({ kind: "anchor", pathId: "path", nodeId: "c" }),
        refKey({ kind: "anchor", pathId: "second", nodeId: "d" })
      ),
      "close-path"
    );

    expect(result.changedCount).toBe(1);
    expect(result.document.paths[0]!.nodes.map((node) => node.id)).toEqual(["a", "b", "c", "d", "e"]);
    expect(result.document.paths[0]!.nodes[2]!.handleOut).toEqual({ x: 25, y: -30 });
    expect(result.document.paths[0]!.nodes[2]!.handleOutBehavior).toBe("free");
    expect(result.document.paths[0]!.nodes[3]!.handleIn).toEqual({ x: -15, y: 40 });
    expect(result.document.paths[0]!.nodes[3]!.handleInBehavior).toBe("free");
  });

  it("orients paths before joining selected endpoints", () => {
    const document = makeTestDocument();
    const d = createNode(vec(300, 60));
    const e = createNode(vec(390, 60));
    d.id = "d";
    e.id = "e";
    const secondPath = createPath([d, e], false);
    secondPath.id = "second";
    document.paths.push(secondPath);

    const result = applyTopologyOperation(
      document,
      selection(
        refKey({ kind: "anchor", pathId: "path", nodeId: "a" }),
        refKey({ kind: "anchor", pathId: "second", nodeId: "e" })
      ),
      "close-path"
    );

    expect(result.document.paths[0]!.nodes.map((node) => node.id)).toEqual(["c", "b", "a", "e", "d"]);
  });

  it("merges selected nodes at their median", () => {
    const document = makeTestDocument();
    const result = applyTopologyOperation(
      document,
      selection(
        refKey({ kind: "anchor", pathId: "path", nodeId: "a" }),
        refKey({ kind: "anchor", pathId: "path", nodeId: "c" })
      ),
      "merge-nodes"
    );
    expect(result.changedCount).toBe(1);
    expect(result.document.paths[0]!.nodes).toHaveLength(2);
    expect(result.document.paths[0]!.nodes[0]!.position).toEqual({ x: 90, y: 30 });
  });

  it("breaks an open path at a selected interior node", () => {
    const document = makeTestDocument();
    const result = applyTopologyOperation(
      document,
      selection(refKey({ kind: "anchor", pathId: "path", nodeId: "b" })),
      "break-path"
    );
    expect(result.changedCount).toBe(1);
    expect(result.document.paths).toHaveLength(2);
    expect(result.document.paths.map((path) => path.nodes.map((node) => node.id))).toEqual([
      ["a", "b"],
      ["b", "c"]
    ]);
  });

  it("breaks a closed path at a selected segment into an open path", () => {
    const document = makeTestDocument();
    document.paths[0]!.closed = true;
    const result = applyTopologyOperation(
      document,
      selection(refKey({ kind: "segment", pathId: "path", startNodeId: "b" })),
      "break-path"
    );
    expect(result.changedCount).toBe(1);
    expect(result.document.paths[0]!.closed).toBe(false);
    expect(result.document.paths[0]!.nodes.map((node) => node.id)).toEqual(["c", "a", "b"]);
  });
});
