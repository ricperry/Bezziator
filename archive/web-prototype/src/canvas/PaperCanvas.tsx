import paper from "paper";
import { forwardRef, useEffect, useImperativeHandle, useRef, type Dispatch } from "react";
import { boxSelect, connectedSelectionRefs, selectShortestAnchorPath } from "../core/selection";
import { editableControlPoints, hitTestControls, hitTestPathOrSegment } from "../core/hitTest";
import { parseRefKey, refKey } from "../core/refs";
import { controlPointForRef } from "../core/selection";
import { applyTopologyOperation, type TopologyOperation } from "../core/topology";
import { resolveTransformPivot } from "../core/transforms";
import type { ControlElementRef, EditablePath, BezziatorDocument, PathNode, Vec2 } from "../core/types";
import { selectionForEditableScope, type EditorAction, type EditorState } from "../editor/state";
import { pageToScreen, screenToPage, zoomAt } from "../editor/viewport";
import { add, distance, subtract, vec } from "../core/vec";
import { wrapWorkspaceScreenPoint } from "./pointerWrap";

type DragState =
  | { kind: "none" }
  | { kind: "pan"; start: Vec2; panStart: Vec2 }
  | { kind: "box"; start: Vec2; current: Vec2; additive: boolean }
  | {
      kind: "pending-direct";
      ref: Extract<ControlElementRef, { kind: "anchor" | "handle-in" | "handle-out" | "segment" }>;
      startPage: Vec2;
      startScreen: Vec2;
      startedAt: number;
      segmentT: number | null;
    }
  | { kind: "direct"; operation: "move" | "segment-reshape"; start: Vec2; last: Vec2 };

type Props = {
  state: EditorState;
  dispatch: Dispatch<EditorAction>;
  placingCursor: boolean;
  onCursorPlaced: () => void;
  onOpenNodeTypeMenu: (position: Vec2) => void;
  onOpenCursorMenu: (position: Vec2) => void;
  onToggleHints: () => void;
  onSaveWorkingDocument: () => void;
};

export type PaperCanvasHandle = {
  focus: () => void;
};

const DIRECT_DRAG_DISTANCE_THRESHOLD = 4;
const DIRECT_DRAG_HOLD_THRESHOLD_MS = 120;

export const PaperCanvas = forwardRef<PaperCanvasHandle, Props>(function PaperCanvas({
  state,
  dispatch,
  placingCursor,
  onCursorPlaced,
  onOpenNodeTypeMenu,
  onOpenCursorMenu,
  onToggleHints,
  onSaveWorkingDocument
}, ref) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const scopeRef = useRef<paper.PaperScope | null>(null);
  const dragRef = useRef<DragState>({ kind: "none" });
  const stateRef = useRef(state);
  const lastPointerPageRef = useRef(state.cursor);
  const lastControlHitPointRef = useRef<Vec2 | null>(null);
  const modalPointerScreenRef = useRef<Vec2 | null>(null);
  const pointerModalActive = state.modal !== null || state.simplifyModal !== null;
  const modalActive = pointerModalActive || state.subdivideModal !== null || state.segmentReshape !== null;

  stateRef.current = state;

  useImperativeHandle(ref, () => ({
    focus: () => canvasRef.current?.focus({ preventScroll: true })
  }), []);

  useEffect(() => {
    if (!canvasRef.current) {
      return;
    }
    const scope = new paper.PaperScope();
    scope.setup(canvasRef.current);
    const resize = () => {
      const canvas = canvasRef.current;
      if (!canvas) {
        return;
      }
      const rect = canvas.getBoundingClientRect();
      canvas.width = Math.max(1, Math.floor(rect.width));
      canvas.height = Math.max(1, Math.floor(rect.height));
      scope.view.viewSize = new scope.Size(canvas.width, canvas.height);
      renderScene(scope, stateRef.current);
    };
    resize();
    const observer = new ResizeObserver(resize);
    observer.observe(canvasRef.current);
    scopeRef.current = scope;
    return () => {
      observer.disconnect();
      scope.project.remove();
      scopeRef.current = null;
    };
  }, []);

  useEffect(() => {
    const scope = scopeRef.current;
    if (!scope) {
      return;
    }
    renderScene(scope, state);
  }, [state]);

  useEffect(() => {
    const pointerModal = state.modal ?? state.simplifyModal;
    if (pointerModal && modalPointerScreenRef.current === null) {
      modalPointerScreenRef.current = pageToScreen(pointerModal.currentPointer, state.viewport);
    }
    if (!pointerModal) {
      modalPointerScreenRef.current = null;
    }
  }, [state.modal, state.simplifyModal, state.viewport]);

  useEffect(() => {
    if (!state.modal && !state.simplifyModal) {
      return;
    }
    const updateModalPointerByMovement = (movement: Vec2, precision: boolean): void => {
      const currentState = stateRef.current;
      const pointerModal = currentState.modal ?? currentState.simplifyModal;
      if (!pointerModal) {
        return;
      }
      const currentScreen = modalPointerScreenRef.current ?? pageToScreen(pointerModal.currentPointer, currentState.viewport);
      const nextScreen = add(currentScreen, movement);
      const nextPage = screenToPage(nextScreen, currentState.viewport);
      modalPointerScreenRef.current = nextScreen;
      lastPointerPageRef.current = nextPage;
      if (currentState.modal) {
        dispatch({ type: "update-modal", pointer: nextPage, precision });
      } else {
        dispatch({ type: "update-simplify", pointer: nextPage });
      }
    };
    const handlePointerMove = (event: PointerEvent) => {
      updateModalPointerByMovement(vec(event.movementX, event.movementY), event.shiftKey);
    };
    window.addEventListener("pointermove", handlePointerMove);
    return () => {
      window.removeEventListener("pointermove", handlePointerMove);
    };
  }, [dispatch, pointerModalActive]);

  const pointerToPage = (event: { currentTarget: HTMLCanvasElement; clientX: number; clientY: number }): Vec2 => {
    const rect = event.currentTarget.getBoundingClientRect();
    return screenToPage(vec(event.clientX - rect.left, event.clientY - rect.top), state.viewport);
  };

  const pointerToScreen = (event: { currentTarget: HTMLCanvasElement; clientX: number; clientY: number }): Vec2 => {
    const rect = event.currentTarget.getBoundingClientRect();
    return vec(event.clientX - rect.left, event.clientY - rect.top);
  };

  return (
    <canvas
      ref={canvasRef}
      className={`bz-canvas${placingCursor ? " bz-canvas-placing-cursor" : ""}${state.segmentTool ? " bz-canvas-segment-tool" : ""}${state.backgroundAdjustmentMode ? " bz-canvas-background-adjust" : ""}${modalActive ? " bz-canvas-modal" : ""}`}
      tabIndex={0}
      onWheel={(event) => {
        event.preventDefault();
        if (state.subdivideModal) {
          dispatch({ type: "update-subdivide-count", delta: wheelSubdivisionDelta(event.deltaY) });
          return;
        }
        dispatch({
          type: "set-viewport",
          viewport: zoomAt(state.viewport, pointerToScreen(event), event.deltaY > 0 ? 0.9 : 1.1)
        });
      }}
      onContextMenu={(event) => event.preventDefault()}
      onPointerDown={(event) => {
        event.currentTarget.focus();
        if (state.subdivideModal) {
          if (event.button === 0) {
            dispatch({ type: "confirm-subdivide" });
          }
          return;
        }
        if (state.simplifyModal) {
          if (event.button === 0) {
            dispatch({ type: "confirm-simplify" });
          }
          return;
        }
        if (state.modal) {
          dispatch({ type: "update-modal", pointer: state.modal.currentPointer, precision: event.shiftKey });
          dispatch({ type: "confirm-modal" });
          return;
        }
        const pagePoint = pointerToPage(event);
        lastPointerPageRef.current = pagePoint;
        if (placingCursor) {
          dispatch({ type: "set-cursor", cursor: pagePoint });
          onCursorPlaced();
          return;
        }
        if (event.shiftKey && event.button === 2) {
          dispatch({ type: "set-cursor", cursor: pagePoint });
          return;
        }
        if (event.button === 1) {
          dragRef.current = { kind: "pan", start: pointerToScreen(event), panStart: state.viewport.pan };
          return;
        }
        if (state.segmentTool) {
          if (event.altKey) {
            dragRef.current = { kind: "pan", start: pointerToScreen(event), panStart: state.viewport.pan };
            return;
          }
          if (event.button === 0) {
            dispatch({
              type: "segment-click",
              point: pagePoint,
              closePath: segmentCloseHit(state, pagePoint, 12 / state.viewport.zoom)
            });
          }
          return;
        }
        if (state.backgroundAdjustmentMode) {
          if (event.altKey) {
            dragRef.current = { kind: "pan", start: pointerToScreen(event), panStart: state.viewport.pan };
          }
          return;
        }
        const tolerance = 10 / state.viewport.zoom;
        const cycleFromActive = lastControlHitPointRef.current
          ? distance(lastControlHitPointRef.current, pagePoint) <= tolerance
          : false;
        const controlHit = state.mode === "edit"
          ? hitTestControls(state.document, pagePoint, tolerance, {
              selection: state.selection,
              includeRef: (ref) => refVisible(state, ref),
              cycleFromActive
            })
          : null;
        const pathHit = hitTestPathOrSegment(
          state.document,
          pagePoint,
          tolerance,
          state.mode === "object",
          (ref) => refVisible(state, ref)
        );
        const hit = controlHit ?? pathHit;
        if (hit) {
          lastControlHitPointRef.current = controlHit ? pagePoint : null;
          if (
            event.altKey &&
            (hit.ref.kind === "anchor" ||
              hit.ref.kind === "handle-in" ||
              hit.ref.kind === "handle-out" ||
              hit.ref.kind === "segment")
          ) {
            dispatch({ type: "select-refs", refs: connectedSelectionRefs(state.document, hit.ref), additive: event.shiftKey });
            return;
          }
          if ((event.ctrlKey || event.metaKey) && hit.ref.kind === "anchor") {
            dispatch({ type: "set-selection", selection: selectShortestAnchorPath(state.document, state.selection, hit.ref) });
            return;
          }
          dispatch({ type: "select-ref", ref: hit.ref, additive: event.shiftKey });
          if (
            hit.ref.kind === "anchor" ||
            hit.ref.kind === "handle-in" ||
            hit.ref.kind === "handle-out" ||
            hit.ref.kind === "segment"
          ) {
            dragRef.current = {
              kind: "pending-direct",
              ref: hit.ref,
              startPage: pagePoint,
              startScreen: pointerToScreen(event),
              startedAt: event.timeStamp,
              segmentT: hit.ref.kind === "segment" ? hit.t ?? 0.5 : null
            };
          }
          return;
        }
        lastControlHitPointRef.current = null;
        if (event.altKey) {
          dragRef.current = { kind: "pan", start: pointerToScreen(event), panStart: state.viewport.pan };
          return;
        }
        if (state.mode === "edit") {
          dragRef.current = { kind: "box", start: pagePoint, current: pagePoint, additive: event.shiftKey };
          return;
        }
        dispatch({ type: "clear-selection" });
      }}
      onPointerMove={(event) => {
        if (state.modal) {
          return;
        }
        if (state.simplifyModal) {
          return;
        }
        if (state.subdivideModal) {
          return;
        }
        const pagePoint = pointerToPage(event);
        const cyclePoint = lastControlHitPointRef.current;
        if (cyclePoint && distance(cyclePoint, pagePoint) > 10 / state.viewport.zoom) {
          lastControlHitPointRef.current = null;
        }
        lastPointerPageRef.current = pagePoint;
        const drag = dragRef.current;
        if (drag.kind === "pan") {
          dispatch({
            type: "set-viewport",
            viewport: { ...state.viewport, pan: add(drag.panStart, subtract(pointerToScreen(event), drag.start)) }
          });
          return;
        }
        if (state.segmentTool) {
          dispatch({ type: "segment-pointer", point: pagePoint });
          return;
        }
        if (state.segmentReshape) {
          dispatch({ type: "update-segment-reshape", pointer: pagePoint });
          return;
        }
        if (drag.kind === "box") {
          dragRef.current = { ...drag, current: pagePoint };
          renderScene(scopeRef.current, state, { start: drag.start, end: pagePoint });
          return;
        }
        if (drag.kind === "pending-direct") {
          if (!intentionalDirectDrag(drag, pointerToScreen(event), event.timeStamp)) {
            return;
          }
          if (drag.ref.kind === "segment") {
            dispatch({
              type: "start-segment-reshape",
              ref: drag.ref,
              pointer: drag.startPage,
              t: drag.segmentT ?? 0.5
            });
            dispatch({ type: "update-segment-reshape", pointer: pagePoint });
            dragRef.current = { kind: "direct", operation: "segment-reshape", start: drag.startPage, last: pagePoint };
            return;
          }
          const delta = subtract(pagePoint, drag.startPage);
          dispatch({ type: "start-modal", kind: "move", pointer: drag.startPage });
          dispatch({ type: "update-modal", pointer: add(drag.startPage, delta), precision: event.shiftKey });
          dragRef.current = { kind: "direct", operation: "move", start: drag.startPage, last: pagePoint };
          return;
        }
        if (drag.kind === "direct") {
          if (drag.operation === "segment-reshape") {
            dispatch({ type: "update-segment-reshape", pointer: pagePoint });
            dragRef.current = { ...drag, last: pagePoint };
            return;
          }
          const delta = subtract(pagePoint, drag.last);
          dispatch({ type: "start-modal", kind: "move", pointer: drag.last });
          dispatch({ type: "update-modal", pointer: add(drag.last, delta), precision: event.shiftKey });
          dragRef.current = { ...drag, last: pagePoint };
        }
      }}
      onPointerUp={() => {
        const drag = dragRef.current;
        if (drag.kind === "box") {
          const refs = boxSelect(editableControlPoints(state.document, (ref) => refVisible(state, ref)), drag.start, drag.current);
          dispatch({ type: "select-refs", refs, additive: drag.additive });
        }
        if (state.segmentReshape || (drag.kind === "direct" && drag.operation === "segment-reshape")) {
          dispatch({ type: "confirm-segment-reshape" });
        }
        if (drag.kind === "direct" && drag.operation === "move" && state.modal) {
          dispatch({ type: "confirm-modal" });
        }
        dragRef.current = { kind: "none" };
      }}
      onKeyDown={(event) => {
        const key = event.key.toLowerCase();
        if ((event.ctrlKey || event.metaKey) && key === "s") {
          event.preventDefault();
          onSaveWorkingDocument();
          return;
        }
        if (event.ctrlKey && key === "z" && event.shiftKey) {
          event.preventDefault();
          dispatch({ type: "redo" });
          return;
        }
        if (event.ctrlKey && key === "z") {
          event.preventDefault();
          dispatch({ type: "undo" });
          return;
        }
        if (event.key === "Tab") {
          event.preventDefault();
          dispatch({ type: "toggle-mode" });
          return;
        }
        if (state.segmentReshape) {
          if (event.key === "Escape") {
            event.preventDefault();
            dispatch({ type: "cancel-segment-reshape" });
          } else if (event.key === "Enter") {
            event.preventDefault();
            dispatch({ type: "confirm-segment-reshape" });
          }
          return;
        }
        if (state.modal) {
          const nextScaleInput =
            state.modal.kind === "scale" ? scaleNumericInputKey(event.key, state.modal.numericInput) : null;
          if (event.key === "Escape") {
            event.preventDefault();
            dispatch({ type: "cancel-modal" });
          } else if (event.key === "Enter") {
            event.preventDefault();
            dispatch({ type: "confirm-modal" });
          } else if (nextScaleInput !== null) {
            event.preventDefault();
            dispatch({ type: "set-modal-numeric-input", input: nextScaleInput });
          } else if (state.modal.kind === "move" && key === "g") {
            event.preventDefault();
            dispatch({ type: "cycle-modal-move-constraint", alternate: event.shiftKey });
          } else if (key === "x") {
            event.preventDefault();
            dispatch({ type: "set-modal-axis", axis: "x" });
          } else if (key === "y") {
            event.preventDefault();
            dispatch({ type: "set-modal-axis", axis: "y" });
          } else if (key === "i") {
            event.preventDefault();
            dispatch({ type: "toggle-modal-handle-angle" });
          } else if (event.key === "Shift") {
            dispatch({ type: "set-modal-precision", precision: true });
          }
          return;
        }
        if (state.simplifyModal) {
          if (event.key === "Escape") {
            event.preventDefault();
            dispatch({ type: "cancel-simplify" });
          } else if (event.key === "Enter") {
            event.preventDefault();
            dispatch({ type: "confirm-simplify" });
          }
          return;
        }
        if (state.subdivideModal) {
          if (event.key === "Escape") {
            event.preventDefault();
            dispatch({ type: "cancel-subdivide" });
          } else if (event.key === "Enter") {
            event.preventDefault();
            dispatch({ type: "confirm-subdivide" });
          }
          return;
        }
        if (state.segmentTool) {
          if (event.key === "Escape") {
            event.preventDefault();
            dispatch({ type: "cancel-segment-tool" });
          } else if (event.key === "Enter") {
            event.preventDefault();
            dispatch({ type: "complete-segment-tool" });
          } else if (key === "n") {
            event.preventDefault();
            onToggleHints();
          }
          return;
        }
        if (state.backgroundAdjustmentMode) {
          if (event.key === "Escape") {
            event.preventDefault();
            dispatch({ type: "exit-background-adjustment" });
          } else if (key === "g" || key === "s" || key === "r") {
            event.preventDefault();
            modalPointerScreenRef.current = pageToScreen(lastPointerPageRef.current, state.viewport);
            dispatch({
              type: "start-modal",
              kind: key === "g" ? "move" : key === "s" ? "scale" : "rotate",
              pointer: lastPointerPageRef.current,
              target: "reference-image"
            });
          } else if (key === "n") {
            event.preventDefault();
            onToggleHints();
          }
          return;
        }
        if (key === "a" && event.altKey) {
          event.preventDefault();
          dispatch({ type: "clear-selection" });
        } else if (event.altKey && key === "h") {
          event.preventDefault();
          dispatch({ type: "show-hidden" });
        } else if (key === "h") {
          event.preventDefault();
          dispatch({ type: "hide-selection" });
        } else if (event.key === "/") {
          event.preventDefault();
          dispatch({ type: "toggle-focus-selection" });
        } else if (event.key === ".") {
          event.preventDefault();
          const rect = event.currentTarget.getBoundingClientRect();
          dispatch({ type: "toggle-selection-frame", screenSize: vec(rect.width, rect.height) });
        } else if (key === "a") {
          event.preventDefault();
          dispatch({ type: "select-all" });
        } else if (key === "s" && event.shiftKey) {
          event.preventDefault();
          const screenPoint = pageToScreen(lastPointerPageRef.current, state.viewport);
          const rect = event.currentTarget.getBoundingClientRect();
          onOpenCursorMenu(vec(rect.left + screenPoint.x, rect.top + screenPoint.y));
        } else if (event.ctrlKey && event.shiftKey && key === "r") {
          event.preventDefault();
          modalPointerScreenRef.current = pageToScreen(lastPointerPageRef.current, state.viewport);
          dispatch({ type: "start-simplify", pointer: lastPointerPageRef.current });
        } else if (key === "l") {
          event.preventDefault();
          modalPointerScreenRef.current = pageToScreen(lastPointerPageRef.current, state.viewport);
          dispatch({ type: "start-simplify", pointer: lastPointerPageRef.current });
        } else if (event.ctrlKey && key === "r") {
          event.preventDefault();
          dispatch({ type: "start-subdivide" });
        } else if (key === "p") {
          event.preventDefault();
          dispatch({ type: "activate-segment-tool" });
        } else if (key === "g" || key === "s" || key === "r") {
          event.preventDefault();
          modalPointerScreenRef.current = pageToScreen(lastPointerPageRef.current, state.viewport);
          dispatch({
            type: "start-modal",
            kind: key === "g" ? "move" : key === "s" ? "scale" : "rotate",
            pointer: lastPointerPageRef.current
          });
        } else if (key === "v") {
          event.preventDefault();
          const screenPoint = pageToScreen(lastPointerPageRef.current, state.viewport);
          const rect = event.currentTarget.getBoundingClientRect();
          onOpenNodeTypeMenu(vec(rect.left + screenPoint.x, rect.top + screenPoint.y));
        } else if (key === "n") {
          event.preventDefault();
          onToggleHints();
        } else if (key === "o") {
          dispatch({ type: "set-proportional", proportional: { enabled: !state.proportional.enabled } });
        } else if (key === "i") {
          event.preventDefault();
          modalPointerScreenRef.current = pageToScreen(lastPointerPageRef.current, state.viewport);
          dispatch({ type: "start-inset", pointer: lastPointerPageRef.current });
        } else if (key === "e") {
          event.preventDefault();
          dispatch({ type: "start-endpoint-extrude" });
        } else if (event.key === "Delete" || key === "x") {
          event.preventDefault();
          commitTopologyOperation(state, dispatch, "delete-selection");
        } else if (key === "f") {
          event.preventDefault();
          commitTopologyOperation(state, dispatch, "close-path");
        } else if (key === "m") {
          event.preventDefault();
          commitTopologyOperation(state, dispatch, "merge-nodes");
        } else if (key === "b") {
          event.preventDefault();
          commitTopologyOperation(state, dispatch, "break-path");
        }
      }}
      onKeyUp={(event) => {
        if (state.modal && event.key === "Shift") {
          dispatch({ type: "set-modal-precision", precision: false });
        }
      }}
    />
  );
});

const wheelSubdivisionDelta = (deltaY: number): number => {
  const steps = Math.max(1, Math.floor(Math.abs(deltaY) / 100));
  return deltaY < 0 ? steps : -steps;
};

const intentionalDirectDrag = (
  drag: Extract<DragState, { kind: "pending-direct" }>,
  currentScreen: Vec2,
  timeStamp: number
): boolean =>
  distance(drag.startScreen, currentScreen) >= DIRECT_DRAG_DISTANCE_THRESHOLD ||
  timeStamp - drag.startedAt >= DIRECT_DRAG_HOLD_THRESHOLD_MS;

const scaleNumericInputKey = (key: string, currentInput: string | null): string | null => {
  const input = currentInput ?? "";
  if (key === "Backspace") {
    return input.slice(0, -1);
  }
  if (key === "-") {
    return input.startsWith("-") ? input.slice(1) : `-${input}`;
  }
  if (key === "." && !input.includes(".")) {
    return `${input}.`;
  }
  if (/^\d$/.test(key)) {
    return `${input}${key}`;
  }
  return null;
};

const commitTopologyOperation = (
  state: EditorState,
  dispatch: Dispatch<EditorAction>,
  operation: TopologyOperation
): void => {
  const result = applyTopologyOperation(state.document, selectionForEditableScope(state), operation);
  if (result.changedCount === 0) {
    dispatch({ type: "status", status: result.message });
    return;
  }
  dispatch({ type: "set-document", label: result.message, document: result.document });
  dispatch({ type: "set-selection", selection: result.selection });
};

const renderScene = (
  scope: paper.PaperScope | null,
  state: EditorState,
  box?: { start: Vec2; end: Vec2 }
): void => {
  if (!scope) {
    return;
  }
  scope.project.clear();
  const { viewport } = state;
  drawReference(scope, state);
  const pageTopLeft = pageToScreen(vec(), viewport);
  const pageBottomRight = pageToScreen(vec(state.document.page.width, state.document.page.height), viewport);
  new scope.Path.Rectangle({
    from: [pageTopLeft.x, pageTopLeft.y],
    to: [pageBottomRight.x, pageBottomRight.y],
    strokeColor: new scope.Color("#3f4a60"),
    strokeWidth: 1
  });
  state.document.paths.forEach((path) => {
    if (state.visibility.hiddenPathIds.has(path.id)) {
      return;
    }
    const editable = pathEditable(state, path.id);
    const dimmed = state.mode === "edit" && !editable;
    const paperPath = new scope.Path({
      strokeColor: new scope.Color(path.stroke),
      strokeWidth: Math.max(1, path.strokeWidth),
      fillColor: path.fill === "transparent" ? undefined : new scope.Color(path.fill),
      opacity: dimmed ? 0.28 : 1
    });
    path.nodes.forEach((node, index) => {
      const point = pageToScreen(node.position, viewport);
      if (index === 0) {
        paperPath.moveTo([point.x, point.y]);
      } else {
        const prev = path.nodes[index - 1]!;
        const c1 = pageToScreen(add(prev.position, prev.handleOut), viewport);
        const c2 = pageToScreen(add(node.position, node.handleIn), viewport);
        paperPath.cubicCurveTo([c1.x, c1.y], [c2.x, c2.y], [point.x, point.y]);
      }
    });
    if (path.closed && path.nodes.length > 1) {
      const start = path.nodes.at(-1)!;
      const end = path.nodes[0]!;
      const c1 = pageToScreen(add(start.position, start.handleOut), viewport);
      const c2 = pageToScreen(add(end.position, end.handleIn), viewport);
      const point = pageToScreen(end.position, viewport);
      paperPath.cubicCurveTo([c1.x, c1.y], [c2.x, c2.y], [point.x, point.y]);
      paperPath.closePath();
    }
    if (editable) {
      drawSelectedSegments(scope, state, path);
    }
    if (state.mode === "edit" && editable) {
      path.nodes.forEach((node) => {
        const anchorRef: ControlElementRef = { kind: "anchor", pathId: path.id, nodeId: node.id };
        const handleInRef: ControlElementRef = { kind: "handle-in", pathId: path.id, nodeId: node.id };
        const handleOutRef: ControlElementRef = { kind: "handle-out", pathId: path.id, nodeId: node.id };
        if (refVisible(state, handleInRef)) {
          drawHandle(scope, state, path.id, node.id, node.position, add(node.position, node.handleIn), "handle-in");
        }
        if (refVisible(state, handleOutRef)) {
          drawHandle(scope, state, path.id, node.id, node.position, add(node.position, node.handleOut), "handle-out");
        }
        if (refVisible(state, anchorRef)) {
          drawNodePoint(
            scope,
            pageToScreen(node.position, viewport),
            state.selection.selected.has(refKey(anchorRef)),
            node
          );
        }
      });
    }
  });
  drawSegmentNodePreview(scope, state);
  drawSelectionBounds(scope, state);
  const cursor = pageToScreen(state.cursor, viewport);
  new scope.Path.Circle({ center: [cursor.x, cursor.y], radius: 7, strokeColor: new scope.Color("#ff6b6b") });
  if (state.proportional.enabled && state.modal?.kind === "move") {
    const proportionalCenter = pageToScreen(state.modal.currentPointer, viewport);
    new scope.Path.Circle({
      center: [proportionalCenter.x, proportionalCenter.y],
      radius: state.proportional.radius * viewport.zoom,
      strokeColor: new scope.Color(0.4, 0.8, 1, 0.35),
      dashArray: [6, 6]
    });
  }
  if (box) {
    const from = pageToScreen(box.start, viewport);
    const to = pageToScreen(box.end, viewport);
    new scope.Path.Rectangle({
      from: [from.x, from.y],
      to: [to.x, to.y],
      strokeColor: new scope.Color("#6ea8fe"),
      fillColor: new scope.Color(0.2, 0.45, 0.9, 0.12)
    });
  }
  drawModalPointer(scope, state);
  scope.view.update();
};

const drawModalPointer = (scope: paper.PaperScope, state: EditorState): void => {
  const pointerModal = state.modal ?? state.simplifyModal;
  if (!pointerModal) {
    return;
  }
  const size = scope.view.viewSize;
  const pointer = wrapWorkspaceScreenPoint(pageToScreen(pointerModal.currentPointer, state.viewport), {
    width: size.width,
    height: size.height
  });
  new scope.Path.Circle({
    center: [pointer.x, pointer.y],
    radius: 5,
    strokeColor: new scope.Color("#6ea8fe"),
    strokeWidth: 2
  });
  new scope.Path.Line({
    from: [pointer.x - 9, pointer.y],
    to: [pointer.x + 9, pointer.y],
    strokeColor: new scope.Color("#6ea8fe"),
    strokeWidth: 1
  });
  new scope.Path.Line({
    from: [pointer.x, pointer.y - 9],
    to: [pointer.x, pointer.y + 9],
    strokeColor: new scope.Color("#6ea8fe"),
    strokeWidth: 1
  });
};

const drawSelectedSegments = (scope: paper.PaperScope, state: EditorState, path: EditablePath): void => {
  path.nodes.forEach((node, index) => {
    const segmentRef: ControlElementRef = { kind: "segment", pathId: path.id, startNodeId: node.id };
    if (!state.selection.selected.has(refKey(segmentRef)) || !refVisible(state, segmentRef)) {
      return;
    }
    const next = path.nodes[index + 1] ?? (path.closed ? path.nodes[0] : null);
    if (!next) {
      return;
    }
    drawCubicSegment(scope, state, node, next, "#ff9f1c", Math.max(4, path.strokeWidth + 4));
  });
};

const pathEditable = (state: EditorState, pathId: string): boolean =>
  !state.visibility.hiddenPathIds.has(pathId) &&
  (state.mode !== "edit" ||
    state.visibility.editablePathIds === null ||
    state.visibility.editablePathIds.has(pathId));

const refVisible = (state: EditorState, ref: ControlElementRef): boolean => {
  if (state.visibility.hiddenPathIds.has(ref.pathId)) {
    return false;
  }
  if (ref.kind === "path") {
    return true;
  }
  if (state.mode === "edit" && !pathEditable(state, ref.pathId)) {
    return false;
  }
  return !state.visibility.hiddenControlRefs.has(refKey(ref));
};

const segmentCloseHit = (state: EditorState, point: Vec2, tolerance: number): boolean => {
  const tool = state.segmentTool;
  if (!tool || tool.phase !== "node" || !tool.pathId) {
    return false;
  }
  const path = state.document.paths.find((candidate) => candidate.id === tool.pathId);
  if (!path) {
    return false;
  }
  const closeTarget = tool.direction === "prepend" ? path?.nodes.at(-1) : path?.nodes[0];
  return Boolean(closeTarget && path.nodes.length > 1 && distance(closeTarget.position, point) <= tolerance);
};

const drawSegmentNodePreview = (scope: paper.PaperScope, state: EditorState): void => {
  const tool = state.segmentTool;
  if (!tool || tool.phase !== "node" || !tool.pathId || !tool.previewPoint) {
    return;
  }
  const path = state.document.paths.find((candidate) => candidate.id === tool.pathId);
  if (!path || path.nodes.length === 0 || !pathEditable(state, path.id)) {
    return;
  }
  const start = tool.direction === "prepend" ? path.nodes[0]! : path.nodes.at(-1)!;
  const from = pageToScreen(start.position, state.viewport);
  const to = pageToScreen(tool.previewPoint, state.viewport);
  new scope.Path.Line({
    from: [from.x, from.y],
    to: [to.x, to.y],
    strokeColor: new scope.Color(0.43, 0.66, 1, 0.75),
    strokeWidth: 1.5,
    dashArray: [6, 5]
  });
};

const drawCubicSegment = (
  scope: paper.PaperScope,
  state: EditorState,
  start: PathNode,
  end: PathNode,
  color: string,
  strokeWidth: number
): void => {
  const startPoint = pageToScreen(start.position, state.viewport);
  const endPoint = pageToScreen(end.position, state.viewport);
  const c1 = pageToScreen(add(start.position, start.handleOut), state.viewport);
  const c2 = pageToScreen(add(end.position, end.handleIn), state.viewport);
  const segment = new scope.Path({
    strokeColor: new scope.Color(color),
    strokeWidth,
    opacity: 0.9
  });
  segment.moveTo([startPoint.x, startPoint.y]);
  segment.cubicCurveTo([c1.x, c1.y], [c2.x, c2.y], [endPoint.x, endPoint.y]);
};

const drawSelectionBounds = (scope: paper.PaperScope, state: EditorState): void => {
  const visuals = selectionVisuals(state);
  if (visuals.boundsPoints.length === 0) {
    return;
  }
  const screenPoints = visuals.boundsPoints.map((point) => pageToScreen(point, state.viewport));
  const xs = screenPoints.map((point) => point.x);
  const ys = screenPoints.map((point) => point.y);
  const min = vec(Math.min(...xs), Math.min(...ys));
  const max = vec(Math.max(...xs), Math.max(...ys));
  const padding = 8;
  new scope.Path.Rectangle({
    from: [min.x - padding, min.y - padding],
    to: [max.x + padding, max.y + padding],
    strokeColor: new scope.Color(0.43, 0.66, 1, 0.75),
    strokeWidth: 1,
    dashArray: [5, 5]
  });
  visuals.pivotLines.forEach(({ from, to }) => {
    const screenFrom = pageToScreen(from, state.viewport);
    const screenTo = pageToScreen(to, state.viewport);
    if (Math.hypot(screenFrom.x - screenTo.x, screenFrom.y - screenTo.y) <= 0.5) {
      return;
    }
    new scope.Path.Line({
      from: [screenFrom.x, screenFrom.y],
      to: [screenTo.x, screenTo.y],
      strokeColor: new scope.Color(0.43, 0.66, 1, 0.28),
      strokeWidth: 1
    });
  });
  visuals.pivotMarkers.forEach((pivot) => {
    const screenPivot = pageToScreen(pivot, state.viewport);
    new scope.Path.Circle({
      center: [screenPivot.x, screenPivot.y],
      radius: 3,
      fillColor: new scope.Color(0.43, 0.66, 1, 0.65)
    });
  });
};

const selectionVisuals = (state: EditorState): { boundsPoints: Vec2[]; pivotLines: Array<{ from: Vec2; to: Vec2 }>; pivotMarkers: Vec2[] } => {
  const boundsPoints: Vec2[] = [];
  const pivotLines: Array<{ from: Vec2; to: Vec2 }> = [];
  const pivotMarkers: Vec2[] = [];
  const selectedRefs = [...state.selection.selected].flatMap((key) => {
    const ref = parseRefKey(key);
    return ref ? [ref] : [];
  });
  const sharedPivot =
    state.pivotMode === "individual-origins"
      ? null
      : resolveTransformPivot(state.document, state.selection, state.pivotMode, state.cursor);
  selectedRefs.forEach((ref) => {
    if (!refVisible(state, ref)) {
      return;
    }
    boundsPoints.push(...boundsPointsForRef(state.document, ref));
    const selectedItemPoint = controlPointForRef(state.document, ref);
    if (!selectedItemPoint) {
      return;
    }
    const pivot = sharedPivot ?? individualOriginForRef(state.document, ref);
    if (pivot) {
      pivotLines.push({ from: selectedItemPoint, to: pivot });
      pivotMarkers.push(pivot);
    }
  });
  return { boundsPoints, pivotLines, pivotMarkers: uniquePoints(pivotMarkers) };
};

const boundsPointsForRef = (document: BezziatorDocument, ref: ControlElementRef): Vec2[] => {
  const path = document.paths.find((candidate) => candidate.id === ref.pathId);
  if (!path) {
    return [];
  }
  if (ref.kind === "path") {
    return path.nodes.flatMap((node) => [node.position, add(node.position, node.handleIn), add(node.position, node.handleOut)]);
  }
  if (ref.kind === "segment") {
    const startIndex = path.nodes.findIndex((node) => node.id === ref.startNodeId);
    const start = path.nodes[startIndex];
    const end = path.nodes[startIndex + 1] ?? (path.closed ? path.nodes[0] : undefined);
    return start && end
      ? [start.position, add(start.position, start.handleOut), add(end.position, end.handleIn), end.position]
      : [];
  }
  const node = path.nodes.find((candidate) => candidate.id === ref.nodeId);
  if (!node) {
    return [];
  }
  if (ref.kind === "anchor") {
    return [node.position];
  }
  if (ref.kind === "handle-in") {
    return [add(node.position, node.handleIn)];
  }
  return [add(node.position, node.handleOut)];
};

const individualOriginForRef = (document: BezziatorDocument, ref: ControlElementRef): Vec2 | null => {
  const path = document.paths.find((candidate) => candidate.id === ref.pathId);
  if (!path) {
    return null;
  }
  if (ref.kind === "path") {
    return controlPointForRef(document, ref);
  }
  const nodeId = ref.kind === "segment" ? ref.startNodeId : ref.nodeId;
  const node = path.nodes.find((candidate) => candidate.id === nodeId);
  return node?.position ?? null;
};

const uniquePoints = (points: Vec2[]): Vec2[] => {
  const seen = new Set<string>();
  return points.filter((point) => {
    const key = `${Math.round(point.x * 1000)}:${Math.round(point.y * 1000)}`;
    if (seen.has(key)) {
      return false;
    }
    seen.add(key);
    return true;
  });
};

const drawReference = (scope: paper.PaperScope, state: EditorState): void => {
  const image = state.document.referenceImage;
  if (!image.visible || !image.dataUrl) {
    return;
  }
  const raster = new scope.Raster(image.dataUrl);
  const position = pageToScreen(image.position, state.viewport);
  raster.position = new scope.Point(position.x, position.y);
  raster.opacity = image.opacity;
  raster.scaling = new scope.Point(image.scale * state.viewport.zoom, image.scale * state.viewport.zoom);
  raster.rotation = ((image.rotation ?? 0) * 180) / Math.PI;
};

const drawHandle = (
  scope: paper.PaperScope,
  state: EditorState,
  pathId: string,
  nodeId: string,
  anchor: Vec2,
  endpoint: Vec2,
  kind: "handle-in" | "handle-out"
): void => {
  const start = pageToScreen(anchor, state.viewport);
  const end = pageToScreen(endpoint, state.viewport);
  const selected = state.selection.selected.has(refKey({ kind, pathId, nodeId }));
  const handleAlpha = selected ? 1 : 0.28;
  new scope.Path.Line({
    from: [start.x, start.y],
    to: [end.x, end.y],
    strokeColor: selected ? new scope.Color("#7f8fa6") : new scope.Color(0.498, 0.561, 0.651, 0.24),
    strokeWidth: 1
  });
  drawPoint(scope, end, selected, new scope.Color(0.482, 0.875, 0.949, handleAlpha), 4, handleAlpha);
};

const drawPoint = (
  scope: paper.PaperScope,
  point: Vec2,
  selected: boolean,
  color: paper.Color,
  radius: number,
  alpha = 1
): void => {
  new scope.Path.Circle({
    center: [point.x, point.y],
    radius: selected ? radius + 2 : radius,
    fillColor: selected ? new scope.Color("#ff9f1c") : color,
    strokeColor: alpha >= 1 ? new scope.Color("#101722") : new scope.Color(0.063, 0.09, 0.133, alpha),
    strokeWidth: 1
  });
};

const drawNodePoint = (scope: paper.PaperScope, point: Vec2, selected: boolean, node: PathNode): void => {
  const size = selected ? 12 : 10;
  const fillColor = new scope.Color(selected ? "#ff9f1c" : "#f4d35e");
  const strokeColor = new scope.Color("#101722");
  if (nodeMarkerShape(node) === "square") {
    new scope.Path.Rectangle({
      from: [point.x - size / 2, point.y - size / 2],
      to: [point.x + size / 2, point.y + size / 2],
      fillColor,
      strokeColor,
      strokeWidth: 1
    });
    return;
  }
  const diamond = new scope.Path({
    fillColor,
    strokeColor,
    strokeWidth: 1
  });
  const diagonalRadius = size / Math.SQRT2;
  diamond.add([point.x, point.y - diagonalRadius]);
  diamond.add([point.x + diagonalRadius, point.y]);
  diamond.add([point.x, point.y + diagonalRadius]);
  diamond.add([point.x - diagonalRadius, point.y]);
  diamond.closePath();
};

const nodeMarkerShape = (node: PathNode): "square" | "diamond" => {
  if (node.handleInBehavior === "vector" || node.handleOutBehavior === "vector") {
    return "diamond";
  }
  return node.pairConstraint === "independent" ? "diamond" : "square";
};
