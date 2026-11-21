import { describe, expect, it } from "vitest";
import {
  boxSelect,
  connectedSelectionRefs,
  emptySelection,
  selectedControlPoints,
  selectOnly,
  selectShortestAnchorPath,
  toggleSelection
} from "./selection";
import { createNode, createPath } from "./document";
import { refKey } from "./refs";
import { editableControlPoints, hitTestControls } from "./hitTest";
import { everyNthSelection, patternedSelection, reversePathDirection } from "./patterns";
import { makeTestDocument } from "./testUtils";
import { vec } from "./vec";

describe("selection", () => {
  it("selects a handle without selecting its anchor", () => {
    const handle = { kind: "handle-out", pathId: "path", nodeId: "a" } as const;
    const selection = selectOnly(handle);
    expect(selection.selected.has(refKey(handle))).toBe(true);
    expect(selection.selected.has(refKey({ kind: "anchor", pathId: "path", nodeId: "a" }))).toBe(false);
  });

  it("selects incoming and outgoing handles independently", () => {
    const incoming = { kind: "handle-in", pathId: "path", nodeId: "b" } as const;
    const outgoing = { kind: "handle-out", pathId: "path", nodeId: "b" } as const;
    const selection = toggleSelection(toggleSelection(emptySelection(), incoming), outgoing);
    expect(selection.selected.has(refKey(incoming))).toBe(true);
    expect(selection.selected.has(refKey(outgoing))).toBe(true);
  });

  it("supports mixed anchor and handle selections", () => {
    const anchor = { kind: "anchor", pathId: "path", nodeId: "a" } as const;
    const handle = { kind: "handle-out", pathId: "path", nodeId: "b" } as const;
    const selection = toggleSelection(toggleSelection(emptySelection(), anchor), handle);
    expect(selection.selected).toEqual(new Set([refKey(anchor), refKey(handle)]));
  });

  it("uses both endpoint anchors as selected points for a segment", () => {
    const document = makeTestDocument();
    const points = selectedControlPoints(document, selectOnly({ kind: "segment", pathId: "path", startNodeId: "a" }));
    expect(points).toEqual([vec(0, 0), vec(90, 0)]);
  });

  it("expands an anchor to all connected anchors in its path", () => {
    const document = makeTestDocument();
    const refs = connectedSelectionRefs(document, { kind: "anchor", pathId: "path", nodeId: "b" });

    expect(refs.map(refKey)).toEqual(["anchor:path:a", "anchor:path:b", "anchor:path:c"]);
  });

  it("expands a handle to matching handle traits in its path", () => {
    const document = makeTestDocument();
    const incoming = connectedSelectionRefs(document, { kind: "handle-in", pathId: "path", nodeId: "b" });
    const outgoing = connectedSelectionRefs(document, { kind: "handle-out", pathId: "path", nodeId: "b" });

    expect(incoming.map(refKey)).toEqual(["handle-in:path:a", "handle-in:path:b", "handle-in:path:c"]);
    expect(outgoing.map(refKey)).toEqual(["handle-out:path:a", "handle-out:path:b", "handle-out:path:c"]);
  });

  it("expands an open segment to all connected segments in its path", () => {
    const document = makeTestDocument();
    const refs = connectedSelectionRefs(document, { kind: "segment", pathId: "path", startNodeId: "a" });

    expect(refs.map(refKey)).toEqual(["segment:path:a", "segment:path:b"]);
  });

  it("includes the closing segment when expanding a closed segment path", () => {
    const document = makeTestDocument();
    document.paths[0]!.closed = true;
    const refs = connectedSelectionRefs(document, { kind: "segment", pathId: "path", startNodeId: "a" });

    expect(refs.map(refKey)).toEqual(["segment:path:a", "segment:path:b", "segment:path:c"]);
  });

  it("does not expand paths for connected selection", () => {
    const document = makeTestDocument();
    const path = { kind: "path", pathId: "path" } as const;

    expect(connectedSelectionRefs(document, path)).toEqual([path]);
  });

  it("selects the inclusive anchor range between the active node and a ctrl-clicked node", () => {
    const document = makeTestDocument();
    const active = { kind: "anchor", pathId: "path", nodeId: "a" } as const;
    const target = { kind: "anchor", pathId: "path", nodeId: "c" } as const;
    const selection = selectShortestAnchorPath(document, selectOnly(active), target);

    expect([...selection.selected]).toEqual(["anchor:path:a", "anchor:path:b", "anchor:path:c"]);
    expect(selection.active).toEqual(target);
  });

  it("uses the shortest direction on closed paths", () => {
    const document = closedFiveNodeDocument();
    const active = { kind: "anchor", pathId: "closed", nodeId: "n0" } as const;
    const target = { kind: "anchor", pathId: "closed", nodeId: "n4" } as const;
    const selection = selectShortestAnchorPath(document, selectOnly(active), target);

    expect(selection.selected).toEqual(new Set(["anchor:closed:n0", "anchor:closed:n4"]));
    expect(selection.active).toEqual(target);
  });

  it("chains shortest anchor selection from the most recent ctrl-clicked node", () => {
    const document = closedFiveNodeDocument();
    const first = { kind: "anchor", pathId: "closed", nodeId: "n0" } as const;
    const second = { kind: "anchor", pathId: "closed", nodeId: "n4" } as const;
    const third = { kind: "anchor", pathId: "closed", nodeId: "n2" } as const;
    const initial = selectShortestAnchorPath(document, emptySelection(), first);
    const next = selectShortestAnchorPath(document, initial, second);
    const chained = selectShortestAnchorPath(document, next, third);

    expect(chained.selected).toEqual(
      new Set(["anchor:closed:n0", "anchor:closed:n4", "anchor:closed:n2", "anchor:closed:n3"])
    );
    expect(chained.active).toEqual(third);
  });

  it("box selects handles", () => {
    const document = makeTestDocument();
    const refs = boxSelect(editableControlPoints(document), vec(20, -10), vec(40, 10));
    expect(refs.map(refKey)).toContain("handle-out:path:a");
  });

  it("selects a node before a coincident zero handle", () => {
    const document = makeTestDocument();
    const hit = hitTestControls(document, vec(0, 0), 1, { selection: emptySelection() });
    expect(hit?.ref).toEqual({ kind: "anchor", pathId: "path", nodeId: "a" });
  });

  it("selects a node before another node's overlapping handle", () => {
    const document = makeTestDocument();
    document.paths[0]!.nodes[0]!.handleOut = vec(90, 0);

    const hit = hitTestControls(document, vec(90, 0), 1);

    expect(hit?.ref).toEqual({ kind: "anchor", pathId: "path", nodeId: "b" });
  });

  it("selects a node before multiple overlapping handles", () => {
    const document = makeTestDocument();
    document.paths[0]!.nodes[0]!.handleOut = vec(90, 0);
    document.paths[0]!.nodes[2]!.handleIn = vec(-90, -60);

    const hit = hitTestControls(document, vec(90, 0), 1);

    expect(hit?.ref).toEqual({ kind: "anchor", pathId: "path", nodeId: "b" });
  });

  it("cycles from the initially selected node through overlapping handles on repeated clicks", () => {
    const document = makeTestDocument();
    document.paths[0]!.nodes[0]!.handleOut = vec(90, 0);
    document.paths[0]!.nodes[2]!.handleIn = vec(-90, -60);
    const anchor = { kind: "anchor", pathId: "path", nodeId: "b" } as const;
    const incoming = { kind: "handle-in", pathId: "path", nodeId: "c" } as const;
    const outgoing = { kind: "handle-out", pathId: "path", nodeId: "a" } as const;

    expect(hitTestControls(document, vec(90, 0), 1, { selection: emptySelection() })?.ref).toEqual(anchor);
    expect(
      hitTestControls(document, vec(90, 0), 1, { selection: selectOnly(anchor), cycleFromActive: true })?.ref
    ).toEqual(incoming);
    expect(
      hitTestControls(document, vec(90, 0), 1, { selection: selectOnly(incoming), cycleFromActive: true })?.ref
    ).toEqual(outgoing);
    expect(
      hitTestControls(document, vec(90, 0), 1, { selection: selectOnly(outgoing), cycleFromActive: true })?.ref
    ).toEqual(anchor);
  });

  it("selects a handle where no node is present", () => {
    const document = makeTestDocument();
    const hit = hitTestControls(document, vec(30, 0), 1);

    expect(hit?.ref).toEqual({ kind: "handle-out", pathId: "path", nodeId: "a" });
  });

  it("returns to node-first selection after repeated-click cycling is reset", () => {
    const document = makeTestDocument();
    document.paths[0]!.nodes[0]!.handleOut = vec(90, 0);
    const anchor = { kind: "anchor", pathId: "path", nodeId: "b" } as const;
    const handle = { kind: "handle-out", pathId: "path", nodeId: "a" } as const;

    expect(
      hitTestControls(document, vec(90, 0), 1, { selection: selectOnly(anchor), cycleFromActive: true })?.ref
    ).toEqual(handle);
    expect(hitTestControls(document, vec(90, 0), 1, { selection: selectOnly(handle), cycleFromActive: false })?.ref).toEqual(
      anchor
    );
  });

  it("cycles through coincident zero handles on repeated node clicks", () => {
    const document = makeTestDocument();
    document.paths[0]!.nodes[0]!.handleOut = vec();
    const anchor = { kind: "anchor", pathId: "path", nodeId: "a" } as const;
    const incoming = { kind: "handle-in", pathId: "path", nodeId: "a" } as const;
    const outgoing = { kind: "handle-out", pathId: "path", nodeId: "a" } as const;

    expect(hitTestControls(document, vec(0, 0), 1, { selection: selectOnly(anchor), cycleFromActive: true })?.ref).toEqual(
      incoming
    );
    expect(
      hitTestControls(document, vec(0, 0), 1, { selection: selectOnly(incoming), cycleFromActive: true })?.ref
    ).toEqual(outgoing);
    expect(
      hitTestControls(document, vec(0, 0), 1, { selection: selectOnly(outgoing), cycleFromActive: true })?.ref
    ).toEqual(anchor);
  });

  it("creates patterned selections on open and closed paths", () => {
    const document = makeTestDocument();
    const path = document.paths[0]!;
    expect(patternedSelection(path, "incoming")).toHaveLength(3);
    path.closed = true;
    expect(everyNthSelection(path, "anchor", 2).map(refKey)).toEqual(["anchor:path:a", "anchor:path:c"]);
  });

  it("keeps deterministic order after path reversal", () => {
    const path = makeTestDocument().paths[0]!;
    const reversed = reversePathDirection(path);
    expect(everyNthSelection(reversed, "anchor", 1).map((ref) => "nodeId" in ref ? ref.nodeId : "")).toEqual([
      "c",
      "b",
      "a"
    ]);
  });
});

const closedFiveNodeDocument = () => {
  const nodes = [0, 1, 2, 3, 4].map((index) => {
    const node = createNode(vec(index * 10, 0));
    node.id = `n${index}`;
    return node;
  });
  const path = createPath(nodes, true);
  path.id = "closed";
  return {
    ...makeTestDocument(),
    paths: [path]
  };
};
