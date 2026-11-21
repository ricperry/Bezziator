import type { Vec2 } from "../core/types";
import { vec } from "../core/vec";

export type WorkspaceBounds = {
  width: number;
  height: number;
};

export const wrapWorkspaceScreenPoint = (point: Vec2, bounds: WorkspaceBounds): Vec2 =>
  vec(wrapAxis(point.x, bounds.width), wrapAxis(point.y, bounds.height));

const wrapAxis = (value: number, size: number): number => {
  if (size <= 0) {
    return value;
  }
  return ((value % size) + size) % size;
};
