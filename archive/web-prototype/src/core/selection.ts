import type { ControlElementRef, EditablePath, BezziatorDocument, SelectionState, Vec2 } from "./types";
import { boundsCenter, midpoint } from "./vec";
import { parseRefKey, refKey } from "./refs";
import { findNode, findPath, nextNode, nodeIndex } from "./document";

export const emptySelection = (): SelectionState => ({
  selected: new Set<string>(),
  active: null
});

export const isSelected = (selection: SelectionState, ref: ControlElementRef): boolean =>
  selection.selected.has(refKey(ref));

export const selectOnly = (ref: ControlElementRef): SelectionState => ({
  selected: new Set([refKey(ref)]),
  active: ref
});

export const connectedSelectionRefs = (
  document: BezziatorDocument,
  ref: ControlElementRef
): ControlElementRef[] => {
  const path = findPath(document, ref.pathId);
  if (!path) {
    return [ref];
  }
  if (ref.kind === "anchor") {
    return path.nodes.map((node) => ({ kind: "anchor", pathId: path.id, nodeId: node.id }));
  }
  if (ref.kind === "handle-in" || ref.kind === "handle-out") {
    return path.nodes.map((node) => ({ kind: ref.kind, pathId: path.id, nodeId: node.id }));
  }
  if (ref.kind === "segment") {
    return path.nodes
      .slice(0, path.closed ? path.nodes.length : -1)
      .map((node) => ({ kind: "segment", pathId: path.id, startNodeId: node.id }));
  }
  return [ref];
};

export const selectShortestAnchorPath = (
  document: BezziatorDocument,
  selection: SelectionState,
  target: Extract<ControlElementRef, { kind: "anchor" }>
): SelectionState => {
  const path = findPath(document, target.pathId);
  const targetIndex = path ? nodeIndex(path, target.nodeId) : -1;
  const active = selection.active;
  const selected = new Set(selection.selected);
  if (!path || targetIndex === -1) {
    selected.add(refKey(target));
    return { selected, active: target };
  }
  if (
    !active ||
    active.kind !== "anchor" ||
    active.pathId !== target.pathId ||
    !selection.selected.has(refKey(active))
  ) {
    selected.add(refKey(target));
    return { selected, active: target };
  }
  const activeIndex = nodeIndex(path, active.nodeId);
  if (activeIndex === -1) {
    selected.add(refKey(target));
    return { selected, active: target };
  }
  anchorPathIndices(path, activeIndex, targetIndex).forEach((index) => {
    const node = path.nodes[index];
    if (node) {
      selected.add(refKey({ kind: "anchor", pathId: path.id, nodeId: node.id }));
    }
  });
  return { selected, active: target };
};

const anchorPathIndices = (path: EditablePath, startIndex: number, endIndex: number): number[] => {
  if (startIndex === endIndex) {
    return [startIndex];
  }
  if (!path.closed) {
    const start = Math.min(startIndex, endIndex);
    const end = Math.max(startIndex, endIndex);
    return range(start, end);
  }
  const forward = circularRange(path.nodes.length, startIndex, endIndex, 1);
  const backward = circularRange(path.nodes.length, startIndex, endIndex, -1);
  return forward.length <= backward.length ? forward : backward;
};

const range = (start: number, end: number): number[] => {
  const indices: number[] = [];
  for (let index = start; index <= end; index += 1) {
    indices.push(index);
  }
  return indices;
};

const circularRange = (count: number, start: number, end: number, step: 1 | -1): number[] => {
  const indices = [start];
  let index = start;
  while (index !== end) {
    index = (index + step + count) % count;
    indices.push(index);
  }
  return indices;
};

export const toggleSelection = (selection: SelectionState, ref: ControlElementRef): SelectionState => {
  const selected = new Set(selection.selected);
  const key = refKey(ref);
  if (selected.has(key)) {
    selected.delete(key);
  } else {
    selected.add(key);
  }
  return {
    selected,
    active: selected.has(key) ? ref : selection.active && refKey(selection.active) === key ? null : selection.active
  };
};

export const selectedRefs = (selection: SelectionState): ControlElementRef[] =>
  [...selection.selected].flatMap((key) => {
    const ref = parseRefKey(key);
    return ref ? [ref] : [];
  });

export const controlPointForRef = (
  document: BezziatorDocument,
  ref: ControlElementRef
): Vec2 | null => {
  const path = findPath(document, ref.pathId);
  if (!path) {
    return null;
  }
  if (ref.kind === "path") {
    return pathCenter(path);
  }
  const nodeId = ref.kind === "segment" ? ref.startNodeId : ref.nodeId;
  const node = findNode(path, nodeId);
  if (!node) {
    return null;
  }
  if (ref.kind === "segment") {
    const next = nextNode(path, nodeIndex(path, node.id));
    return next ? midpoint([node.position, next.position]) : node.position;
  }
  if (ref.kind === "anchor") {
    return node.position;
  }
  if (ref.kind === "handle-in") {
    return { x: node.position.x + node.handleIn.x, y: node.position.y + node.handleIn.y };
  }
  return { x: node.position.x + node.handleOut.x, y: node.position.y + node.handleOut.y };
};

export const selectedControlPoints = (
  document: BezziatorDocument,
  selection: SelectionState
): Vec2[] =>
  selectedRefs(selection).flatMap((ref) => {
    if (ref.kind === "segment") {
      return segmentAnchorPoints(document, ref);
    }
    const point = controlPointForRef(document, ref);
    return point ? [point] : [];
  });

export const selectedBoundsPoints = (
  document: BezziatorDocument,
  selection: SelectionState
): Vec2[] => selectedRefs(selection).flatMap((ref) => boundsPointsForRef(document, ref));

const boundsPointsForRef = (document: BezziatorDocument, ref: ControlElementRef): Vec2[] => {
  const path = findPath(document, ref.pathId);
  if (!path) {
    return [];
  }
  if (ref.kind === "path") {
    return path.nodes.flatMap((node) => [node.position, addHandle(node.position, node.handleIn), addHandle(node.position, node.handleOut)]);
  }
  if (ref.kind === "segment") {
    const startIndex = nodeIndex(path, ref.startNodeId);
    const start = path.nodes[startIndex];
    const end = path.nodes[startIndex + 1] ?? (path.closed ? path.nodes[0] : undefined);
    return start && end
      ? [start.position, addHandle(start.position, start.handleOut), addHandle(end.position, end.handleIn), end.position]
      : [];
  }
  const node = findNode(path, ref.nodeId);
  if (!node) {
    return [];
  }
  if (ref.kind === "anchor") {
    return [node.position];
  }
  return [controlPointForRef(document, ref)].filter((point): point is Vec2 => Boolean(point));
};

const addHandle = (position: Vec2, handle: Vec2): Vec2 => ({
  x: position.x + handle.x,
  y: position.y + handle.y
});

const segmentAnchorPoints = (
  document: BezziatorDocument,
  ref: Extract<ControlElementRef, { kind: "segment" }>
): Vec2[] => {
  const path = findPath(document, ref.pathId);
  if (!path) {
    return [];
  }
  const start = findNode(path, ref.startNodeId);
  if (!start) {
    return [];
  }
  const end = nextNode(path, nodeIndex(path, start.id));
  return end ? [start.position, end.position] : [start.position];
};

export const pathCenter = (path: EditablePath): Vec2 => midpoint(path.nodes.map((node) => node.position));

export const selectionMedian = (document: BezziatorDocument, selection: SelectionState): Vec2 =>
  midpoint(selectedControlPoints(document, selection));

export const selectionBoundsCenter = (document: BezziatorDocument, selection: SelectionState): Vec2 =>
  boundsCenter(selectedControlPoints(document, selection));

export const selectAllForMode = (document: BezziatorDocument, editMode: boolean): SelectionState => {
  const refs: ControlElementRef[] = editMode
    ? document.paths.flatMap((path) =>
        path.nodes.flatMap((node) => [
          { kind: "anchor", pathId: path.id, nodeId: node.id } satisfies ControlElementRef,
          { kind: "handle-in", pathId: path.id, nodeId: node.id } satisfies ControlElementRef,
          { kind: "handle-out", pathId: path.id, nodeId: node.id } satisfies ControlElementRef
        ])
      )
    : document.paths.map((path) => ({ kind: "path", pathId: path.id }));
  return {
    selected: new Set(refs.map(refKey)),
    active: refs.at(-1) ?? null
  };
};

export const boxSelect = (
  refsWithPoints: Array<{ ref: ControlElementRef; point: Vec2 }>,
  start: Vec2,
  end: Vec2
): ControlElementRef[] => {
  const minX = Math.min(start.x, end.x);
  const maxX = Math.max(start.x, end.x);
  const minY = Math.min(start.y, end.y);
  const maxY = Math.max(start.y, end.y);
  return refsWithPoints
    .filter(({ point }) => point.x >= minX && point.x <= maxX && point.y >= minY && point.y <= maxY)
    .map(({ ref }) => ref);
};
