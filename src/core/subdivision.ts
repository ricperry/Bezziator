import type { ControlElementRef, EditablePath, BezziatorDocument, PathNode, SelectionState, Vec2 } from "./types";
import { clonePath, createId } from "./document";
import { parseRefKey, refKey } from "./refs";
import { add, lerp, subtract } from "./vec";

export type CubicPoints = {
  p0: Vec2;
  p1: Vec2;
  p2: Vec2;
  p3: Vec2;
};

export const cubicForSegment = (path: EditablePath, startIndex: number): CubicPoints => {
  const start = path.nodes[startIndex];
  const end = path.nodes[startIndex + 1] ?? (path.closed ? path.nodes[0] : undefined);
  if (!start || !end) {
    throw new Error("Segment index is out of range.");
  }
  return {
    p0: start.position,
    p1: add(start.position, start.handleOut),
    p2: add(end.position, end.handleIn),
    p3: end.position
  };
};

export const splitCubic = (cubic: CubicPoints, t: number): { left: CubicPoints; right: CubicPoints } => {
  const p01 = lerp(cubic.p0, cubic.p1, t);
  const p12 = lerp(cubic.p1, cubic.p2, t);
  const p23 = lerp(cubic.p2, cubic.p3, t);
  const p012 = lerp(p01, p12, t);
  const p123 = lerp(p12, p23, t);
  const p0123 = lerp(p012, p123, t);
  return {
    left: { p0: cubic.p0, p1: p01, p2: p012, p3: p0123 },
    right: { p0: p0123, p1: p123, p2: p23, p3: cubic.p3 }
  };
};

export const subdivideSegment = (path: EditablePath, startNodeId: string, cuts: number[]): EditablePath =>
  subdivideSegmentWithInsertedNodes(path, startNodeId, cuts).path;

export const subdivisionCuts = (newNodeCount: number): number[] => {
  const count = Math.max(1, Math.floor(newNodeCount));
  return Array.from({ length: count }, (_, index) => (index + 1) / (count + 1));
};

const subdivideSegmentWithInsertedNodes = (
  path: EditablePath,
  startNodeId: string,
  cuts: number[]
): { path: EditablePath; insertedNodes: PathNode[] } => {
  const updated = clonePath(path);
  const startIndex = updated.nodes.findIndex((node) => node.id === startNodeId);
  if (startIndex < 0) {
    return { path: updated, insertedNodes: [] };
  }
  const normalizedCuts = [...new Set(cuts.filter((cut) => cut > 0 && cut < 1))].sort((a, b) => a - b);
  if (normalizedCuts.length === 0) {
    return { path: updated, insertedNodes: [] };
  }
  const endIndex = startIndex + 1 < updated.nodes.length ? startIndex + 1 : 0;
  if (!updated.closed && endIndex === 0) {
    return { path: updated, insertedNodes: [] };
  }
  const start = updated.nodes[startIndex]!;
  const end = updated.nodes[endIndex]!;
  let remaining = cubicForSegment(updated, startIndex);
  let previousT = 0;
  const inserted: PathNode[] = [];
  normalizedCuts.forEach((absoluteT) => {
    const localT = (absoluteT - previousT) / (1 - previousT);
    const split = splitCubic(remaining, localT);
    const newNode = nodeFromSplit(split.left, split.right);
    inserted.push(newNode);
    if (inserted.length === 1) {
      start.handleOut = subtract(split.left.p1, split.left.p0);
    } else {
      inserted[inserted.length - 2]!.handleOut = subtract(split.left.p1, split.left.p0);
    }
    newNode.handleIn = subtract(split.left.p2, split.left.p3);
    remaining = split.right;
    previousT = absoluteT;
  });
  inserted.at(-1)!.handleOut = subtract(remaining.p1, remaining.p0);
  end.handleIn = subtract(remaining.p2, remaining.p3);
  const insertAt = startIndex + 1;
  if (endIndex === 0) {
    updated.nodes.push(...inserted);
  } else {
    updated.nodes.splice(insertAt, 0, ...inserted);
  }
  return { path: updated, insertedNodes: inserted };
};

export type SubdivisionResult = {
  document: BezziatorDocument;
  selection: SelectionState;
  changedCount: number;
};

export const subdivideSelection = (
  document: BezziatorDocument,
  selection: SelectionState,
  cuts: number[] = subdivisionCuts(1)
): SubdivisionResult => {
  const segmentsByPath = selectedSubdivisionSegments(document, selection);
  let changedCount = 0;
  const selected = new Set(selection.selected);
  let active = selection.active;
  const paths = document.paths.map((path) => {
    const startNodeIds = segmentsByPath.get(path.id);
    if (!startNodeIds || startNodeIds.size === 0) {
      return path;
    }
    let updated = path;
    startNodeIds.forEach((startNodeId) => {
      const result = subdivideSegmentWithInsertedNodes(updated, startNodeId, cuts);
      updated = result.path;
      if (result.insertedNodes.length > 0) {
        changedCount += 1;
      }
      result.insertedNodes.forEach((node) => {
        const anchorRef: ControlElementRef = { kind: "anchor", pathId: path.id, nodeId: node.id };
        const segmentRef: ControlElementRef = { kind: "segment", pathId: path.id, startNodeId: node.id };
        selected.add(refKey(anchorRef));
        selected.add(refKey(segmentRef));
        active = anchorRef;
      });
    });
    return updated;
  });
  return { document: { ...document, paths }, selection: { selected, active }, changedCount };
};

export const selectedSubdivisionSegments = (
  document: BezziatorDocument,
  selection: SelectionState
): Map<string, Set<string>> => {
  const refs = [...selection.selected].flatMap((key) => {
    const ref = parseRefKey(key);
    return ref ? [ref] : [];
  });
  const segmentsByPath = new Map<string, Set<string>>();
  refs.forEach((ref) => {
    if (ref.kind === "segment" && segmentExists(document, ref)) {
      addSegment(segmentsByPath, ref.pathId, ref.startNodeId);
    }
  });
  document.paths.forEach((path) => {
    const selectedAnchors = new Set(
      refs
        .filter((ref): ref is Extract<ControlElementRef, { kind: "anchor" }> =>
          ref.kind === "anchor" && ref.pathId === path.id
        )
        .map((ref) => ref.nodeId)
    );
    if (selectedAnchors.size < 2) {
      return;
    }
    path.nodes.forEach((node, index) => {
      const next = path.nodes[index + 1] ?? (path.closed ? path.nodes[0] : undefined);
      if (!next || !selectedAnchors.has(node.id) || !selectedAnchors.has(next.id)) {
        return;
      }
      addSegment(segmentsByPath, path.id, node.id);
    });
  });
  return segmentsByPath;
};

const addSegment = (segmentsByPath: Map<string, Set<string>>, pathId: string, startNodeId: string): void => {
  const existing = segmentsByPath.get(pathId);
  if (existing) {
    existing.add(startNodeId);
    return;
  }
  segmentsByPath.set(pathId, new Set([startNodeId]));
};

const segmentExists = (
  document: BezziatorDocument,
  ref: Extract<ControlElementRef, { kind: "segment" }>
): boolean => {
  const path = document.paths.find((candidate) => candidate.id === ref.pathId);
  if (!path) {
    return false;
  }
  const startIndex = path.nodes.findIndex((node) => node.id === ref.startNodeId);
  return startIndex >= 0 && (startIndex < path.nodes.length - 1 || path.closed);
};

const nodeFromSplit = (left: CubicPoints, right: CubicPoints): PathNode => ({
  id: createId("node"),
  position: left.p3,
  handleIn: subtract(left.p2, left.p3),
  handleOut: subtract(right.p1, right.p0),
  handleInBehavior: "free",
  handleOutBehavior: "free",
  pairConstraint: "smooth"
});
