import type { EditablePath, BezziatorDocument, PathNode, Vec2 } from "./types";
import { createEmptyDocument, createNode, createPath } from "./document";
import { add, scale, subtract, vec } from "./vec";

type SvgToken = string;

type ParserState = {
  tokens: SvgToken[];
  index: number;
  command: string;
  current: Vec2;
  start: Vec2;
  lastCubicControl: Vec2 | null;
  lastQuadraticControl: Vec2 | null;
};

const commandPattern = /^[a-zA-Z]$/;

export const importSvgPathData = (pathData: string): EditablePath[] => {
  const tokens = tokenizePath(pathData);
  const state: ParserState = {
    tokens,
    index: 0,
    command: "",
    current: vec(),
    start: vec(),
    lastCubicControl: null,
    lastQuadraticControl: null
  };
  const paths: EditablePath[] = [];
  let nodes: PathNode[] = [];
  let closed = false;
  const pushPath = (): void => {
    if (nodes.length > 0) {
      paths.push(createPath(nodes, closed));
      nodes = [];
      closed = false;
    }
  };
  while (state.index < state.tokens.length) {
    const token = state.tokens[state.index];
    if (token && commandPattern.test(token)) {
      state.command = token;
      state.index += 1;
    }
    const command = state.command;
    const relative = command === command.toLowerCase();
    switch (command.toUpperCase()) {
      case "M": {
        const point = readPoint(state, relative);
        pushPath();
        const node = createNode(point);
        nodes.push(node);
        state.current = point;
        state.start = point;
        state.command = relative ? "l" : "L";
        break;
      }
      case "L": {
        const point = readPoint(state, relative);
        appendLine(nodes, state.current, point);
        state.current = point;
        clearControls(state);
        break;
      }
      case "H": {
        const x = readNumber(state);
        const point = vec(relative ? state.current.x + x : x, state.current.y);
        appendLine(nodes, state.current, point);
        state.current = point;
        clearControls(state);
        break;
      }
      case "V": {
        const y = readNumber(state);
        const point = vec(state.current.x, relative ? state.current.y + y : y);
        appendLine(nodes, state.current, point);
        state.current = point;
        clearControls(state);
        break;
      }
      case "C": {
        const c1 = readPoint(state, relative);
        const c2 = readPoint(state, relative);
        const point = readPoint(state, relative);
        appendCubic(nodes, c1, c2, point);
        state.current = point;
        state.lastCubicControl = c2;
        state.lastQuadraticControl = null;
        break;
      }
      case "S": {
        const c1 = state.lastCubicControl ? add(state.current, subtract(state.current, state.lastCubicControl)) : state.current;
        const c2 = readPoint(state, relative);
        const point = readPoint(state, relative);
        appendCubic(nodes, c1, c2, point);
        state.current = point;
        state.lastCubicControl = c2;
        state.lastQuadraticControl = null;
        break;
      }
      case "Q": {
        const q = readPoint(state, relative);
        const point = readPoint(state, relative);
        appendQuadratic(nodes, state.current, q, point);
        state.current = point;
        state.lastQuadraticControl = q;
        state.lastCubicControl = null;
        break;
      }
      case "T": {
        const q = state.lastQuadraticControl ? add(state.current, subtract(state.current, state.lastQuadraticControl)) : state.current;
        const point = readPoint(state, relative);
        appendQuadratic(nodes, state.current, q, point);
        state.current = point;
        state.lastQuadraticControl = q;
        state.lastCubicControl = null;
        break;
      }
      case "A": {
        const rx = readNumber(state);
        const ry = readNumber(state);
        const rotation = readNumber(state);
        const largeArc = readNumber(state);
        const sweep = readNumber(state);
        const point = readPoint(state, relative);
        arcToCubics(state.current, point, rx, ry, rotation, largeArc !== 0, sweep !== 0).forEach((cubic) => {
          appendCubic(nodes, cubic.c1, cubic.c2, cubic.p);
        });
        state.current = point;
        clearControls(state);
        break;
      }
      case "Z": {
        if (nodes.length > 1) {
          appendLine(nodes, state.current, state.start);
        }
        closed = true;
        state.current = state.start;
        clearControls(state);
        break;
      }
      default:
        state.index += 1;
    }
  }
  pushPath();
  return paths;
};

export const importSvgPathElement = (source: string): EditablePath[] => {
  const matches = [...source.matchAll(/<path\b[^>]*\sd=(["'])(.*?)\1[^>]*>/gi)];
  if (matches.length > 0) {
    return matches.flatMap((match) => importSvgPathData(match[2] ?? ""));
  }
  return importSvgPathData(source);
};

export const pathsToDocument = (paths: EditablePath[]): BezziatorDocument => ({
  ...createEmptyDocument(),
  paths
});

export const exportPathData = (path: EditablePath): string => {
  if (path.nodes.length === 0) {
    return "";
  }
  const parts = [`M ${formatPoint(path.nodes[0]!.position)}`];
  const segmentCount = path.closed ? path.nodes.length : path.nodes.length - 1;
  for (let index = 0; index < segmentCount; index += 1) {
    const start = path.nodes[index]!;
    const end = path.nodes[index + 1] ?? path.nodes[0]!;
    const c1 = add(start.position, start.handleOut);
    const c2 = add(end.position, end.handleIn);
    if (isLineLike(start, end)) {
      parts.push(`L ${formatPoint(end.position)}`);
    } else {
      parts.push(`C ${formatPoint(c1)} ${formatPoint(c2)} ${formatPoint(end.position)}`);
    }
  }
  if (path.closed) {
    parts.push("Z");
  }
  return parts.join(" ");
};

export const exportPathElement = (path: EditablePath): string =>
  `<path d="${exportPathData(path)}" fill="${path.fill}" stroke="${path.stroke}" stroke-width="${trimNumber(path.strokeWidth)}" />`;

export const exportSvgDocument = (document: BezziatorDocument): string => {
  const paths = document.paths.map(exportPathElement).join("\n  ");
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${document.page.width}" height="${document.page.height}" viewBox="0 0 ${document.page.width} ${document.page.height}">\n  ${paths}\n</svg>`;
};

const tokenizePath = (pathData: string): SvgToken[] =>
  pathData.match(/[a-zA-Z]|[-+]?(?:\d*\.\d+|\d+\.?)(?:[eE][-+]?\d+)?/g) ?? [];

const readNumber = (state: ParserState): number => Number(state.tokens[state.index++]);

const readPoint = (state: ParserState, relative: boolean): Vec2 => {
  const point = vec(readNumber(state), readNumber(state));
  return relative ? add(state.current, point) : point;
};

const appendLine = (nodes: PathNode[], from: Vec2, to: Vec2): void => {
  if (nodes.length === 0) {
    nodes.push(createNode(from));
  }
  const previous = nodes[nodes.length - 1]!;
  previous.handleOut = scale(subtract(to, from), 1 / 3);
  previous.handleOutBehavior = "vector";
  const node = createNode(to);
  node.handleIn = scale(subtract(from, to), 1 / 3);
  node.handleInBehavior = "vector";
  nodes.push(node);
};

const appendCubic = (nodes: PathNode[], c1: Vec2, c2: Vec2, point: Vec2): void => {
  const previous = nodes[nodes.length - 1];
  if (!previous) {
    nodes.push(createNode(point));
    return;
  }
  previous.handleOut = subtract(c1, previous.position);
  const node = createNode(point);
  node.handleIn = subtract(c2, point);
  nodes.push(node);
};

const appendQuadratic = (nodes: PathNode[], current: Vec2, control: Vec2, point: Vec2): void => {
  appendCubic(nodes, add(current, scale(subtract(control, current), 2 / 3)), add(point, scale(subtract(control, point), 2 / 3)), point);
};

const clearControls = (state: ParserState): void => {
  state.lastCubicControl = null;
  state.lastQuadraticControl = null;
};

const formatPoint = (point: Vec2): string => `${trimNumber(point.x)} ${trimNumber(point.y)}`;

const trimNumber = (value: number): string => {
  const rounded = Math.round(value * 1000) / 1000;
  return Object.is(rounded, -0) ? "0" : String(rounded);
};

const isLineLike = (start: PathNode, end: PathNode): boolean =>
  start.handleOutBehavior === "vector" && end.handleInBehavior === "vector";

type ArcCubic = { c1: Vec2; c2: Vec2; p: Vec2 };

const arcToCubics = (
  from: Vec2,
  to: Vec2,
  rxInput: number,
  ryInput: number,
  xAxisRotation: number,
  largeArc: boolean,
  sweep: boolean
): ArcCubic[] => {
  if (rxInput === 0 || ryInput === 0 || (from.x === to.x && from.y === to.y)) {
    return [{ c1: add(from, scale(subtract(to, from), 1 / 3)), c2: add(to, scale(subtract(from, to), 1 / 3)), p: to }];
  }
  const phi = (xAxisRotation * Math.PI) / 180;
  const cosPhi = Math.cos(phi);
  const sinPhi = Math.sin(phi);
  let rx = Math.abs(rxInput);
  let ry = Math.abs(ryInput);
  const dx = (from.x - to.x) / 2;
  const dy = (from.y - to.y) / 2;
  const x1p = cosPhi * dx + sinPhi * dy;
  const y1p = -sinPhi * dx + cosPhi * dy;
  const radiusScale = x1p ** 2 / rx ** 2 + y1p ** 2 / ry ** 2;
  if (radiusScale > 1) {
    const factor = Math.sqrt(radiusScale);
    rx *= factor;
    ry *= factor;
  }
  const sign = largeArc === sweep ? -1 : 1;
  const numerator = rx ** 2 * ry ** 2 - rx ** 2 * y1p ** 2 - ry ** 2 * x1p ** 2;
  const denominator = rx ** 2 * y1p ** 2 + ry ** 2 * x1p ** 2;
  const centerFactor = sign * Math.sqrt(Math.max(0, numerator / denominator));
  const cxp = (centerFactor * rx * y1p) / ry;
  const cyp = (-centerFactor * ry * x1p) / rx;
  const center = vec(
    cosPhi * cxp - sinPhi * cyp + (from.x + to.x) / 2,
    sinPhi * cxp + cosPhi * cyp + (from.y + to.y) / 2
  );
  const startVector = vec((x1p - cxp) / rx, (y1p - cyp) / ry);
  const endVector = vec((-x1p - cxp) / rx, (-y1p - cyp) / ry);
  let startAngle = Math.atan2(startVector.y, startVector.x);
  let deltaAngle = Math.atan2(
    startVector.x * endVector.y - startVector.y * endVector.x,
    startVector.x * endVector.x + startVector.y * endVector.y
  );
  if (!sweep && deltaAngle > 0) {
    deltaAngle -= Math.PI * 2;
  }
  if (sweep && deltaAngle < 0) {
    deltaAngle += Math.PI * 2;
  }
  const segmentCount = Math.ceil(Math.abs(deltaAngle) / (Math.PI / 2));
  const segmentAngle = deltaAngle / segmentCount;
  const cubics: ArcCubic[] = [];
  for (let index = 0; index < segmentCount; index += 1) {
    const nextAngle = startAngle + segmentAngle;
    cubics.push(arcSegmentToCubic(center, rx, ry, phi, startAngle, nextAngle));
    startAngle = nextAngle;
  }
  return cubics;
};

const arcSegmentToCubic = (center: Vec2, rx: number, ry: number, phi: number, start: number, end: number): ArcCubic => {
  const alpha = (4 / 3) * Math.tan((end - start) / 4);
  const p1Unit = vec(Math.cos(start) - alpha * Math.sin(start), Math.sin(start) + alpha * Math.cos(start));
  const p2Unit = vec(Math.cos(end) + alpha * Math.sin(end), Math.sin(end) - alpha * Math.cos(end));
  const p3 = ellipsePoint(center, rx, ry, phi, end);
  return {
    c1: ellipseUnitToPoint(center, rx, ry, phi, p1Unit),
    c2: ellipseUnitToPoint(center, rx, ry, phi, p2Unit),
    p: p3
  };
};

const ellipsePoint = (center: Vec2, rx: number, ry: number, phi: number, angle: number): Vec2 =>
  ellipseUnitToPoint(center, rx, ry, phi, vec(Math.cos(angle), Math.sin(angle)));

const ellipseUnitToPoint = (center: Vec2, rx: number, ry: number, phi: number, point: Vec2): Vec2 => {
  const cosPhi = Math.cos(phi);
  const sinPhi = Math.sin(phi);
  return vec(
    center.x + rx * point.x * cosPhi - ry * point.y * sinPhi,
    center.y + rx * point.x * sinPhi + ry * point.y * cosPhi
  );
};
