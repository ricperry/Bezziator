import { cloneDocument, createNode, createPath } from "./document";
import { parseRefKey, refKey } from "./refs";
import type { ControlElementRef, EditablePath, BezziatorDocument, PathNode, SelectionState, Vec2 } from "./types";
import { add, distance, midpoint, normalize, scale, subtract, vec } from "./vec";

type OffsetSample = {
  point: Vec2;
  tangent: Vec2;
  sourceNode?: PathNode;
  preserveCorner?: boolean;
};

export type InsetOptions = {
  dissolveCrossings?: boolean;
};

type CubicArcTable = {
  start: PathNode;
  end: PathNode;
  length: number;
  points: Array<{
    t: number;
    length: number;
    point: Vec2;
  }>;
};

type OffsetArcPoint = {
  point: Vec2;
  tangent: Vec2;
  length: number;
};

const TARGET_OFFSET_SAMPLE_SPACING = 28;

export type InsetStartResult = {
  document: BezziatorDocument;
  selection: SelectionState;
  changedCount: number;
  startPoint: Vec2 | null;
  message: string;
};

export const beginInset = (document: BezziatorDocument, selection: SelectionState): InsetStartResult => {
  const target = insetTargets(document, selection);
  if (target.kind !== "ok") {
    return {
      document,
      selection,
      changedCount: 0,
      startPoint: null,
      message: target.message
    };
  }
  const updated = cloneDocument(document);
  updated.paths = [...updated.paths, ...target.paths];
  const pathRefs: ControlElementRef[] = target.paths.map((path) => ({ kind: "path", pathId: path.id }));
  return {
    document: updated,
    selection: { selected: new Set(pathRefs.map(refKey)), active: pathRefs.at(-1) ?? null },
    changedCount: target.paths.length,
    startPoint: midpoint(target.paths.flatMap((path) => path.nodes.map((node) => node.position))),
    message: target.message
  };
};

const insetTargets = (
  document: BezziatorDocument,
  selection: SelectionState
): { kind: "ok"; paths: EditablePath[]; message: string } | { kind: "error"; message: string } => {
  const segmentPaths = duplicateSelectedSegments(document, selection);
  if (segmentPaths.length > 0) {
    return { kind: "ok", paths: segmentPaths, message: "Inset selected segments" };
  }

  const pathIds = new Set<string>();
  [...selection.selected].forEach((key) => {
    const ref = parseRefKey(key);
    if (ref) {
      pathIds.add(ref.pathId);
    }
  });
  if (pathIds.size !== 1) {
    return { kind: "error", message: "Select exactly one path or nodes from one path to inset" };
  }
  const pathId = [...pathIds][0]!;
  const path = document.paths.find((candidate) => candidate.id === pathId);
  if (!path) {
    return { kind: "error", message: "Select a path to inset" };
  }
  if (!path.closed || path.nodes.length < 3) {
    return { kind: "error", message: "Inset requires one closed path" };
  }
  return { kind: "ok", paths: [duplicateClosedPath(path)], message: "Inset closed path" };
};

export const applyInsetOffset = (
  document: BezziatorDocument,
  selection: SelectionState,
  amount: number,
  options: InsetOptions = {}
): BezziatorDocument => {
  const selectedPathIds = new Set(
    [...selection.selected]
    .map(parseRefKey)
      .flatMap((ref) => (ref?.kind === "path" ? [ref.pathId] : []))
  );
  if (selectedPathIds.size === 0) {
    return cloneDocument(document);
  }
  const updated = cloneDocument(document);
  updated.paths = updated.paths.map((path) =>
    selectedPathIds.has(path.id) ? offsetPath(path, amount, options) : path
  );
  return updated;
};

export const offsetPath = (path: EditablePath, amount: number, options: InsetOptions = {}): EditablePath => {
  if (amount === 0 || path.nodes.length < 2 || (path.closed && path.nodes.length < 3)) {
    return clonePathWithNodes(path, path.nodes.map(cloneNode));
  }
  return clonePathWithNodes(
    path,
    path.closed ? sampledClosedOffsetNodes(path, amount, options) : sampledOpenOffsetNodes(path, amount, options)
  );
};

export const offsetClosedPath = offsetPath;

export const signedInsetAmount = (startPointer: Vec2, currentPointer: Vec2, pivot: Vec2): number => {
  const startRadius = distance(startPointer, pivot);
  const currentRadius = distance(currentPointer, pivot);
  if (startRadius > 1e-6 || currentRadius > 1e-6) {
    return currentRadius - startRadius;
  }
  return currentPointer.x - startPointer.x;
};

const duplicateClosedPath = (path: EditablePath): EditablePath => {
  const duplicate = createPath(path.nodes.map(cloneNodeWithNewId), true);
  duplicate.fill = path.fill;
  duplicate.stroke = path.stroke;
  duplicate.strokeWidth = path.strokeWidth;
  return duplicate;
};

const duplicateSelectedSegments = (document: BezziatorDocument, selection: SelectionState): EditablePath[] => {
  const segmentsByPath = new Map<string, Set<string>>();
  [...selection.selected].forEach((key) => {
    const ref = parseRefKey(key);
    if (ref?.kind !== "segment") {
      return;
    }
    const ids = segmentsByPath.get(ref.pathId) ?? new Set<string>();
    ids.add(ref.startNodeId);
    segmentsByPath.set(ref.pathId, ids);
  });

  const duplicates: EditablePath[] = [];
  segmentsByPath.forEach((startNodeIds, pathId) => {
    const path = document.paths.find((candidate) => candidate.id === pathId);
    if (!path) {
      return;
    }
    duplicates.push(...duplicateSegmentRuns(path, startNodeIds));
  });
  return duplicates;
};

const duplicateSegmentRuns = (path: EditablePath, startNodeIds: Set<string>): EditablePath[] => {
  const segmentIndexes = [...startNodeIds]
    .map((nodeId) => path.nodes.findIndex((node) => node.id === nodeId))
    .filter((index) => index >= 0 && (path.closed || index < path.nodes.length - 1));
  if (segmentIndexes.length === 0) {
    return [];
  }
  if (path.closed && segmentIndexes.length === path.nodes.length) {
    return [duplicateClosedPath(path)];
  }
  return segmentRuns(segmentIndexes, path.nodes.length, path.closed).map((run) => duplicateSegmentRun(path, run));
};

const segmentRuns = (segmentIndexes: number[], nodeCount: number, closed: boolean): number[][] => {
  const selected = new Set(segmentIndexes);
  const orderedIndexes = closed ? closedSegmentOrder(selected, nodeCount) : [...selected].sort((a, b) => a - b);
  const runs: number[][] = [];
  let current: number[] = [];
  orderedIndexes.forEach((index) => {
    const previous = current.at(-1);
    const adjacent = previous === undefined || (closed ? (previous + 1) % nodeCount === index : previous + 1 === index);
    if (!adjacent) {
      runs.push(current);
      current = [];
    }
    current.push(index);
  });
  if (current.length > 0) {
    runs.push(current);
  }
  return runs;
};

const closedSegmentOrder = (selected: Set<number>, nodeCount: number): number[] => {
  const firstBreak = Array.from({ length: nodeCount }, (_, index) => index).find((index) => !selected.has(index));
  const start = firstBreak === undefined ? 0 : (firstBreak + 1) % nodeCount;
  return Array.from({ length: nodeCount }, (_, offset) => (start + offset) % nodeCount).filter((index) => selected.has(index));
};

const duplicateSegmentRun = (path: EditablePath, run: number[]): EditablePath => {
  const nodes = [path.nodes[run[0]!]!, ...run.map((index) => path.nodes[(index + 1) % path.nodes.length]!)].map(cloneNodeWithNewId);
  nodes[0]!.handleIn = vec();
  nodes.at(-1)!.handleOut = vec();
  const duplicate = createPath(nodes, false);
  duplicate.fill = path.fill;
  duplicate.stroke = path.stroke;
  duplicate.strokeWidth = path.strokeWidth;
  return duplicate;
};

const sampledClosedOffsetNodes = (path: EditablePath, amount: number, options: InsetOptions): PathNode[] => {
  const orientation = signedArea(path.nodes.map((node) => node.position)) >= 0 ? 1 : -1;
  const samples = removeDuplicateClosingSample(sampleClosedOffsetPath(path, amount, orientation));
  return samplesToOffsetNodes(options.dissolveCrossings ? dissolveCrossingSamples(samples, true) : samples, true);
};

const sampledOpenOffsetNodes = (path: EditablePath, amount: number, options: InsetOptions): PathNode[] => {
  const samples = sampleOpenOffsetPath(path, amount);
  return samplesToOffsetNodes(options.dissolveCrossings ? dissolveCrossingSamples(samples, false) : samples, false);
};

const sampleClosedOffsetPath = (path: EditablePath, amount: number, orientation: 1 | -1): OffsetSample[] => {
  const segmentTables = closedSegmentTables(path);
  const preservedIndexes = path.nodes
    .map((node, index) => shouldPreserveInsetCorner(node) ? index : null)
    .filter((index): index is number => index !== null);
  if (preservedIndexes.length === 0) {
    const segmentIndexes = segmentTables.map((_, index) => index);
    const arc = closedOffsetArc(segmentTables, segmentIndexes, amount, orientation);
    const intervalCount = intervalCountForLength(arc.at(-1)!.length, path.nodes.length);
    return Array.from({ length: intervalCount }, (_, step) =>
      sampleOffsetArcAtDistance(arc, arc.at(-1)!.length * step / intervalCount)
    );
  }
  return preservedIndexes.flatMap((startIndex, preservedIndex) => {
    const endIndex = preservedIndexes[(preservedIndex + 1) % preservedIndexes.length]!;
    const segmentIndexes = cyclicIndexes(startIndex, endIndex, path.nodes.length);
    const arc = offsetArcBetweenCorners(
      path,
      segmentTables,
      segmentIndexes,
      path.nodes[startIndex]!,
      path.nodes[endIndex]!,
      amount,
      orientation
    );
    const length = arc.at(-1)!.length;
    const intervalCount = intervalCountForLength(length);
    const startNode = path.nodes[startIndex]!;
    return [
      {
        point: arc[0]!.point,
        tangent: cubicTangent(startNode, path.nodes[(startIndex + 1) % path.nodes.length]!, 0),
        sourceNode: startNode,
        preserveCorner: true
      },
      ...Array.from({ length: Math.max(0, intervalCount - 1) }, (_, step) =>
        sampleOffsetArcAtDistance(arc, length * (step + 1) / intervalCount)
      )
    ];
  });
};

const sampleOpenOffsetPath = (path: EditablePath, amount: number): OffsetSample[] => {
  const segmentTables = openSegmentTables(path);
  const segmentIndexes = segmentTables.map((_, index) => index);
  const arc = openOffsetArc(segmentTables, segmentIndexes, amount);
  const length = arc.at(-1)!.length;
  const intervalCount = intervalCountForLength(length);
  return Array.from({ length: intervalCount + 1 }, (_, step) =>
    sampleOffsetArcAtDistance(arc, length * step / intervalCount)
  );
};

const closedSegmentTables = (path: EditablePath): CubicArcTable[] =>
  path.nodes.map((node, index) => cubicArcTable(node, path.nodes[(index + 1) % path.nodes.length]!));

const openSegmentTables = (path: EditablePath): CubicArcTable[] =>
  path.nodes.slice(0, -1).map((node, index) => cubicArcTable(node, path.nodes[index + 1]!));

const cubicArcTable = (start: PathNode, end: PathNode): CubicArcTable => {
  const steps = arcTableStepsForSegment(start, end);
  const points: CubicArcTable["points"] = [{ t: 0, length: 0, point: start.position }];
  let lengthAtT = 0;
  for (let step = 1; step <= steps; step += 1) {
    const t = step / steps;
    const point = cubicPoint(start, end, t);
    lengthAtT += distance(points.at(-1)!.point, point);
    points.push({ t, length: lengthAtT, point });
  }
  return { start, end, length: lengthAtT, points };
};

const arcTableStepsForSegment = (start: PathNode, end: PathNode): number => {
  const chord = distance(start.position, end.position);
  const controlLength = distance(start.position, add(start.position, start.handleOut)) +
    distance(add(start.position, start.handleOut), add(end.position, end.handleIn)) +
    distance(add(end.position, end.handleIn), end.position);
  const curvature = Math.max(0, controlLength - chord);
  return Math.max(12, Math.min(96, Math.ceil((chord + curvature * 1.5) / 8)));
};

const cyclicIndexes = (start: number, end: number, count: number): number[] => {
  const indexes: number[] = [];
  let index = start;
  do {
    indexes.push(index);
    index = (index + 1) % count;
  } while (index !== end);
  return indexes;
};

const intervalCountForLength = (length: number, minimum = 1): number =>
  Math.max(minimum, Math.ceil(length / TARGET_OFFSET_SAMPLE_SPACING));

const offsetArcBetweenCorners = (
  path: EditablePath,
  segmentTables: CubicArcTable[],
  segmentIndexes: number[],
  startNode: PathNode,
  endNode: PathNode,
  amount: number,
  orientation: 1 | -1
): OffsetArcPoint[] => {
  const points: OffsetArcPoint[] = [{
    point: offsetCornerPoint(path, startNode, amount, orientation),
    tangent: cubicTangent(segmentTables[segmentIndexes[0]!]!.start, segmentTables[segmentIndexes[0]!]!.end, 0),
    length: 0
  }];
  segmentIndexes.forEach((segmentIndex) => {
    const table = segmentTables[segmentIndex]!;
    appendOffsetArcSamples(
      points,
      table,
      amount,
      (tangent) => outwardNormal(tangent, orientation),
      false
    );
  });
  appendOffsetArcPoint(points, {
    point: offsetCornerPoint(path, endNode, amount, orientation),
    tangent: cubicTangent(segmentTables[segmentIndexes.at(-1)!]!.start, segmentTables[segmentIndexes.at(-1)!]!.end, 1),
    length: 0
  });
  return points;
};

const closedOffsetArc = (
  segmentTables: CubicArcTable[],
  segmentIndexes: number[],
  amount: number,
  orientation: 1 | -1
): OffsetArcPoint[] => {
  const points: OffsetArcPoint[] = [];
  for (const segmentIndex of segmentIndexes) {
    const table = segmentTables[segmentIndex]!;
    appendOffsetArcSamples(points, table, amount, (tangent) => outwardNormal(tangent, orientation), false);
  }
  if (points.length > 1) {
    appendOffsetArcPoint(points, { ...points[0]!, length: 0 });
  }
  return points;
};

const openOffsetArc = (
  segmentTables: CubicArcTable[],
  segmentIndexes: number[],
  amount: number
): OffsetArcPoint[] => {
  const points: OffsetArcPoint[] = [];
  segmentIndexes.forEach((segmentIndex, runIndex) => {
    appendOffsetArcSamples(
      points,
      segmentTables[segmentIndex]!,
      amount,
      normalFromTangent,
      runIndex === segmentIndexes.length - 1
    );
  });
  return points;
};

const appendOffsetArcSamples = (
  points: OffsetArcPoint[],
  table: CubicArcTable,
  amount: number,
  normalForTangent: (tangent: Vec2) => Vec2,
  includeEnd: boolean
): void => {
  table.points.forEach((entry, index) => {
    if (points.length > 0 && index === 0) {
      return;
    }
    if (!includeEnd && index === table.points.length - 1) {
      return;
    }
    const tangent = cubicTangent(table.start, table.end, entry.t);
    appendOffsetArcPoint(points, {
      point: add(entry.point, scale(normalForTangent(tangent), amount)),
      tangent,
      length: 0
    });
  });
};

const appendOffsetArcPoint = (points: OffsetArcPoint[], point: OffsetArcPoint): void => {
  const previous = points.at(-1);
  points.push({
    ...point,
    length: previous ? previous.length + distance(previous.point, point.point) : 0
  });
};

const sampleOffsetArcAtDistance = (points: OffsetArcPoint[], targetDistance: number): OffsetSample => {
  const foundIndex = points.findIndex((point) => point.length >= targetDistance);
  const nextIndex = foundIndex >= 0 ? foundIndex : points.length - 1;
  if (nextIndex <= 0) {
    return {
      point: points[0]!.point,
      tangent: points[0]!.tangent
    };
  }
  const next = points[nextIndex]!;
  const previous = points[nextIndex - 1]!;
  const span = next.length - previous.length;
  const t = span <= 1e-6 ? 1 : (targetDistance - previous.length) / span;
  return {
    point: interpolate(previous.point, next.point, t),
    tangent: normalize(interpolate(previous.tangent, next.tangent, t))
  };
};

const interpolate = (a: Vec2, b: Vec2, t: number): Vec2 => add(a, scale(subtract(b, a), t));

const cubicPoint = (start: PathNode, end: PathNode, t: number): Vec2 => {
  const p0 = start.position;
  const p1 = add(start.position, start.handleOut);
  const p2 = add(end.position, end.handleIn);
  const p3 = end.position;
  const mt = 1 - t;
  return add(add(scale(p0, mt ** 3), scale(p1, 3 * mt ** 2 * t)), add(scale(p2, 3 * mt * t ** 2), scale(p3, t ** 3)));
};

const cubicTangent = (start: PathNode, end: PathNode, t: number): Vec2 => {
  const p0 = start.position;
  const p1 = add(start.position, start.handleOut);
  const p2 = add(end.position, end.handleIn);
  const p3 = end.position;
  const mt = 1 - t;
  const tangent = add(
    add(scale(subtract(p1, p0), 3 * mt ** 2), scale(subtract(p2, p1), 6 * mt * t)),
    scale(subtract(p3, p2), 3 * t ** 2)
  );
  const normalized = normalize(tangent);
  if (normalized.x !== 0 || normalized.y !== 0) {
    return normalized;
  }
  return normalize(subtract(end.position, start.position));
};

const outwardNormal = (tangent: Vec2, orientation: 1 | -1): Vec2 => {
  if (orientation >= 0) {
    return normalFromTangent(tangent);
  }
  return normalize(vec(-tangent.y, tangent.x));
};

const normalFromTangent = (tangent: Vec2): Vec2 => normalize(vec(tangent.y, -tangent.x));

const shouldPreserveInsetCorner = (node: PathNode): boolean =>
  node.pairConstraint === "independent" ||
  node.handleInBehavior === "vector" ||
  node.handleOutBehavior === "vector";

const offsetCornerPoint = (
  path: EditablePath,
  node: PathNode,
  amount: number,
  orientation: 1 | -1
): Vec2 => {
  const index = path.nodes.findIndex((candidate) => candidate.id === node.id);
  const previous = path.nodes[(index - 1 + path.nodes.length) % path.nodes.length]!;
  const next = path.nodes[(index + 1) % path.nodes.length]!;
  const incomingTangent = cornerIncomingTangent(previous, node);
  const outgoingTangent = cornerOutgoingTangent(node, next);
  const incomingPoint = add(node.position, scale(outwardNormal(incomingTangent, orientation), amount));
  const outgoingPoint = add(node.position, scale(outwardNormal(outgoingTangent, orientation), amount));
  return lineIntersection(incomingPoint, incomingTangent, outgoingPoint, outgoingTangent) ??
    midpoint([incomingPoint, outgoingPoint]);
};

const cornerIncomingTangent = (previous: PathNode, node: PathNode): Vec2 => {
  const incomingHandle = nonzeroDirection(scale(node.handleIn, -1));
  if (incomingHandle) {
    return incomingHandle;
  }
  const adjacentHandleEndpoint = add(previous.position, previous.handleOut);
  const adjacentHandleRay = nonzeroDirection(subtract(node.position, adjacentHandleEndpoint));
  if (adjacentHandleRay) {
    return adjacentHandleRay;
  }
  return normalize(subtract(node.position, previous.position));
};

const cornerOutgoingTangent = (node: PathNode, next: PathNode): Vec2 => {
  const outgoingHandle = nonzeroDirection(node.handleOut);
  if (outgoingHandle) {
    return outgoingHandle;
  }
  const adjacentHandleEndpoint = add(next.position, next.handleIn);
  const adjacentHandleRay = nonzeroDirection(subtract(adjacentHandleEndpoint, node.position));
  if (adjacentHandleRay) {
    return adjacentHandleRay;
  }
  return normalize(subtract(next.position, node.position));
};

const nonzeroDirection = (value: Vec2): Vec2 | null => {
  const normalized = normalize(value);
  return normalized.x === 0 && normalized.y === 0 ? null : normalized;
};

const lineIntersection = (a: Vec2, directionA: Vec2, b: Vec2, directionB: Vec2): Vec2 | null => {
  const cross = crossProduct(directionA, directionB);
  if (Math.abs(cross) <= 1e-6) {
    return null;
  }
  const delta = subtract(b, a);
  const t = crossProduct(delta, directionB) / cross;
  return add(a, scale(directionA, t));
};

const crossProduct = (a: Vec2, b: Vec2): number => a.x * b.y - a.y * b.x;

const removeDuplicateClosingSample = (
  samples: OffsetSample[]
): OffsetSample[] =>
  samples.filter((sample, index) => index === 0 || distance(sample.point, samples[index - 1]!.point) > 1e-6);

const dissolveCrossingSamples = (samples: OffsetSample[], closed: boolean): OffsetSample[] => {
  let current = removeConsecutiveDuplicateSamples(samples);
  const minimumSamples = closed ? 3 : 2;
  for (let iteration = 0; iteration < samples.length && current.length >= minimumSamples; iteration += 1) {
    const crossing = firstSampleCrossing(current, closed);
    if (!crossing) {
      return current;
    }
    const dissolved = dissolveSampleCrossing(current, crossing, closed);
    if (dissolved.length < minimumSamples || dissolved.length >= current.length) {
      return current;
    }
    current = removeConsecutiveDuplicateSamples(dissolved);
  }
  return current;
};

type SampleCrossing = {
  firstSegment: number;
  secondSegment: number;
  firstT: number;
  secondT: number;
  point: Vec2;
};

const firstSampleCrossing = (samples: OffsetSample[], closed: boolean): SampleCrossing | null => {
  const segmentCount = closed ? samples.length : samples.length - 1;
  let best: SampleCrossing | null = null;
  for (let first = 0; first < segmentCount; first += 1) {
    const firstStart = samples[first]!;
    const firstEnd = samples[(first + 1) % samples.length]!;
    for (let second = first + 1; second < segmentCount; second += 1) {
      if (sampleSegmentsAdjacent(first, second, segmentCount, closed)) {
        continue;
      }
      const secondStart = samples[second]!;
      const secondEnd = samples[(second + 1) % samples.length]!;
      const intersection = sampleSegmentIntersection(firstStart.point, firstEnd.point, secondStart.point, secondEnd.point);
      if (!intersection || crossingTouchesSegmentEndpoint(intersection)) {
        continue;
      }
      const candidate = {
        firstSegment: first,
        secondSegment: second,
        firstT: intersection.firstT,
        secondT: intersection.secondT,
        point: intersection.point
      };
      if (
        !best ||
        candidate.firstSegment < best.firstSegment ||
        (candidate.firstSegment === best.firstSegment && candidate.firstT < best.firstT)
      ) {
        best = candidate;
      }
    }
  }
  return best;
};

const sampleSegmentsAdjacent = (first: number, second: number, segmentCount: number, closed: boolean): boolean => {
  if (Math.abs(first - second) <= 1) {
    return true;
  }
  return closed && first === 0 && second === segmentCount - 1;
};

const crossingTouchesSegmentEndpoint = (crossing: { firstT: number; secondT: number }): boolean =>
  crossing.firstT <= 1e-5 ||
  crossing.firstT >= 1 - 1e-5 ||
  crossing.secondT <= 1e-5 ||
  crossing.secondT >= 1 - 1e-5;

const sampleSegmentIntersection = (
  a: Vec2,
  b: Vec2,
  c: Vec2,
  d: Vec2
): { point: Vec2; firstT: number; secondT: number } | null => {
  const firstDirection = subtract(b, a);
  const secondDirection = subtract(d, c);
  const denominator = crossProduct(firstDirection, secondDirection);
  if (Math.abs(denominator) <= 1e-8) {
    return null;
  }
  const delta = subtract(c, a);
  const firstT = crossProduct(delta, secondDirection) / denominator;
  const secondT = crossProduct(delta, firstDirection) / denominator;
  if (firstT < -1e-6 || firstT > 1 + 1e-6 || secondT < -1e-6 || secondT > 1 + 1e-6) {
    return null;
  }
  return {
    point: add(a, scale(firstDirection, firstT)),
    firstT,
    secondT
  };
};

const dissolveSampleCrossing = (
  samples: OffsetSample[],
  crossing: SampleCrossing,
  closed: boolean
): OffsetSample[] => {
  const corner = crossingSample(samples, crossing);
  if (!closed) {
    return [
      ...samples.slice(0, crossing.firstSegment + 1),
      corner,
      ...samples.slice(crossing.secondSegment + 1)
    ];
  }

  const directLength = crossingArcLength(samples, crossing, "direct");
  const complementLength = crossingArcLength(samples, crossing, "complement");
  if (directLength <= complementLength) {
    return [
      ...samples.slice(0, crossing.firstSegment + 1),
      corner,
      ...samples.slice(crossing.secondSegment + 1)
    ];
  }
  return [
    corner,
    ...samples.slice(crossing.firstSegment + 1, crossing.secondSegment + 1)
  ];
};

const crossingSample = (samples: OffsetSample[], crossing: SampleCrossing): OffsetSample => ({
  point: crossing.point,
  tangent: normalize(add(
    interpolate(samples[crossing.firstSegment]!.tangent, samples[(crossing.firstSegment + 1) % samples.length]!.tangent, crossing.firstT),
    interpolate(samples[crossing.secondSegment]!.tangent, samples[(crossing.secondSegment + 1) % samples.length]!.tangent, crossing.secondT)
  )),
  preserveCorner: true
});

const crossingArcLength = (
  samples: OffsetSample[],
  crossing: SampleCrossing,
  side: "direct" | "complement"
): number => {
  const firstEnd = samples[(crossing.firstSegment + 1) % samples.length]!;
  const secondStart = samples[crossing.secondSegment]!;
  if (side === "direct") {
    let total = distance(crossing.point, firstEnd.point);
    for (let index = crossing.firstSegment + 1; index < crossing.secondSegment; index += 1) {
      total += distance(samples[index]!.point, samples[index + 1]!.point);
    }
    return total + distance(secondStart.point, crossing.point);
  }
  let total = distance(crossing.point, samples[(crossing.secondSegment + 1) % samples.length]!.point);
  let index = (crossing.secondSegment + 1) % samples.length;
  while (index !== crossing.firstSegment) {
    const next = (index + 1) % samples.length;
    total += distance(samples[index]!.point, samples[next]!.point);
    index = next;
  }
  return total + distance(samples[crossing.firstSegment]!.point, crossing.point);
};

const removeConsecutiveDuplicateSamples = (samples: OffsetSample[]): OffsetSample[] =>
  samples.filter((sample, index) => index === 0 || distance(sample.point, samples[index - 1]!.point) > 1e-5);

const samplesToOffsetNodes = (samples: OffsetSample[], closed: boolean): PathNode[] => {
  const nodes = samples.map((sample) => {
    const node = createNode(cloneVec(sample.point));
    if (sample.preserveCorner) {
      node.handleInBehavior = "vector";
      node.handleOutBehavior = "vector";
      node.pairConstraint = "independent";
    } else {
      node.handleInBehavior = "auto";
      node.handleOutBehavior = "auto";
      node.pairConstraint = "smooth";
    }
    return node;
  });
  nodes.forEach((node, index) => {
    const previous = index > 0 ? nodes[index - 1] : closed ? nodes.at(-1) : null;
    const next = index < nodes.length - 1 ? nodes[index + 1] : closed ? nodes[0] : null;
    if (node.handleInBehavior === "auto" || node.handleOutBehavior === "auto") {
      const tangent =
        previous && next
          ? normalize(subtract(next.position, previous.position))
          : next
            ? normalize(subtract(next.position, node.position))
            : previous
              ? normalize(subtract(node.position, previous.position))
              : vec();
      node.handleIn = previous && node.handleInBehavior === "auto"
        ? scale(tangent, -distance(previous.position, node.position) / 3)
        : previous
          ? scale(subtract(previous.position, node.position), 1 / 3)
          : vec();
      node.handleOut = next && node.handleOutBehavior === "auto"
        ? scale(tangent, distance(next.position, node.position) / 3)
        : next
          ? scale(subtract(next.position, node.position), 1 / 3)
          : vec();
      return;
    }
    node.handleIn = previous ? scale(subtract(previous.position, node.position), 1 / 3) : vec();
    node.handleOut = next ? scale(subtract(next.position, node.position), 1 / 3) : vec();
  });
  return nodes;
};

const signedArea = (positions: Vec2[]): number => {
  let area = 0;
  positions.forEach((point, index) => {
    const next = positions[(index + 1) % positions.length]!;
    area += point.x * next.y - next.x * point.y;
  });
  return area / 2;
};

const cloneNodeWithNewId = (node: PathNode): PathNode => ({
  ...cloneNode(node),
  id: createNode().id
});

const cloneNode = (node: PathNode): PathNode => ({
  ...node,
  position: cloneVec(node.position),
  handleIn: cloneVec(node.handleIn),
  handleOut: cloneVec(node.handleOut)
});

const clonePathWithNodes = (path: EditablePath, nodes: PathNode[]): EditablePath => ({
  ...path,
  nodes
});

const cloneVec = (point: Vec2): Vec2 => vec(point.x, point.y);
