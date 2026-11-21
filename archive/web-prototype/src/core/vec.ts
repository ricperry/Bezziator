import type { Vec2 } from "./types";

export const vec = (x = 0, y = 0): Vec2 => ({ x, y });

export const add = (a: Vec2, b: Vec2): Vec2 => ({ x: a.x + b.x, y: a.y + b.y });

export const subtract = (a: Vec2, b: Vec2): Vec2 => ({ x: a.x - b.x, y: a.y - b.y });

export const scale = (value: Vec2, factor: number): Vec2 => ({
  x: value.x * factor,
  y: value.y * factor
});

export const multiply = (a: Vec2, b: Vec2): Vec2 => ({ x: a.x * b.x, y: a.y * b.y });

export const length = (value: Vec2): number => Math.hypot(value.x, value.y);

export const distance = (a: Vec2, b: Vec2): number => length(subtract(a, b));

export const normalize = (value: Vec2): Vec2 => {
  const magnitude = length(value);
  return magnitude === 0 ? vec() : scale(value, 1 / magnitude);
};

export const dot = (a: Vec2, b: Vec2): number => a.x * b.x + a.y * b.y;

export const lerp = (a: Vec2, b: Vec2, t: number): Vec2 => ({
  x: a.x + (b.x - a.x) * t,
  y: a.y + (b.y - a.y) * t
});

export const rotateAround = (point: Vec2, pivot: Vec2, radians: number): Vec2 => {
  const offset = subtract(point, pivot);
  const cos = Math.cos(radians);
  const sin = Math.sin(radians);
  return {
    x: pivot.x + offset.x * cos - offset.y * sin,
    y: pivot.y + offset.x * sin + offset.y * cos
  };
};

export const scaleAround = (point: Vec2, pivot: Vec2, factor: Vec2): Vec2 =>
  add(pivot, multiply(subtract(point, pivot), factor));

export const midpoint = (points: Vec2[]): Vec2 => {
  if (points.length === 0) {
    return vec();
  }
  const total = points.reduce((acc, point) => add(acc, point), vec());
  return scale(total, 1 / points.length);
};

export const boundsCenter = (points: Vec2[]): Vec2 => {
  if (points.length === 0) {
    return vec();
  }
  const xs = points.map((point) => point.x);
  const ys = points.map((point) => point.y);
  return vec((Math.min(...xs) + Math.max(...xs)) / 2, (Math.min(...ys) + Math.max(...ys)) / 2);
};

export const almostEqual = (a: number, b: number, epsilon = 1e-6): boolean =>
  Math.abs(a - b) <= epsilon;

export const vecAlmostEqual = (a: Vec2, b: Vec2, epsilon = 1e-6): boolean =>
  almostEqual(a.x, b.x, epsilon) && almostEqual(a.y, b.y, epsilon);

export const angleOf = (value: Vec2): number => Math.atan2(value.y, value.x);

export const fromAngle = (radians: number, magnitude: number): Vec2 =>
  vec(Math.cos(radians) * magnitude, Math.sin(radians) * magnitude);
