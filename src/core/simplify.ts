import { cloneDocument, createId } from "./document";
import { parseRefKey, refKey } from "./refs";
import type { BezziatorDocument, EditablePath, PathNode, SelectionState, Vec2 } from "./types";
import { add, distance, dot, length, normalize, scale, subtract, vec } from "./vec";

type IndexedSample = {
  point: Vec2;
  index: number;
};

type FittedSegment = {
  handleOut: Vec2;
  handleIn: Vec2;
};

export type SimplifyResult = {
  document: BezziatorDocument;
  selection: SelectionState;
  eligibleCount: number;
  changedCount: number;
  removedNodeCount: number;
  maxDeviation: number;
};

const SAMPLES_PER_SEGMENT = 12;
const FIT_POLYLINE_STEPS = 16;
const MAX_REFINE_PASSES = 24;
const EPSILON = 1e-6;

export const simplifySelection = (
  document: BezziatorDocument,
  selection: SelectionState,
  tolerance: number
): SimplifyResult => {
  const selectedPathIds = pathIdsForSelection(selection);
  if (selectedPathIds.size === 0) {
    return {
      document: cloneDocument(document),
      selection,
      eligibleCount: 0,
      changedCount: 0,
      removedNodeCount: 0,
      maxDeviation: 0
    };
  }
  let eligibleCount = 0;
  let changedCount = 0;
  let removedNodeCount = 0;
  let maxDeviation = 0;
  const nextSelected = new Set(selection.selected);
  let nextActive = selection.active;
  const paths = document.paths.map((path) => {
    if (!selectedPathIds.has(path.id) || path.nodes.length <= minimumNodeCount(path)) {
      return path;
    }
    eligibleCount += 1;
    const simplified = simplifyPath(path, Math.max(0, tolerance));
    maxDeviation = Math.max(maxDeviation, simplified.maxDeviation);
    if (simplified.path.nodes.length >= path.nodes.length) {
      return path;
    }
    changedCount += 1;
    removedNodeCount += path.nodes.length - simplified.path.nodes.length;
    clearPathSelection(nextSelected, path.id);
    const pathRef = { kind: "path" as const, pathId: path.id };
    nextSelected.add(refKey(pathRef));
    nextActive = pathRef;
    return simplified.path;
  });
  return {
    document: { ...document, paths },
    selection: { selected: nextSelected, active: nextActive },
    eligibleCount,
    changedCount,
    removedNodeCount,
    maxDeviation
  };
};

export const simplifyPath = (
  path: EditablePath,
  tolerance: number
): { path: EditablePath; maxDeviation: number } => {
  const minimum = minimumNodeCount(path);
  if (path.nodes.length <= minimum) {
    return { path, maxDeviation: 0 };
  }
  const samples = samplePath(path);
  if (samples.length <= minimum) {
    return { path, maxDeviation: 0 };
  }
  let retained = ensureMinimumRetained(
    rdpSampleIndices(samples, tolerance),
    samples,
    minimum,
    path.closed
  );
  let fitted = fitPathFromSamples(path, samples, retained);
  let deviation = maximumPathDeviation(samples, fitted);
  let pass = 0;
  while (deviation.distance > tolerance && pass < MAX_REFINE_PASSES) {
    if (retained.includes(deviation.sampleIndex)) {
      break;
    }
    retained = [...retained, deviation.sampleIndex].sort((a, b) => a - b);
    fitted = fitPathFromSamples(path, samples, retained);
    deviation = maximumPathDeviation(samples, fitted);
    pass += 1;
  }
  return {
    path: fitted.nodes.length < path.nodes.length ? fitted : path,
    maxDeviation: deviation.distance
  };
};

export const simplifyToleranceFromDrag = (document: BezziatorDocument, selection: SelectionState, dragDistance: number): number => {
  const diagonal = Math.max(1, selectedPathDiagonal(document, selection));
  const conservative = diagonal * 0.001;
  const progress = Math.max(0, dragDistance) / (Math.max(1, dragDistance) + 300);
  return conservative + diagonal * 0.08 * progress * progress;
};

const pathIdsForSelection = (selection: SelectionState): Set<string> =>
  new Set(
    [...selection.selected].flatMap((key) => {
      const ref = parseRefKey(key);
      return ref ? [ref.pathId] : [];
    })
  );

const clearPathSelection = (selected: Set<string>, pathId: string): void => {
  [...selected].forEach((key) => {
    const ref = parseRefKey(key);
    if (ref?.pathId === pathId) {
      selected.delete(key);
    }
  });
};

const minimumNodeCount = (path: EditablePath): number =>
  path.closed ? 3 : 2;

const samplePath = (path: EditablePath): IndexedSample[] => {
  const samples: IndexedSample[] = [];
  const segmentCount = path.closed ? path.nodes.length : path.nodes.length - 1;
  let sampleIndex = 0;
  for (let segmentIndex = 0; segmentIndex < segmentCount; segmentIndex += 1) {
    const start = path.nodes[segmentIndex]!;
    const end = path.nodes[segmentIndex + 1] ?? path.nodes[0]!;
    for (let step = 0; step < SAMPLES_PER_SEGMENT; step += 1) {
      if (segmentIndex > 0 && step === 0) {
        continue;
      }
      samples.push({
        point: cubicPoint(
          start.position,
          add(start.position, start.handleOut),
          add(end.position, end.handleIn),
          end.position,
          step / SAMPLES_PER_SEGMENT
        ),
        index: sampleIndex
      });
      sampleIndex += 1;
    }
  }
  if (path.closed) {
    samples.push({ point: path.nodes[0]!.position, index: sampleIndex });
  } else if (path.nodes.length > 0) {
    samples.push({ point: path.nodes.at(-1)!.position, index: sampleIndex });
  }
  return samples;
};

const rdpSampleIndices = (samples: IndexedSample[], tolerance: number): number[] => {
  if (samples.length <= 2) {
    return samples.map((sample) => sample.index);
  }
  const retained = new Set<number>([samples[0]!.index, samples.at(-1)!.index]);
  rdpRange(samples, 0, samples.length - 1, tolerance, retained);
  return [...retained].sort((a, b) => a - b);
};

const rdpRange = (
  samples: IndexedSample[],
  startIndex: number,
  endIndex: number,
  tolerance: number,
  retained: Set<number>
): void => {
  if (endIndex - startIndex <= 1) {
    return;
  }
  const start = samples[startIndex]!.point;
  const end = samples[endIndex]!.point;
  let furthestIndex = -1;
  let furthestDistance = -1;
  for (let index = startIndex + 1; index < endIndex; index += 1) {
    const currentDistance = distanceToLineSegment(samples[index]!.point, start, end);
    if (currentDistance > furthestDistance) {
      furthestDistance = currentDistance;
      furthestIndex = index;
    }
  }
  if (furthestIndex < 0 || furthestDistance <= tolerance) {
    return;
  }
  retained.add(samples[furthestIndex]!.index);
  rdpRange(samples, startIndex, furthestIndex, tolerance, retained);
  rdpRange(samples, furthestIndex, endIndex, tolerance, retained);
};

const ensureMinimumRetained = (
  retained: number[],
  samples: IndexedSample[],
  minimum: number,
  closed: boolean
): number[] => {
  const unique = new Set(retained);
  const endIndex = samples.at(-1)!.index;
  if (closed) {
    unique.add(0);
    unique.add(endIndex);
  }
  const nonClosingCount = closed && unique.has(endIndex) ? unique.size - 1 : unique.size;
  if (nonClosingCount >= minimum) {
    return [...unique].sort((a, b) => a - b);
  }
  const usableEnd = closed ? samples.length - 2 : samples.length - 1;
  for (let offset = 0; offset < minimum; offset += 1) {
    unique.add(samples[Math.round((usableEnd * offset) / minimum)]!.index);
  }
  if (closed) {
    unique.add(endIndex);
  }
  return [...unique].sort((a, b) => a - b);
};

const fitPathFromSamples = (source: EditablePath, samples: IndexedSample[], retained: number[]): EditablePath => {
  const closingIndex = samples.at(-1)!.index;
  const anchorIndices = source.closed ? retained.filter((index) => index !== closingIndex) : retained;
  const nodes = anchorIndices.map((sampleIndex) => fittedNode(samples[sampleIndex]!.point));
  const segmentCount = source.closed ? nodes.length : nodes.length - 1;
  for (let segmentIndex = 0; segmentIndex < segmentCount; segmentIndex += 1) {
    const startSampleIndex = anchorIndices[segmentIndex]!;
    const endSampleIndex =
      segmentIndex + 1 < anchorIndices.length
        ? anchorIndices[segmentIndex + 1]!
        : closingIndex;
    const points = samples.slice(startSampleIndex, endSampleIndex + 1).map((sample) => sample.point);
    const fit = fitCubic(points);
    const startNode = nodes[segmentIndex]!;
    const endNode = nodes[segmentIndex + 1] ?? nodes[0]!;
    startNode.handleOut = fit.handleOut;
    endNode.handleIn = fit.handleIn;
  }
  return {
    ...source,
    nodes
  };
};

const fittedNode = (position: Vec2): PathNode => ({
  id: createId("node"),
  position,
  handleIn: vec(),
  handleOut: vec(),
  handleInBehavior: "free",
  handleOutBehavior: "free",
  pairConstraint: "independent"
});

const fitCubic = (points: Vec2[]): FittedSegment => {
  const start = points[0]!;
  const end = points.at(-1)!;
  if (points.length <= 2 || distance(start, end) <= EPSILON) {
    const handle = scale(subtract(end, start), 1 / 3);
    return { handleOut: handle, handleIn: scale(handle, -1) };
  }
  const startDirection = firstNonZeroDirection(points, 0, 1, subtract(end, start));
  const endDirection = firstNonZeroDirection(points, points.length - 1, -1, subtract(start, end));
  const parameters = chordParameters(points);
  let c00 = 0;
  let c01 = 0;
  let c11 = 0;
  let x0 = 0;
  let x1 = 0;
  points.forEach((point, index) => {
    const u = parameters[index]!;
    const mt = 1 - u;
    const b0 = mt ** 3;
    const b1 = 3 * mt ** 2 * u;
    const b2 = 3 * mt * u ** 2;
    const b3 = u ** 3;
    const a0 = scale(startDirection, b1);
    const a1 = scale(endDirection, b2);
    const base = add(scale(start, b0 + b1), scale(end, b2 + b3));
    const target = subtract(point, base);
    c00 += dot(a0, a0);
    c01 += dot(a0, a1);
    c11 += dot(a1, a1);
    x0 += dot(a0, target);
    x1 += dot(a1, target);
  });
  const determinant = c00 * c11 - c01 * c01;
  const fallbackLength = distance(start, end) / 3;
  if (Math.abs(determinant) <= EPSILON) {
    return {
      handleOut: scale(startDirection, fallbackLength),
      handleIn: scale(endDirection, fallbackLength)
    };
  }
  const alpha = Math.max(0, (x0 * c11 - x1 * c01) / determinant);
  const beta = Math.max(0, (c00 * x1 - c01 * x0) / determinant);
  return {
    handleOut: scale(startDirection, alpha || fallbackLength),
    handleIn: scale(endDirection, beta || fallbackLength)
  };
};

const chordParameters = (points: Vec2[]): number[] => {
  const lengths = [0];
  for (let index = 1; index < points.length; index += 1) {
    lengths[index] = lengths[index - 1]! + distance(points[index - 1]!, points[index]!);
  }
  const total = lengths.at(-1)!;
  if (total <= EPSILON) {
    return points.map((_, index) => index / Math.max(1, points.length - 1));
  }
  return lengths.map((value) => value / total);
};

const firstNonZeroDirection = (points: Vec2[], startIndex: number, step: 1 | -1, fallback: Vec2): Vec2 => {
  for (let index = startIndex + step; index >= 0 && index < points.length; index += step) {
    const candidate = subtract(points[index]!, points[index - step]!);
    if (length(candidate) > EPSILON) {
      return normalize(candidate);
    }
  }
  return normalize(fallback);
};

export const maximumPathDeviation = (
  originalSamples: IndexedSample[],
  fittedPath: EditablePath
): { distance: number; sampleIndex: number } => {
  const fittedPolyline = pathPolyline(fittedPath);
  let result = { distance: 0, sampleIndex: originalSamples[0]?.index ?? 0 };
  originalSamples.forEach((sample) => {
    const currentDistance = distanceToPolyline(sample.point, fittedPolyline);
    if (currentDistance > result.distance) {
      result = { distance: currentDistance, sampleIndex: sample.index };
    }
  });
  return result;
};

const pathPolyline = (path: EditablePath): Vec2[] => {
  const points: Vec2[] = [];
  const segmentCount = path.closed ? path.nodes.length : path.nodes.length - 1;
  for (let segmentIndex = 0; segmentIndex < segmentCount; segmentIndex += 1) {
    const start = path.nodes[segmentIndex]!;
    const end = path.nodes[segmentIndex + 1] ?? path.nodes[0]!;
    for (let step = 0; step < FIT_POLYLINE_STEPS; step += 1) {
      if (segmentIndex > 0 && step === 0) {
        continue;
      }
      points.push(
        cubicPoint(
          start.position,
          add(start.position, start.handleOut),
          add(end.position, end.handleIn),
          end.position,
          step / FIT_POLYLINE_STEPS
        )
      );
    }
  }
  if (path.closed && path.nodes.length > 0) {
    points.push(path.nodes[0]!.position);
  } else if (path.nodes.length > 0) {
    points.push(path.nodes.at(-1)!.position);
  }
  return points;
};

const distanceToPolyline = (point: Vec2, polyline: Vec2[]): number => {
  if (polyline.length === 0) {
    return Number.POSITIVE_INFINITY;
  }
  if (polyline.length === 1) {
    return distance(point, polyline[0]!);
  }
  let best = Number.POSITIVE_INFINITY;
  for (let index = 0; index < polyline.length - 1; index += 1) {
    best = Math.min(best, distanceToLineSegment(point, polyline[index]!, polyline[index + 1]!));
  }
  return best;
};

const distanceToLineSegment = (point: Vec2, start: Vec2, end: Vec2): number => {
  const segment = subtract(end, start);
  const segmentLengthSquared = dot(segment, segment);
  if (segmentLengthSquared <= EPSILON) {
    return distance(point, start);
  }
  const t = Math.max(0, Math.min(1, dot(subtract(point, start), segment) / segmentLengthSquared));
  return distance(point, add(start, scale(segment, t)));
};

const selectedPathDiagonal = (document: BezziatorDocument, selection: SelectionState): number => {
  const pathIds = pathIdsForSelection(selection);
  const points = document.paths
    .filter((path) => pathIds.has(path.id))
    .flatMap((path) => path.nodes.flatMap((node) => [node.position, add(node.position, node.handleIn), add(node.position, node.handleOut)]));
  if (points.length === 0) {
    return 1;
  }
  const xs = points.map((point) => point.x);
  const ys = points.map((point) => point.y);
  return Math.hypot(Math.max(...xs) - Math.min(...xs), Math.max(...ys) - Math.min(...ys));
};

const cubicPoint = (p0: Vec2, p1: Vec2, p2: Vec2, p3: Vec2, t: number): Vec2 => {
  const mt = 1 - t;
  return add(
    add(scale(p0, mt ** 3), scale(p1, 3 * mt ** 2 * t)),
    add(scale(p2, 3 * mt * t ** 2), scale(p3, t ** 3))
  );
};
