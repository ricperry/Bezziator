import type { Vec2 } from "../core/types";
import { add, scale, subtract, vec } from "../core/vec";

export type ViewportState = {
  zoom: number;
  pan: Vec2;
};

export const defaultViewport = (): ViewportState => ({
  zoom: 1,
  pan: vec(80, 60)
});

export const pageToScreen = (point: Vec2, viewport: ViewportState): Vec2 =>
  add(scale(point, viewport.zoom), viewport.pan);

export const screenToPage = (point: Vec2, viewport: ViewportState): Vec2 =>
  scale(subtract(point, viewport.pan), 1 / viewport.zoom);

export const zoomAt = (viewport: ViewportState, screenPoint: Vec2, zoomFactor: number): ViewportState => {
  const before = screenToPage(screenPoint, viewport);
  const nextZoom = Math.max(0.1, Math.min(8, viewport.zoom * zoomFactor));
  const afterPan = subtract(screenPoint, scale(before, nextZoom));
  return {
    zoom: nextZoom,
    pan: afterPan
  };
};
