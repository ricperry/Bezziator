import { describe, expect, it } from "vitest";
import { falloffWeight } from "./proportional";
import { cubicForSegment, selectedSubdivisionSegments, splitCubic, subdivideSegment, subdivideSelection } from "./subdivision";
import { exportPathData, exportSvgDocument, importSvgPathData, importSvgPathElement } from "./svg";
import { makeTestDocument } from "./testUtils";
import { vecAlmostEqual } from "./vec";

describe("geometry and serialization", () => {
  it("subdivides a cubic exactly with De Casteljau", () => {
    const path = makeTestDocument().paths[0]!;
    const cubic = cubicForSegment(path, 0);
    const split = splitCubic(cubic, 0.5);
    const updated = subdivideSegment(path, "a", [0.5]);
    expect(vecAlmostEqual(updated.nodes[1]!.position, split.left.p3)).toBe(true);
  });

  it("supports multiple subdivision cuts", () => {
    const path = makeTestDocument().paths[0]!;
    const updated = subdivideSegment(path, "a", [0.25, 0.75]);
    expect(updated.nodes).toHaveLength(5);
  });

  it("subdivides the segment between two adjacent selected anchors", () => {
    const document = makeTestDocument();
    const result = subdivideSelection(document, {
      selected: new Set(["anchor:path:a", "anchor:path:b"]),
      active: { kind: "anchor", pathId: "path", nodeId: "b" }
    });
    expect(result.changedCount).toBe(1);
    expect(result.document.paths[0]!.nodes).toHaveLength(4);
    const insertedNodeId = result.document.paths[0]!.nodes[1]!.id;
    expect(insertedNodeId).not.toBe("b");
    expect(result.selection.selected.has(`anchor:path:${insertedNodeId}`)).toBe(true);
    expect(result.selection.selected.has(`segment:path:${insertedNodeId}`)).toBe(true);
    expect(result.selection.active).toEqual({ kind: "anchor", pathId: "path", nodeId: insertedNodeId });
  });

  it("subdivides every segment defined by multiple adjacent selected anchors", () => {
    const document = makeTestDocument();
    const result = subdivideSelection(document, {
      selected: new Set(["anchor:path:a", "anchor:path:b", "anchor:path:c"]),
      active: { kind: "anchor", pathId: "path", nodeId: "c" }
    });
    expect(result.changedCount).toBe(2);
    expect(result.document.paths[0]!.nodes).toHaveLength(5);
    const insertedNodeIds = result.document.paths[0]!.nodes
      .filter((node) => !["a", "b", "c"].includes(node.id))
      .map((node) => node.id);
    expect(insertedNodeIds).toHaveLength(2);
    insertedNodeIds.forEach((nodeId) => {
      expect(result.selection.selected.has(`anchor:path:${nodeId}`)).toBe(true);
      expect(result.selection.selected.has(`segment:path:${nodeId}`)).toBe(true);
    });
  });

  it("subdivides multiple selected segments without requiring adjacency", () => {
    const document = makeTestDocument();
    const result = subdivideSelection(document, {
      selected: new Set(["segment:path:a", "segment:path:b"]),
      active: { kind: "segment", pathId: "path", startNodeId: "b" }
    });
    expect(result.changedCount).toBe(2);
    expect(result.document.paths[0]!.nodes).toHaveLength(5);
    const insertedNodeIds = result.document.paths[0]!.nodes
      .filter((node) => !["a", "b", "c"].includes(node.id))
      .map((node) => node.id);
    insertedNodeIds.forEach((nodeId) => {
      expect(result.selection.selected.has(`anchor:path:${nodeId}`)).toBe(true);
      expect(result.selection.selected.has(`segment:path:${nodeId}`)).toBe(true);
    });
  });

  it("deduplicates overlapping anchor-defined and segment selections", () => {
    const document = makeTestDocument();
    const segments = selectedSubdivisionSegments(document, {
      selected: new Set(["segment:path:a", "anchor:path:a", "anchor:path:b"]),
      active: { kind: "segment", pathId: "path", startNodeId: "a" }
    });
    expect([...(segments.get("path") ?? [])]).toEqual(["a"]);
  });

  it("normalizes relative and quadratic imports to cubic export", () => {
    const [path] = importSvgPathData("m 0 0 q 30 60 60 0 l 20 0 z");
    expect(path?.closed).toBe(true);
    expect(exportPathData(path!)).toContain("C");
    expect(exportPathData(path!)).toContain("Z");
  });

  it("imports every path from a full SVG document", () => {
    const paths = importSvgPathElement(`
      <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">
        <path fill="none" d="M 0 0 L 10 0" />
        <path d='M 20 20 C 30 20 30 40 40 40' />
      </svg>
    `);

    expect(paths).toHaveLength(2);
    expect(exportPathData(paths[0]!)).toBe("M 0 0 L 10 0");
    expect(exportPathData(paths[1]!)).toContain("C");
  });

  it("exports only path geometry and excludes reference images", () => {
    const document = makeTestDocument();
    const output = exportSvgDocument(document);
    expect(output).toContain("<path");
    expect(output).not.toContain("data:image");
  });

  it("computes expected falloff weights", () => {
    expect(falloffWeight("constant", 10, 20)).toBe(1);
    expect(falloffWeight("linear", 10, 20)).toBe(0.5);
    expect(falloffWeight("smooth", 20, 20)).toBe(0);
  });
});
