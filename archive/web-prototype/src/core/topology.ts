import { cloneDocument, clonePath, createNode, createPath } from "./document";
import { refKey } from "./refs";
import { emptySelection, selectedRefs } from "./selection";
import type { ControlElementRef, EditablePath, BezziatorDocument, PathNode, SelectionState, Vec2 } from "./types";
import { add, dot, length, lerp, midpoint, normalize, scale, subtract, vec } from "./vec";

export type TopologyOperation = "extend-end-node" | "delete-selection" | "close-path" | "merge-nodes" | "break-path";

export type TopologyResult = {
  document: BezziatorDocument;
  selection: SelectionState;
  changedCount: number;
  message: string;
};

export type EndpointExtrudeResult = TopologyResult & {
  startPoint: Vec2 | null;
};

export const applyTopologyOperation = (
  document: BezziatorDocument,
  selection: SelectionState,
  operation: TopologyOperation
): TopologyResult => {
  if (operation === "extend-end-node") {
    return extendSelectedEndNodes(document, selection);
  }
  if (operation === "delete-selection") {
    return deleteSelection(document, selection);
  }
  if (operation === "close-path") {
    return closeSelectedPaths(document, selection);
  }
  if (operation === "merge-nodes") {
    return mergeSelectedNodes(document, selection);
  }
  return breakSelectedPaths(document, selection);
};

const extendSelectedEndNodes = (document: BezziatorDocument, selection: SelectionState): TopologyResult => {
  const result = beginExtrude(document, selection);
  return {
    document: result.document,
    selection: result.selection,
    changedCount: result.changedCount,
    message: result.message
  };
};

export const beginExtrude = (document: BezziatorDocument, selection: SelectionState): EndpointExtrudeResult => {
  const regionResult = beginSelectedNodesExtrude(document, selection);
  if (regionResult.changedCount > 0) {
    return regionResult;
  }
  return beginEndpointExtrude(document, selection);
};

const beginSelectedNodesExtrude = (
  document: BezziatorDocument,
  selection: SelectionState
): EndpointExtrudeResult => {
  const selectedAnchors = anchorsByPath(selection);
  const selectedPathEntries = document.paths.flatMap((path) => {
    const nodeIds = selectedAnchors.get(path.id);
    if (!nodeIds || nodeIds.size < 2) {
      return [];
    }
    return [{ path, nodeIds }];
  });
  if (selectedPathEntries.length !== 1) {
    return {
      document,
      selection,
      startPoint: null,
      changedCount: 0,
      message: "Select two or more nodes in one path to extrude"
    };
  }
  const selectedPathEntry = selectedPathEntries[0]!;
  const path = selectedPathEntry.path;
  const chains = selectedNodeChains(path, selectedPathEntry.nodeIds);
  const extrusions = chains.map((chain) => createExtrusionPath(path, chain));
  const updated = cloneDocument(document);
  updated.paths = [...updated.paths, ...extrusions.map((extrusion) => extrusion.path)];
  const movingRefs = extrusions.flatMap((extrusion) => extrusion.movingRefs);
  const movingPositions = extrusions.flatMap((extrusion) => extrusion.movingPositions);
  const changedCount = chains.reduce((total, chain) => total + chain.length, 0);
  return {
    document: updated,
    selection: refsToSelection(movingRefs),
    startPoint: midpoint(movingPositions),
    changedCount,
    message: `Extruding ${changedCount} node${plural(changedCount)}`
  };
};

export const beginEndpointExtrude = (
  document: BezziatorDocument,
  selection: SelectionState
): EndpointExtrudeResult => {
  const selectedAnchors = anchorsByPath(selection);
  const updated = cloneDocument(document);
  const newRefs: ControlElementRef[] = [];
  const newPositions: Vec2[] = [];
  let changedCount = 0;
  updated.paths = updated.paths.map((path) => {
    const selectedNodeIds = selectedAnchors.get(path.id);
    if (!selectedNodeIds || path.closed || path.nodes.length === 0) {
      return path;
    }
    const nextPath = clonePath(path);
    const first = nextPath.nodes[0]!;
    const last = nextPath.nodes.at(-1)!;
    const shouldPrepend = selectedNodeIds.has(first.id);
    const shouldAppend = selectedNodeIds.has(last.id);
    if (shouldPrepend && nextPath.nodes.length > 0) {
      const newNode = duplicateEndpointNode(first);
      setZeroLengthVectorConnection(newNode, first, "prepend");
      nextPath.nodes.unshift(newNode);
      newRefs.push({ kind: "anchor", pathId: nextPath.id, nodeId: newNode.id });
      newPositions.push(newNode.position);
      changedCount += 1;
    }
    if (shouldAppend && nextPath.nodes.length > 0) {
      const appendFromIndex = shouldPrepend ? nextPath.nodes.length - 1 : nextPath.nodes.length - 1;
      const currentLast = nextPath.nodes[appendFromIndex]!;
      const newNode = duplicateEndpointNode(currentLast);
      setZeroLengthVectorConnection(currentLast, newNode, "append");
      nextPath.nodes.push(newNode);
      newRefs.push({ kind: "anchor", pathId: nextPath.id, nodeId: newNode.id });
      newPositions.push(newNode.position);
      changedCount += 1;
    }
    return nextPath;
  });
  return {
    document: updated,
    selection: refsToSelection(newRefs),
    startPoint: newPositions.length > 0 ? midpoint(newPositions) : null,
    changedCount,
    message: changedCount === 0 ? "Select an open endpoint node to extrude" : `Extruding ${changedCount} endpoint${plural(changedCount)}`
  };
};

const deleteSelection = (document: BezziatorDocument, selection: SelectionState): TopologyResult => {
  const refs = selectedRefs(selection);
  const pathDeletes = new Set(refs.flatMap((ref) => (ref.kind === "path" ? [ref.pathId] : [])));
  const segmentDeletes = segmentsByPath(selection);
  const anchorDeletes = anchorsByPath(selection);
  const handleDeletes = handlesByPath(selection);
  const updated = cloneDocument(document);
  let changedCount = 0;
  updated.paths.forEach((path) => {
    const handles = handleDeletes.get(path.id);
    if (!handles) {
      return;
    }
    handles.forEach((handle) => {
      const node = path.nodes.find((candidate) => candidate.id === handle.nodeId);
      if (!node) {
        return;
      }
      if (handle.side === "in" && (node.handleIn.x !== 0 || node.handleIn.y !== 0)) {
        node.handleIn = vec();
        changedCount += 1;
      }
      if (handle.side === "out" && (node.handleOut.x !== 0 || node.handleOut.y !== 0)) {
        node.handleOut = vec();
        changedCount += 1;
      }
    });
  });
  const resultingPaths: EditablePath[] = [];
  updated.paths.forEach((path) => {
    if (pathDeletes.has(path.id)) {
      changedCount += 1;
      return;
    }
    const afterSegments = deleteSegments(path, segmentDeletes.get(path.id) ?? new Set<string>());
    afterSegments.forEach((candidate) => {
      const nodeIds = anchorDeletes.get(candidate.id) ?? new Set<string>();
      if (nodeIds.size === 0) {
        resultingPaths.push(candidate);
        return;
      }
      const nextPath = deleteAnchorsWithBestFit(candidate, nodeIds);
      changedCount += candidate.nodes.length - nextPath.nodes.length;
      if (nextPath.nodes.length >= 2) {
        resultingPaths.push(nextPath);
      }
    });
  });
  updated.paths = resultingPaths;
  const segmentCount = [...segmentDeletes.values()].reduce((total, set) => total + set.size, 0);
  changedCount += segmentCount;
  return {
    document: updated,
    selection: handleDeletes.size > 0 && pathDeletes.size === 0 && segmentDeletes.size === 0 && anchorDeletes.size === 0 ? selection : emptySelection(),
    changedCount,
    message: changedCount === 0 ? "Select handles, nodes, segments, or paths to delete" : `Deleted ${changedCount} item${plural(changedCount)}`
  };
};

const deleteAnchorsWithBestFit = (path: EditablePath, deletedNodeIds: Set<string>): EditablePath => {
  fitHandlesAcrossDeletedSpans(path, deletedNodeIds);
  const nodes = path.nodes.filter((node) => !deletedNodeIds.has(node.id));
  return {
    ...path,
    nodes,
    closed: path.closed && nodes.length > 2
  };
};

const fitHandlesAcrossDeletedSpans = (path: EditablePath, deletedNodeIds: Set<string>): void => {
  const keptIndexes = path.nodes
    .map((node, index) => (deletedNodeIds.has(node.id) ? -1 : index))
    .filter((index) => index >= 0);
  if (keptIndexes.length < 2) {
    return;
  }
  const pairCount = path.closed ? keptIndexes.length : keptIndexes.length - 1;
  for (let pairIndex = 0; pairIndex < pairCount; pairIndex += 1) {
    const startIndex = keptIndexes[pairIndex]!;
    const endIndex = keptIndexes[(pairIndex + 1) % keptIndexes.length]!;
    const span = nodesInSpan(path.nodes, startIndex, endIndex, path.closed);
    if (span.length < 3 || !span.slice(1, -1).some((node) => deletedNodeIds.has(node.id))) {
      continue;
    }
    applyBestFitHandleMagnitudes(span);
  }
};

const nodesInSpan = (nodes: PathNode[], startIndex: number, endIndex: number, closed: boolean): PathNode[] => {
  if (startIndex <= endIndex) {
    return nodes.slice(startIndex, endIndex + 1);
  }
  return closed ? [...nodes.slice(startIndex), ...nodes.slice(0, endIndex + 1)] : [];
};

const applyBestFitHandleMagnitudes = (span: PathNode[]): void => {
  const start = span[0]!;
  const end = span.at(-1)!;
  const startDirection = outgoingFitDirection(span);
  const endDirection = incomingFitDirection(span);
  const startActive = startDirection !== null;
  const endActive = endDirection !== null;
  if (!startActive && !endActive) {
    return;
  }
  const samples = sampleSpanByArcLength(span, HANDLE_FIT_SAMPLE_COUNT);
  let m11 = 0;
  let m12 = 0;
  let m22 = 0;
  let y1 = 0;
  let y2 = 0;
  samples.forEach(({ point, t }) => {
    const inverse = 1 - t;
    const b0 = inverse * inverse * inverse;
    const b1 = 3 * inverse * inverse * t;
    const b2 = 3 * inverse * t * t;
    const b3 = t * t * t;
    const base = add(scale(start.position, b0 + b1), scale(end.position, b2 + b3));
    const residual = subtract(point, base);
    const startColumn = scale(startDirection ?? vec(), b1);
    const endColumn = scale(endDirection ?? vec(), b2);
    if (startActive) {
      m11 += dot(startColumn, startColumn);
      y1 += dot(startColumn, residual);
    }
    if (endActive) {
      m22 += dot(endColumn, endColumn);
      y2 += dot(endColumn, residual);
    }
    if (startActive && endActive) {
      m12 += dot(startColumn, endColumn);
    }
  });
  const fit = solveHandleMagnitudes({ m11, m12, m22, y1, y2, startActive, endActive });
  if (fit.start !== null && startDirection) {
    start.handleOut = scale(startDirection, fit.start);
  }
  if (fit.end !== null && endDirection) {
    end.handleIn = scale(endDirection, fit.end);
  }
};

const outgoingFitDirection = (span: PathNode[]): Vec2 | null => {
  const start = span[0]!;
  const end = span.at(-1)!;
  if (start.handleOutBehavior === "vector") {
    return nonzeroDirection(subtract(end.position, start.position));
  }
  const existingDirection = nonzeroDirection(start.handleOut);
  if (existingDirection) {
    return existingDirection;
  }
  return nonzeroDirection(subtract(span[1]!.position, start.position));
};

const incomingFitDirection = (span: PathNode[]): Vec2 | null => {
  const start = span[0]!;
  const end = span.at(-1)!;
  if (end.handleInBehavior === "vector") {
    return nonzeroDirection(subtract(start.position, end.position));
  }
  const existingDirection = nonzeroDirection(end.handleIn);
  if (existingDirection) {
    return existingDirection;
  }
  return nonzeroDirection(subtract(span.at(-2)!.position, end.position));
};

const nonzeroDirection = (value: Vec2): Vec2 | null =>
  length(value) > HANDLE_FIT_EPSILON ? normalize(value) : null;

const sampleSpanByArcLength = (span: PathNode[], sampleCount: number): Array<{ point: Vec2; t: number }> => {
  const polyline = spanPolyline(span);
  const totalLength = polyline.at(-1)?.distance ?? 0;
  if (totalLength <= HANDLE_FIT_EPSILON) {
    return [];
  }
  return Array.from({ length: sampleCount - 1 }, (_, index) => {
    const t = (index + 1) / sampleCount;
    return { point: pointAtPolylineDistance(polyline, totalLength * t), t };
  });
};

const spanPolyline = (span: PathNode[]): Array<{ point: Vec2; distance: number }> => {
  const points: Array<{ point: Vec2; distance: number }> = [{ point: span[0]!.position, distance: 0 }];
  let total = 0;
  for (let index = 0; index < span.length - 1; index += 1) {
    const start = span[index]!;
    const end = span[index + 1]!;
    let previous = start.position;
    for (let sample = 1; sample <= HANDLE_FIT_SEGMENT_SAMPLES; sample += 1) {
      const point = cubicPoint(start, end, sample / HANDLE_FIT_SEGMENT_SAMPLES);
      total += length(subtract(point, previous));
      points.push({ point, distance: total });
      previous = point;
    }
  }
  return points;
};

const pointAtPolylineDistance = (polyline: Array<{ point: Vec2; distance: number }>, targetDistance: number): Vec2 => {
  for (let index = 1; index < polyline.length; index += 1) {
    const previous = polyline[index - 1]!;
    const current = polyline[index]!;
    if (current.distance < targetDistance) {
      continue;
    }
    const segmentLength = current.distance - previous.distance;
    const t = segmentLength <= HANDLE_FIT_EPSILON ? 0 : (targetDistance - previous.distance) / segmentLength;
    return lerp(previous.point, current.point, t);
  }
  return polyline.at(-1)!.point;
};

const cubicPoint = (start: PathNode, end: PathNode, t: number): Vec2 => {
  const inverse = 1 - t;
  const b0 = inverse * inverse * inverse;
  const b1 = 3 * inverse * inverse * t;
  const b2 = 3 * inverse * t * t;
  const b3 = t * t * t;
  return add(
    add(scale(start.position, b0), scale(add(start.position, start.handleOut), b1)),
    add(scale(add(end.position, end.handleIn), b2), scale(end.position, b3))
  );
};

const solveHandleMagnitudes = ({
  m11,
  m12,
  m22,
  y1,
  y2,
  startActive,
  endActive
}: {
  m11: number;
  m12: number;
  m22: number;
  y1: number;
  y2: number;
  startActive: boolean;
  endActive: boolean;
}): { start: number | null; end: number | null } => {
  if (startActive && endActive) {
    const determinant = m11 * m22 - m12 * m12;
    if (Math.abs(determinant) > HANDLE_FIT_EPSILON) {
      return {
        start: Math.max(0, (y1 * m22 - y2 * m12) / determinant),
        end: Math.max(0, (m11 * y2 - m12 * y1) / determinant)
      };
    }
  }
  return {
    start: startActive && m11 > HANDLE_FIT_EPSILON ? Math.max(0, y1 / m11) : null,
    end: endActive && m22 > HANDLE_FIT_EPSILON ? Math.max(0, y2 / m22) : null
  };
};

const HANDLE_FIT_SAMPLE_COUNT = 24;
const HANDLE_FIT_SEGMENT_SAMPLES = 12;
const HANDLE_FIT_EPSILON = 1e-9;

const closeSelectedPaths = (document: BezziatorDocument, selection: SelectionState): TopologyResult => {
  const joined = joinSelectedEndpointNodes(document, selection);
  if (joined.changedCount > 0) {
    return joined;
  }
  const pathIds = affectedPathIds(selection);
  const updated = cloneDocument(document);
  let changedCount = 0;
  updated.paths = updated.paths.map((path) => {
    if (!pathIds.has(path.id) || path.closed || path.nodes.length < 2) {
      return path;
    }
    changedCount += 1;
    return { ...path, closed: true };
  });
  return {
    document: updated,
    selection,
    changedCount,
    message: changedCount === 0 ? "Select an open path to close" : `Closed ${changedCount} path${plural(changedCount)}`
  };
};

const joinSelectedEndpointNodes = (document: BezziatorDocument, selection: SelectionState): TopologyResult => {
  const endpoints = selectedEndpointAnchors(document, selection);
  if (endpoints.length !== 2 || endpoints[0]!.pathId === endpoints[1]!.pathId) {
    return {
      document,
      selection,
      changedCount: 0,
      message: "Select two open endpoints from different paths to join"
    };
  }
  const firstPath = document.paths.find((path) => path.id === endpoints[0]!.pathId);
  const secondPath = document.paths.find((path) => path.id === endpoints[1]!.pathId);
  if (!firstPath || !secondPath) {
    return {
      document,
      selection,
      changedCount: 0,
      message: "Select two open endpoints from different paths to join"
    };
  }
  const firstOriented = orientPathEndpoint(firstPath, endpoints[0]!.nodeId, "end");
  const secondOriented = orientPathEndpoint(secondPath, endpoints[1]!.nodeId, "start");
  if (!firstOriented || !secondOriented) {
    return {
      document,
      selection,
      changedCount: 0,
      message: "Select two open endpoints from different paths to join"
    };
  }
  const firstEnd = firstOriented.nodes.at(-1)!;
  const secondStart = secondOriented.nodes[0]!;
  normalizeJoinedSegmentHandles(firstEnd, secondStart);
  const joinedPath: EditablePath = {
    ...firstOriented,
    nodes: [...firstOriented.nodes, ...secondOriented.nodes],
    closed: false
  };
  const updated = cloneDocument(document);
  updated.paths = updated.paths.flatMap((path) => {
    if (path.id === firstPath.id) {
      return [joinedPath];
    }
    if (path.id === secondPath.id) {
      return [];
    }
    return [path];
  });
  const newSegmentRef: ControlElementRef = {
    kind: "segment",
    pathId: joinedPath.id,
    startNodeId: firstEnd.id
  };
  return {
    document: updated,
    selection: refsToSelection([newSegmentRef]),
    changedCount: 1,
    message: "Joined selected endpoints"
  };
};

const mergeSelectedNodes = (document: BezziatorDocument, selection: SelectionState): TopologyResult => {
  const selectedAnchors = anchorsByPath(selection);
  const updated = cloneDocument(document);
  const newRefs: ControlElementRef[] = [];
  let changedCount = 0;
  updated.paths = updated.paths.map((path) => {
    const nodeIds = selectedAnchors.get(path.id);
    if (!nodeIds || nodeIds.size < 2) {
      return path;
    }
    const selectedNodes = path.nodes.filter((node) => nodeIds.has(node.id));
    const mergePoint = midpoint(selectedNodes.map((node) => node.position));
    const selectedIdSet = new Set(selectedNodes.map((node) => node.id));
    const firstSelectedIndex = path.nodes.findIndex((node) => selectedIdSet.has(node.id));
    const mergedNode = createNode(mergePoint);
    const keptNodes = path.nodes.filter((node) => !selectedIdSet.has(node.id));
    keptNodes.splice(firstSelectedIndex, 0, mergedNode);
    changedCount += selectedNodes.length - 1;
    newRefs.push({ kind: "anchor", pathId: path.id, nodeId: mergedNode.id });
    return {
      ...path,
      nodes: keptNodes,
      closed: path.closed && keptNodes.length > 2
    };
  });
  return {
    document: updated,
    selection: newRefs.length > 0 ? refsToSelection(newRefs) : selection,
    changedCount,
    message: changedCount === 0 ? "Select at least two nodes in a path to merge" : `Merged selected nodes`
  };
};

const breakSelectedPaths = (document: BezziatorDocument, selection: SelectionState): TopologyResult => {
  const selectedAnchors = anchorsByPath(selection);
  const selectedSegments = segmentsByPath(selection);
  const updated = cloneDocument(document);
  const resultingPaths: EditablePath[] = [];
  let changedCount = 0;
  updated.paths.forEach((path) => {
    const segmentIds = selectedSegments.get(path.id);
    if (segmentIds && segmentIds.size > 0) {
      const split = deleteSegments(path, segmentIds);
      resultingPaths.push(...split);
      changedCount += segmentIds.size;
      return;
    }
    const nodeIds = selectedAnchors.get(path.id);
    if (!nodeIds || nodeIds.size === 0) {
      resultingPaths.push(path);
      return;
    }
    const breakIndex = path.nodes.findIndex((node) => nodeIds.has(node.id));
    if (breakIndex < 0) {
      resultingPaths.push(path);
      return;
    }
    if (path.closed) {
      resultingPaths.push({ ...path, nodes: rotateNodes(path.nodes, breakIndex), closed: false });
      changedCount += 1;
      return;
    }
    if (breakIndex === 0 || breakIndex === path.nodes.length - 1) {
      resultingPaths.push(path);
      return;
    }
    const left = { ...path, id: `${path.id}-a`, nodes: path.nodes.slice(0, breakIndex + 1), closed: false };
    const right = { ...path, id: `${path.id}-b`, nodes: path.nodes.slice(breakIndex), closed: false };
    resultingPaths.push(...[left, right].filter((candidate) => candidate.nodes.length >= 2));
    changedCount += 1;
  });
  updated.paths = resultingPaths;
  return {
    document: updated,
    selection: emptySelection(),
    changedCount,
    message: changedCount === 0 ? "Select a node or segment to break the path" : `Broke ${changedCount} path connection${plural(changedCount)}`
  };
};

const deleteSegments = (path: EditablePath, startNodeIds: Set<string>): EditablePath[] => {
  if (startNodeIds.size === 0) {
    return [path];
  }
  if (path.closed) {
    const firstSegmentIndex = path.nodes.findIndex((node) => startNodeIds.has(node.id));
    if (firstSegmentIndex < 0) {
      return [path];
    }
    const nextIndex = (firstSegmentIndex + 1) % path.nodes.length;
    return [{ ...path, nodes: rotateNodes(path.nodes, nextIndex), closed: false }];
  }
  const pieces: EditablePath[] = [];
  let current: PathNode[] = [];
  path.nodes.forEach((node, index) => {
    current.push(node);
    if (startNodeIds.has(node.id) && index < path.nodes.length - 1) {
      if (current.length >= 2) {
        pieces.push({ ...path, id: pieces.length === 0 ? path.id : `${path.id}-${pieces.length}`, nodes: current, closed: false });
      }
      current = [];
    }
  });
  if (current.length >= 2) {
    pieces.push({ ...path, id: pieces.length === 0 ? path.id : `${path.id}-${pieces.length}`, nodes: current, closed: false });
  }
  return pieces;
};

const anchorsByPath = (selection: SelectionState): Map<string, Set<string>> => {
  const map = new Map<string, Set<string>>();
  selectedRefs(selection).forEach((ref) => {
    if (ref.kind !== "anchor") {
      return;
    }
    const ids = map.get(ref.pathId) ?? new Set<string>();
    ids.add(ref.nodeId);
    map.set(ref.pathId, ids);
  });
  return map;
};

const segmentsByPath = (selection: SelectionState): Map<string, Set<string>> => {
  const map = new Map<string, Set<string>>();
  selectedRefs(selection).forEach((ref) => {
    if (ref.kind !== "segment") {
      return;
    }
    const ids = map.get(ref.pathId) ?? new Set<string>();
    ids.add(ref.startNodeId);
    map.set(ref.pathId, ids);
  });
  return map;
};

const handlesByPath = (selection: SelectionState): Map<string, Array<{ nodeId: string; side: "in" | "out" }>> => {
  const map = new Map<string, Array<{ nodeId: string; side: "in" | "out" }>>();
  selectedRefs(selection).forEach((ref) => {
    if (ref.kind !== "handle-in" && ref.kind !== "handle-out") {
      return;
    }
    const handles = map.get(ref.pathId) ?? [];
    handles.push({ nodeId: ref.nodeId, side: ref.kind === "handle-in" ? "in" : "out" });
    map.set(ref.pathId, handles);
  });
  return map;
};

const selectedEndpointAnchors = (
  document: BezziatorDocument,
  selection: SelectionState
): Array<{ pathId: string; nodeId: string; index: number }> =>
  selectedRefs(selection).flatMap((ref) => {
    if (ref.kind !== "anchor") {
      return [];
    }
    const path = document.paths.find((candidate) => candidate.id === ref.pathId);
    if (!path || path.closed) {
      return [];
    }
    const index = path.nodes.findIndex((node) => node.id === ref.nodeId);
    if (index !== 0 && index !== path.nodes.length - 1) {
      return [];
    }
    return [{ pathId: path.id, nodeId: ref.nodeId, index }];
  });

const orientPathEndpoint = (
  path: EditablePath,
  endpointNodeId: string,
  desired: "start" | "end"
): EditablePath | null => {
  if (path.closed) {
    return null;
  }
  const index = path.nodes.findIndex((node) => node.id === endpointNodeId);
  if (index !== 0 && index !== path.nodes.length - 1) {
    return null;
  }
  const endpointIsStart = index === 0;
  if ((desired === "start" && endpointIsStart) || (desired === "end" && !endpointIsStart)) {
    return clonePath(path);
  }
  return reversePath(path);
};

const reversePath = (path: EditablePath): EditablePath => ({
  ...path,
  nodes: [...path.nodes].reverse().map((node) => ({
    ...node,
    handleIn: node.handleOut,
    handleOut: node.handleIn,
    handleInBehavior: node.handleOutBehavior,
    handleOutBehavior: node.handleInBehavior
  }))
});

const affectedPathIds = (selection: SelectionState): Set<string> =>
  new Set(
    selectedRefs(selection).flatMap((ref) => {
      if (ref.kind === "path") {
        return [ref.pathId];
      }
      if (ref.kind === "segment") {
        return [ref.pathId];
      }
      return [ref.pathId];
    })
  );

const duplicateEndpointNode = (node: PathNode): PathNode => ({
  ...createNode(cloneVec(node.position)),
  handleIn: vec(),
  handleOut: vec(),
  handleInBehavior: node.handleInBehavior,
  handleOutBehavior: node.handleOutBehavior,
  pairConstraint: node.pairConstraint
});

const duplicateSelectedNode = (node: PathNode, reversed: boolean): PathNode => ({
  ...createNode(cloneVec(node.position)),
  handleIn: cloneVec(reversed ? node.handleOut : node.handleIn),
  handleOut: cloneVec(reversed ? node.handleIn : node.handleOut),
  handleInBehavior: reversed ? node.handleOutBehavior : node.handleInBehavior,
  handleOutBehavior: reversed ? node.handleInBehavior : node.handleOutBehavior,
  pairConstraint: node.pairConstraint
});

const duplicateExtrudedLineNode = (node: PathNode): PathNode => ({
  ...createNode(cloneVec(node.position)),
  handleIn: vec(),
  handleOut: vec(),
  handleInBehavior: "vector",
  handleOutBehavior: "vector",
  pairConstraint: "independent"
});

const selectedNodeChains = (path: EditablePath, selectedNodeIds: Set<string>): PathNode[][] => {
  const indexes = path.nodes
    .map((node, index) => (selectedNodeIds.has(node.id) ? index : -1))
    .filter((index) => index >= 0);
  const chains: number[][] = [];
  indexes.forEach((index) => {
    const current = chains.at(-1);
    if (current && current.at(-1)! + 1 === index) {
      current.push(index);
      return;
    }
    chains.push([index]);
  });
  if (path.closed && chains.length > 1 && chains[0]![0] === 0 && chains.at(-1)!.at(-1) === path.nodes.length - 1) {
    const first = chains.shift()!;
    const last = chains.pop()!;
    chains.unshift([...last, ...first]);
  }
  return chains.map((chain) => chain.map((index) => path.nodes[index]!));
};

const createExtrusionPath = (
  sourcePath: EditablePath,
  chain: PathNode[]
): { path: EditablePath; movingRefs: ControlElementRef[]; movingPositions: Vec2[] } => {
  if (chain.length === 1) {
    const baseNode = duplicateExtrudedLineNode(chain[0]!);
    const movingNode = duplicateExtrudedLineNode(chain[0]!);
    const path = createStyledPath(sourcePath, [baseNode, movingNode], false);
    setZeroLengthVectorConnection(baseNode, movingNode, "append");
    return {
      path,
      movingRefs: [{ kind: "anchor", pathId: path.id, nodeId: movingNode.id }],
      movingPositions: [movingNode.position]
    };
  }
  const baseNodes = chain.map((node) => duplicateSelectedNode(node, false));
  const movingNodes = chain.map((node) => duplicateSelectedNode(node, true)).reverse();
  const path = createStyledPath(sourcePath, [...baseNodes, ...movingNodes], true);
  setZeroLengthVectorConnection(baseNodes.at(-1)!, movingNodes[0]!, "append");
  setZeroLengthVectorConnection(movingNodes.at(-1)!, baseNodes[0]!, "append");
  return {
    path,
    movingRefs: movingNodes.map((node) => ({ kind: "anchor", pathId: path.id, nodeId: node.id })),
    movingPositions: movingNodes.map((node) => node.position)
  };
};

const createStyledPath = (sourcePath: EditablePath, nodes: PathNode[], closed: boolean): EditablePath => {
  const path = createPath(nodes, closed);
  path.fill = sourcePath.fill;
  path.stroke = sourcePath.stroke;
  path.strokeWidth = sourcePath.strokeWidth;
  return path;
};

const setZeroLengthVectorConnection = (start: PathNode, end: PathNode, direction: "append" | "prepend"): void => {
  if (direction === "append") {
    start.handleOut = vec();
    start.handleOutBehavior = "vector";
    end.handleIn = vec();
    end.handleInBehavior = "vector";
    return;
  }
  start.handleOut = vec();
  start.handleOutBehavior = "vector";
  end.handleIn = vec();
  end.handleInBehavior = "vector";
};

const normalizeJoinedSegmentHandles = (start: PathNode, end: PathNode): void => {
  const startHandleIsZero = start.handleOut.x === 0 && start.handleOut.y === 0;
  const endHandleIsZero = end.handleIn.x === 0 && end.handleIn.y === 0;
  if (!startHandleIsZero || !endHandleIsZero) {
    return;
  }
  start.handleOut = scale(subtract(end.position, start.position), 1 / 3);
  start.handleOutBehavior = "vector";
  end.handleIn = scale(subtract(start.position, end.position), 1 / 3);
  end.handleInBehavior = "vector";
};

const rotateNodes = (nodes: PathNode[], startIndex: number): PathNode[] => [
  ...nodes.slice(startIndex),
  ...nodes.slice(0, startIndex)
];

const refsToSelection = (refs: ControlElementRef[]): SelectionState => ({
  selected: new Set(refs.map(refKey)),
  active: refs.at(-1) ?? null
});

const plural = (count: number): string => (count === 1 ? "" : "s");

const cloneVec = (point: Vec2): Vec2 => vec(point.x, point.y);
