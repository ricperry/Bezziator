import { describe, expect, it } from "vitest";
import {
  directionalTransformAmount,
  editorReducer,
  createInitialEditorState,
  parsedScaleInput,
  segmentPlacementPoint,
  selectionForEditableScope,
  signedScaleFactor
} from "./state";
import { createNode, createPath } from "../core/document";
import { createHistory, pushHistory } from "../core/history";
import { refKey } from "../core/refs";
import { vec } from "../core/vec";

describe("modal scale input", () => {
  it("adds for north or east pointer movement and subtracts for south or west", () => {
    expect(directionalTransformAmount(vec(100, 100), vec(125, 100))).toBe(25);
    expect(directionalTransformAmount(vec(100, 100), vec(100, 75))).toBe(25);
    expect(directionalTransformAmount(vec(100, 100), vec(75, 100))).toBe(-25);
    expect(directionalTransformAmount(vec(100, 100), vec(100, 125))).toBe(-25);
  });

  it("derives scale from directional pointer movement", () => {
    expect(signedScaleFactor(vec(100, 100), vec(150, 100))).toBe(1.5);
    expect(signedScaleFactor(vec(100, 100), vec(100, 50))).toBe(1.5);
    expect(signedScaleFactor(vec(100, 100), vec(50, 100))).toBe(0.5);
    expect(signedScaleFactor(vec(100, 100), vec(100, 150))).toBe(0.5);
  });

  it("uses precision while shift is held and resumes normal transforms when released", () => {
    expect(signedScaleFactor(vec(100, 100), vec(200, 100), true)).toBe(1.1);
    expect(signedScaleFactor(vec(100, 100), vec(200, 100), false)).toBe(2);
  });

  it("parses typed scale multipliers including negative values", () => {
    expect(parsedScaleInput("2")).toBe(2);
    expect(parsedScaleInput("-1.5")).toBe(-1.5);
    expect(parsedScaleInput(".25")).toBe(0.25);
    expect(parsedScaleInput("-")).toBeNull();
  });

  it("previews typed scale multipliers and confirms them as one history entry", () => {
    const initial = createInitialEditorState();
    const path = initial.document.paths[0]!;
    const originalFirst = path.nodes[0]!.position;
    const pivot = vec(
      path.nodes.reduce((total, node) => total + node.position.x, 0) / path.nodes.length,
      path.nodes.reduce((total, node) => total + node.position.y, 0) / path.nodes.length
    );
    const scaling = editorReducer(
      {
        ...initial,
        selection: {
          selected: new Set([refKey({ kind: "path", pathId: path.id })]),
          active: { kind: "path" as const, pathId: path.id }
        }
      },
      { type: "start-modal", kind: "scale", pointer: vec(100, 100) }
    );

    const typed = editorReducer(scaling, { type: "set-modal-numeric-input", input: "-1" });
    const updatedFirst = typed.document.paths[0]!.nodes[0]!.position;
    expect(updatedFirst.x).toBeCloseTo(pivot.x - (originalFirst.x - pivot.x));
    expect(updatedFirst.y).toBeCloseTo(pivot.y - (originalFirst.y - pivot.y));
    expect(typed.modal?.numericInput).toBe("-1");

    const confirmed = editorReducer(typed, { type: "confirm-modal" });
    expect(confirmed.modal).toBeNull();
    expect(confirmed.history.undoStack).toHaveLength(1);
  });
});

describe("modal move constraints", () => {
  it("cycles handle movement between free and original-angle locking with G", () => {
    const initial = createInitialEditorState();
    const path = initial.document.paths[0]!;
    const moving = editorReducer(
      {
        ...initial,
        mode: "edit" as const,
        selection: selectOnlyRef({ kind: "handle-out", pathId: path.id, nodeId: path.nodes[1]!.id })
      },
      { type: "start-modal", kind: "move", pointer: vec(100, 100) }
    );
    const locked = editorReducer(moving, { type: "cycle-modal-move-constraint", alternate: false });
    const free = editorReducer(locked, { type: "cycle-modal-move-constraint", alternate: false });

    expect(moving.modal?.moveTarget).toBe("handle");
    expect(locked.modal?.moveConstraint).toBe("handle-angle");
    expect(free.modal?.moveConstraint).toBe("free");
  });

  it("uses Shift+G to toggle the alternate handle length constraint", () => {
    const initial = createInitialEditorState();
    const path = initial.document.paths[0]!;
    const moving = editorReducer(
      {
        ...initial,
        mode: "edit" as const,
        selection: selectOnlyRef({ kind: "handle-in", pathId: path.id, nodeId: path.nodes[1]!.id })
      },
      { type: "start-modal", kind: "move", pointer: vec(100, 100) }
    );
    const locked = editorReducer(moving, { type: "cycle-modal-move-constraint", alternate: true });
    expect(locked.modal?.moveConstraint).toBe("handle-length");
  });

  it("cycles node movement between free and curve slide with G", () => {
    const initial = createInitialEditorState();
    const path = initial.document.paths[0]!;
    const moving = editorReducer(
      {
        ...initial,
        mode: "edit" as const,
        selection: selectOnlyRef({ kind: "anchor", pathId: path.id, nodeId: path.nodes[1]!.id })
      },
      { type: "start-modal", kind: "move", pointer: vec(100, 100) }
    );
    const sliding = editorReducer(moving, { type: "cycle-modal-move-constraint", alternate: false });
    const normal = editorReducer(moving, { type: "cycle-modal-move-constraint", alternate: true });

    expect(moving.modal?.moveTarget).toBe("node");
    expect(sliding.modal?.moveConstraint).toBe("node-curve-slide");
    expect(normal.modal?.moveConstraint).toBe("node-normal");
  });

});

describe("interactive simplification", () => {
  it("previews from a captured start document and confirms as one history entry", () => {
    const initial = createInitialEditorState();
    const path = linePath("simplify", 6);
    const selected = {
      ...initial,
      document: { ...initial.document, paths: [path] },
      selection: selectOnlyRef({ kind: "path", pathId: path.id })
    };

    const simplifying = editorReducer(selected, { type: "start-simplify", pointer: vec(0, 0) });
    const preview = editorReducer(simplifying, { type: "update-simplify", pointer: vec(180, 0) });
    const confirmed = editorReducer(preview, { type: "confirm-simplify" });

    expect(simplifying.simplifyModal).not.toBeNull();
    expect(preview.document.paths[0]!.nodes.length).toBeLessThan(path.nodes.length);
    expect(confirmed.simplifyModal).toBeNull();
    expect(confirmed.history.undoStack).toHaveLength(1);
  });

  it("cancels back to the original simplification document", () => {
    const initial = createInitialEditorState();
    const path = linePath("simplify", 6);
    const selected = {
      ...initial,
      document: { ...initial.document, paths: [path] },
      selection: selectOnlyRef({ kind: "path", pathId: path.id })
    };

    const simplifying = editorReducer(selected, { type: "start-simplify", pointer: vec(0, 0) });
    const cancelled = editorReducer(simplifying, { type: "cancel-simplify" });

    expect(cancelled.document.paths[0]!.nodes).toHaveLength(path.nodes.length);
    expect(cancelled.simplifyModal).toBeNull();
  });
});

describe("visibility and edit scope", () => {
  it("starts in object mode", () => {
    expect(createInitialEditorState().mode).toBe("object");
  });

  it("isolates and reveals selected paths in object mode", () => {
    const state = twoPathState();
    const focused = editorReducer(state, { type: "toggle-focus-selection" });

    expect(focused.visibility.hiddenPathIds).toEqual(new Set(["other"]));

    const revealed = editorReducer(focused, { type: "toggle-focus-selection" });
    expect(revealed.visibility.hiddenPathIds.size).toBe(0);
  });

  it("hides selected paths and reveals them with the shared visibility action", () => {
    const state = twoPathState();
    const hidden = editorReducer(state, { type: "hide-selection" });

    expect(hidden.visibility.hiddenPathIds).toEqual(new Set(["selected"]));
    expect(hidden.selection.selected.size).toBe(0);

    const revealed = editorReducer(hidden, { type: "show-hidden" });
    expect(revealed.visibility.hiddenPathIds.size).toBe(0);
  });

  it("enters edit mode with only selected object paths editable", () => {
    const state = twoPathState();
    const edit = editorReducer(state, { type: "toggle-mode" });

    expect(edit.mode).toBe("edit");
    expect(edit.visibility.editablePathIds).toEqual(new Set(["selected"]));
    expect(edit.selection.selected.size).toBe(0);
  });

  it("enters edit mode with no editable paths when no object path is selected", () => {
    const edit = editorReducer(createInitialEditorState(), { type: "toggle-mode" });

    expect(edit.mode).toBe("edit");
    expect(edit.visibility.editablePathIds).toEqual(new Set());
    expect(edit.selection.selected.size).toBe(0);
  });

  it("preserves edit scope across document edits", () => {
    const edit = editorReducer(twoPathState(), { type: "toggle-mode" });
    const document = {
      ...edit.document,
      paths: edit.document.paths.map((path) => path.id === "selected" ? { ...path, strokeWidth: 4 } : path)
    };

    const updated = editorReducer(edit, { type: "set-document", label: "Edit selected path", document });

    expect(updated.mode).toBe("edit");
    expect(updated.visibility.editablePathIds).toEqual(new Set(["selected"]));
  });

  it("filters stale edit selections to editable paths only", () => {
    const edit = editorReducer(twoPathState(), { type: "toggle-mode" });
    const withMixedSelection = {
      ...edit,
      selection: {
        selected: new Set([
          refKey({ kind: "anchor", pathId: "selected", nodeId: "a" }),
          refKey({ kind: "anchor", pathId: "other", nodeId: "c" })
        ]),
        active: { kind: "anchor" as const, pathId: "other", nodeId: "c" }
      }
    };

    const scoped = selectionForEditableScope(withMixedSelection);

    expect(scoped.selected).toEqual(new Set(["anchor:selected:a"]));
    expect(scoped.active).toEqual({ kind: "anchor", pathId: "selected", nodeId: "a" });
  });

  it("hides selected edit nodes with their handles", () => {
    const edit = editorReducer(twoPathState(), { type: "toggle-mode" });
    const withNodeSelection = editorReducer(edit, {
      type: "select-ref",
      ref: { kind: "anchor", pathId: "selected", nodeId: "a" },
      additive: false
    });

    const hidden = editorReducer(withNodeSelection, { type: "hide-selection" });
    expect(hidden.visibility.hiddenControlRefs).toEqual(
      new Set(["anchor:selected:a", "handle-in:selected:a", "handle-out:selected:a"])
    );
    expect(hidden.selection.selected.size).toBe(0);
  });

  it("frames a selected path and restores the previous viewport", () => {
    const state = {
      ...twoPathState(),
      viewport: { zoom: 2, pan: vec(12, 34) }
    };
    const framed = editorReducer(state, { type: "toggle-selection-frame", screenSize: vec(1000, 500) });

    expect(framed.viewport).toEqual({ zoom: 8, pan: vec(100, 250) });
    expect(framed.previousFocusViewport).toEqual(state.viewport);

    const restored = editorReducer(framed, { type: "toggle-selection-frame", screenSize: vec(1000, 500) });
    expect(restored.viewport).toEqual(state.viewport);
    expect(restored.previousFocusViewport).toBeNull();
  });

  it("does not frame without a selection", () => {
    const state = createInitialEditorState();
    const result = editorReducer(state, { type: "toggle-selection-frame", screenSize: vec(1000, 500) });

    expect(result.viewport).toEqual(state.viewport);
    expect(result.status).toBe("Nothing selected");
  });
});

describe("background adjustment mode", () => {
  it("enters and exits without changing reference transforms or selection", () => {
    const state = referenceState();
    const selected = {
      selected: new Set([refKey({ kind: "path", pathId: state.document.paths[0]!.id })]),
      active: { kind: "path" as const, pathId: state.document.paths[0]!.id }
    };
    const withSelection = { ...state, selection: selected };

    const entered = editorReducer(withSelection, { type: "enter-background-adjustment" });
    const exited = editorReducer(entered, { type: "exit-background-adjustment" });

    expect(entered.backgroundAdjustmentMode).toBe(true);
    expect(entered.document.referenceImage).toEqual(withSelection.document.referenceImage);
    expect(entered.selection).toEqual(selected);
    expect(exited.backgroundAdjustmentMode).toBe(false);
    expect(exited.document.referenceImage).toEqual(withSelection.document.referenceImage);
    expect(exited.selection).toEqual(selected);
  });

  it("does not enter without a loaded reference image", () => {
    const result = editorReducer(createInitialEditorState(), { type: "enter-background-adjustment" });

    expect(result.backgroundAdjustmentMode).toBe(false);
    expect(result.status).toBe("Load a reference image first");
  });

  it("routes G-style move transforms to the reference image while preserving paths", () => {
    const entered = editorReducer(referenceState(), { type: "enter-background-adjustment" });
    const moving = editorReducer(entered, { type: "start-modal", kind: "move", pointer: vec(10, 10) });
    const preview = editorReducer(moving, { type: "update-modal", pointer: vec(35, 45) });

    expect(moving.modal?.target).toBe("reference-image");
    expect(preview.document.referenceImage.position).toEqual(vec(65, 105));
    expect(preview.document.referenceImage.opacity).toBe(0.4);
    expect(preview.document.paths).toEqual(entered.document.paths);
  });

  it("confirms reference image translation as one undo entry", () => {
    const entered = editorReducer(referenceState(), { type: "enter-background-adjustment" });
    const moving = editorReducer(entered, { type: "start-modal", kind: "move", pointer: vec(10, 10) });
    const preview = editorReducer(moving, { type: "update-modal", pointer: vec(30, 10) });
    const confirmed = editorReducer(preview, { type: "confirm-modal" });

    expect(confirmed.modal).toBeNull();
    expect(confirmed.backgroundAdjustmentMode).toBe(true);
    expect(confirmed.document.referenceImage.position).toEqual(vec(60, 70));
    expect(confirmed.history.undoStack).toHaveLength(1);
  });

  it("cancels reference image translation and remains in background mode", () => {
    const entered = editorReducer(referenceState(), { type: "enter-background-adjustment" });
    const moving = editorReducer(entered, { type: "start-modal", kind: "move", pointer: vec(10, 10) });
    const preview = editorReducer(moving, { type: "update-modal", pointer: vec(30, 10) });
    const cancelled = editorReducer(preview, { type: "cancel-modal" });

    expect(cancelled.modal).toBeNull();
    expect(cancelled.backgroundAdjustmentMode).toBe(true);
    expect(cancelled.document.referenceImage).toEqual(entered.document.referenceImage);
    expect(cancelled.history.undoStack).toHaveLength(0);
  });

  it("routes S-style uniform scale transforms to the reference image", () => {
    const entered = editorReducer(referenceState(), { type: "enter-background-adjustment" });
    const scaling = editorReducer(entered, { type: "start-modal", kind: "scale", pointer: vec(10, 10) });
    const preview = editorReducer(scaling, { type: "update-modal", pointer: vec(60, 10) });
    const confirmed = editorReducer(preview, { type: "confirm-modal" });

    expect(scaling.modal?.target).toBe("reference-image");
    expect(confirmed.document.referenceImage.scale).toBe(3);
    expect(confirmed.document.referenceImage.position).toEqual(entered.document.referenceImage.position);
    expect(confirmed.document.referenceImage.opacity).toBe(0.4);
    expect(confirmed.document.paths).toEqual(entered.document.paths);
  });

  it("cancels reference image scale preview", () => {
    const entered = editorReducer(referenceState(), { type: "enter-background-adjustment" });
    const scaling = editorReducer(entered, { type: "start-modal", kind: "scale", pointer: vec(10, 10) });
    const preview = editorReducer(scaling, { type: "update-modal", pointer: vec(60, 10) });
    const cancelled = editorReducer(preview, { type: "cancel-modal" });

    expect(cancelled.document.referenceImage).toEqual(entered.document.referenceImage);
    expect(cancelled.backgroundAdjustmentMode).toBe(true);
  });

  it("routes R-style rotation transforms to the reference image", () => {
    const entered = editorReducer(referenceState(), { type: "enter-background-adjustment" });
    const rotating = editorReducer(entered, { type: "start-modal", kind: "rotate", pointer: vec(60, 70) });
    const preview = editorReducer(rotating, { type: "update-modal", pointer: vec(40, 90) });
    const confirmed = editorReducer(preview, { type: "confirm-modal" });

    expect(rotating.modal?.target).toBe("reference-image");
    expect(confirmed.document.referenceImage.rotation).toBeCloseTo(Math.PI / 2);
    expect(confirmed.document.referenceImage.position).toEqual(entered.document.referenceImage.position);
    expect(confirmed.document.referenceImage.scale).toBe(2);
    expect(confirmed.document.paths).toEqual(entered.document.paths);
  });

  it("cancels reference image rotation preview", () => {
    const entered = editorReducer(referenceState(), { type: "enter-background-adjustment" });
    const rotating = editorReducer(entered, { type: "start-modal", kind: "rotate", pointer: vec(60, 70) });
    const preview = editorReducer(rotating, { type: "update-modal", pointer: vec(40, 90) });
    const cancelled = editorReducer(preview, { type: "cancel-modal" });

    expect(cancelled.document.referenceImage).toEqual(entered.document.referenceImage);
    expect(cancelled.backgroundAdjustmentMode).toBe(true);
  });

  it("exits background mode after Escape outside an active transform", () => {
    const entered = editorReducer(referenceState(), { type: "enter-background-adjustment" });
    const moving = editorReducer(entered, { type: "start-modal", kind: "move", pointer: vec(10, 10) });
    const cancelled = editorReducer(moving, { type: "cancel-modal" });
    const exited = editorReducer(cancelled, { type: "exit-background-adjustment" });

    expect(cancelled.backgroundAdjustmentMode).toBe(true);
    expect(exited.backgroundAdjustmentMode).toBe(false);
  });

  it("normalizes legacy reference image documents without rotation", () => {
    const state = referenceState();
    const legacyDocument = {
      ...state.document,
      referenceImage: {
        dataUrl: "data:image/png;base64,legacy",
        visible: true,
        locked: true,
        opacity: 0.3,
        position: vec(5, 6),
        scale: 1.25
      }
    } as typeof state.document;

    const loaded = editorReducer(state, { type: "replace-document", document: legacyDocument, status: "Loaded" });

    expect(loaded.document.referenceImage.rotation).toBe(0);
    expect(loaded.document.referenceImage.opacity).toBe(0.3);
    expect(loaded.document.referenceImage.scale).toBe(1.25);
  });
});

describe("segment sub-mode", () => {
  it("enters Edit mode and activates from Object mode", () => {
    const active = editorReducer(createInitialEditorState(), { type: "activate-segment-tool" });

    expect(active.mode).toBe("edit");
    expect(active.segmentTool?.phase).toBe("start");
    expect(active.visibility.editablePathIds).toEqual(new Set());
    expect(active.status).toBe("Segment: place starting endpoint");
  });

  it("keeps existing paths out of Edit scope when globally activated with no Object selection", () => {
    const active = editorReducer(createInitialEditorState(), { type: "activate-segment-tool" });
    const started = editorReducer(active, { type: "segment-click", point: vec(10, 20) });
    const newPath = activeSegmentPath(started);

    expect(active.visibility.editablePathIds).toEqual(new Set());
    expect(started.visibility.editablePathIds).toEqual(new Set([newPath.id]));
  });

  it("brings only selected Object paths into Edit scope before Segment activation", () => {
    const state = createInitialEditorState();
    const selectedPath = state.document.paths[0]!;
    const active = editorReducer(
      { ...state, selection: selectOnlyRef({ kind: "path" as const, pathId: selectedPath.id }) },
      { type: "activate-segment-tool" }
    );

    expect(active.mode).toBe("edit");
    expect(active.visibility.editablePathIds).toEqual(new Set([selectedPath.id]));
  });

  it("enters Segment sub-mode from Edit mode", () => {
    const active = editorReducer(editState(), { type: "activate-segment-tool" });

    expect(active.segmentTool?.phase).toBe("start");
    expect(active.status).toBe("Segment: place starting endpoint");
  });

  it("creates the starting node on first click", () => {
    const active = editorReducer(editState(), { type: "activate-segment-tool" });
    const started = editorReducer(active, { type: "segment-click", point: vec(10, 20) });
    const path = activeSegmentPath(started);

    expect(started.segmentTool?.phase).toBe("node");
    expect(started.visibility.editablePathIds?.has(path.id)).toBe(true);
    expect(path.nodes).toHaveLength(1);
    expect(path.nodes[0]!.position).toEqual(vec(10, 20));
  });

  it("creates a globally activated new path in the editable scope", () => {
    const active = editorReducer(createInitialEditorState(), { type: "activate-segment-tool" });
    const started = editorReducer(active, { type: "segment-click", point: vec(10, 20) });
    const path = activeSegmentPath(started);

    expect(started.mode).toBe("edit");
    expect(started.visibility.editablePathIds?.has(path.id)).toBe(true);
    expect(path.nodes[0]!.position).toEqual(vec(10, 20));
  });

  it("continues an existing open path from one selected endpoint", () => {
    const base = createInitialEditorState();
    const selectedPath = base.document.paths[0]!;
    const state = editorReducer(
      { ...base, selection: selectOnlyRef({ kind: "path" as const, pathId: selectedPath.id }) },
      { type: "toggle-mode" }
    );
    const path = state.document.paths[0]!;
    const endpoint = path.nodes.at(-1)!;
    const withEndpointSelection = {
      ...state,
      selection: selectOnlyRef({ kind: "anchor" as const, pathId: path.id, nodeId: endpoint.id })
    };

    const active = editorReducer(withEndpointSelection, { type: "activate-segment-tool" });
    const withNode = editorReducer(active, { type: "segment-click", point: vec(760, 420) });

    expect(active.segmentTool?.phase).toBe("node");
    expect(active.segmentTool?.pathId).toBe(path.id);
    expect(activeSegmentPath(withNode).nodes.at(-1)!.position).toEqual(vec(760, 420));
    expect(withNode.selection.active).toEqual({ kind: "handle-out", pathId: path.id, nodeId: endpoint.id });
  });

  it("continues by prepending from a selected first endpoint", () => {
    const base = createInitialEditorState();
    const selectedPath = base.document.paths[0]!;
    const state = editorReducer(
      { ...base, selection: selectOnlyRef({ kind: "path" as const, pathId: selectedPath.id }) },
      { type: "toggle-mode" }
    );
    const path = state.document.paths[0]!;
    const endpoint = path.nodes[0]!;
    const withEndpointSelection = {
      ...state,
      selection: selectOnlyRef({ kind: "anchor" as const, pathId: path.id, nodeId: endpoint.id })
    };

    const active = editorReducer(withEndpointSelection, { type: "activate-segment-tool" });
    const withNode = editorReducer(active, { type: "segment-click", point: vec(160, 430) });
    const withStartHandle = editorReducer(withNode, { type: "segment-click", point: vec(180, 400) });
    const withEndHandle = editorReducer(withStartHandle, { type: "segment-click", point: vec(130, 410) });
    const updated = activeSegmentPath(withEndHandle);

    expect(active.segmentTool?.direction).toBe("prepend");
    expect(updated.nodes[0]!.position).toEqual(vec(160, 430));
    expect(withNode.selection.active).toEqual({ kind: "handle-in", pathId: path.id, nodeId: endpoint.id });
    expect(updated.nodes[1]!.handleIn).toEqual(vec(-40, -20));
    expect(updated.nodes[0]!.handleOut).toEqual(vec(-30, -20));
  });

  it("starts a new path when no valid endpoint is selected", () => {
    const state = editState();
    const path = state.document.paths[0]!;
    const middle = path.nodes[1]!;
    const withMiddleSelection = {
      ...state,
      selection: selectOnlyRef({ kind: "anchor" as const, pathId: path.id, nodeId: middle.id })
    };

    const active = editorReducer(withMiddleSelection, { type: "activate-segment-tool" });
    const started = editorReducer(active, { type: "segment-click", point: vec(12, 34) });

    expect(active.segmentTool?.phase).toBe("start");
    expect(active.segmentTool?.pathId).toBeNull();
    expect(started.document.paths).toHaveLength(state.document.paths.length + 1);
    expect(activeSegmentPath(started).nodes[0]!.position).toEqual(vec(12, 34));
  });

  it("constructs an ordinary segment through endpoint, start-handle, and end-handle phases", () => {
    const started = startSegmentPath();
    const withEndpoint = editorReducer(started, { type: "segment-click", point: vec(100, 0) });
    const withStartHandle = editorReducer(withEndpoint, { type: "segment-click", point: vec(70, 30) });
    const withEndHandle = editorReducer(withStartHandle, { type: "segment-click", point: vec(130, -20) });
    const path = activeSegmentPath(withEndHandle);
    const start = path.nodes[0]!;
    const endpoint = path.nodes[1]!;

    expect(withEndpoint.segmentTool?.phase).toBe("start-handle");
    expect(withStartHandle.segmentTool?.phase).toBe("end-handle");
    expect(withEndHandle.segmentTool?.phase).toBe("node");
    expect(withEndpoint.selection.active).toEqual({ kind: "handle-out", pathId: path.id, nodeId: start.id });
    expect(withStartHandle.selection.active).toEqual({ kind: "handle-in", pathId: path.id, nodeId: endpoint.id });
    expect(start.handleOut).toEqual(vec(70, 30));
    expect(endpoint.handleIn).toEqual(vec(30, -20));
    expect(endpoint.handleOut).toEqual(vec());
    expect(endpoint.pairConstraint).toBe("independent");
  });

  it("updates the active handle live through document geometry", () => {
    const startHandle = editorReducer(startSegmentPath(), { type: "segment-click", point: vec(100, 0) });
    const preview = editorReducer(startHandle, { type: "segment-pointer", point: vec(60, 40) });
    const path = activeSegmentPath(preview);
    const start = path.nodes[0]!;

    expect(preview.selection.active).toEqual({ kind: "handle-out", pathId: path.id, nodeId: start.id });
    expect(start.handleOut).toEqual(vec(60, 40));
  });

  it("does not commit unconfirmed handle preview when completed with Enter", () => {
    const startHandle = editorReducer(startSegmentPath(), { type: "segment-click", point: vec(100, 0) });
    const preview = editorReducer(startHandle, { type: "segment-pointer", point: vec(60, 40) });
    const completed = editorReducer(preview, { type: "complete-segment-tool" });
    const path = completed.document.paths.at(-1)!;

    expect(path.nodes[0]!.handleOut).toEqual(vec());
  });

  it("creates multiple consecutive segments", () => {
    const first = completeSegmentNode(startSegmentPath(), vec(100, 0), vec(70, 30), vec(130, -20));
    const second = completeSegmentNode(first, vec(180, 60), vec(150, 70), vec(220, 80));
    const path = activeSegmentPath(second);

    expect(path.nodes).toHaveLength(3);
    expect(path.nodes[2]!.position).toEqual(vec(180, 60));
    expect(path.nodes[1]!.handleOut).toEqual(vec(50, 70));
    expect(path.nodes[2]!.handleIn).toEqual(vec(40, 20));
  });

  it("completes with Enter during node-position phase", () => {
    const completed = editorReducer(startSegmentPath(), { type: "complete-segment-tool" });

    expect(completed.segmentTool).toBeNull();
    expect(completed.history.undoStack).toHaveLength(1);
    expect(completed.document.paths.at(-1)!.nodes).toHaveLength(1);
  });

  it("completes with Enter during start-handle phase and keeps the endpoint", () => {
    const startHandle = editorReducer(startSegmentPath(), { type: "segment-click", point: vec(100, 0) });
    const completed = editorReducer(startHandle, { type: "complete-segment-tool" });
    const path = completed.document.paths.at(-1)!;

    expect(completed.segmentTool).toBeNull();
    expect(path.nodes).toHaveLength(2);
    expect(path.nodes[0]!.handleOut).toEqual(vec());
  });

  it("completes with Enter during end-handle phase and preserves the start handle", () => {
    const startHandle = editorReducer(startSegmentPath(), { type: "segment-click", point: vec(100, 0) });
    const endHandle = editorReducer(startHandle, { type: "segment-click", point: vec(70, 30) });
    const completed = editorReducer(endHandle, { type: "complete-segment-tool" });
    const path = completed.document.paths.at(-1)!;

    expect(completed.segmentTool).toBeNull();
    expect(path.nodes[0]!.handleOut).toEqual(vec(70, 30));
    expect(path.nodes[1]!.handleIn).toEqual(vec());
  });

  it("closes by clicking the starting node without duplicating it", () => {
    const first = completeSegmentNode(startSegmentPath(), vec(100, 0), vec(80, 30), vec(120, -20));
    const closingStartHandle = editorReducer(first, { type: "segment-click", point: vec(0, 0), closePath: true });
    const closingEndHandle = editorReducer(closingStartHandle, { type: "segment-click", point: vec(-20, -30) });
    const completed = editorReducer(closingEndHandle, { type: "segment-click", point: vec(30, 20) });
    const path = completed.document.paths.at(-1)!;

    expect(closingStartHandle.segmentTool?.phase).toBe("start-handle");
    expect(closingStartHandle.segmentTool?.closing).toBe(true);
    expect(completed.segmentTool).toBeNull();
    expect(path.closed).toBe(true);
    expect(path.nodes).toHaveLength(2);
    expect(path.nodes[1]!.handleOut).toEqual(vec(-120, -30));
    expect(path.nodes[0]!.handleIn).toEqual(vec(30, 20));
  });

  it("keeps the closing segment visible while its handles are edited", () => {
    const first = completeSegmentNode(startSegmentPath(), vec(100, 0), vec(80, 30), vec(120, -20));
    const closingStartHandle = editorReducer(first, { type: "segment-click", point: vec(0, 0), closePath: true });
    const closingStartPreview = editorReducer(closingStartHandle, { type: "segment-pointer", point: vec(-20, -30) });
    const closingEndHandle = editorReducer(closingStartHandle, { type: "segment-click", point: vec(-20, -30) });
    const closingEndPreview = editorReducer(closingEndHandle, { type: "segment-pointer", point: vec(30, 20) });

    expect(activeSegmentPath(closingStartHandle).closed).toBe(true);
    expect(activeSegmentPath(closingStartPreview).closed).toBe(true);
    expect(activeSegmentPath(closingStartPreview).nodes[1]!.handleOut).toEqual(vec(-120, -30));
    expect(activeSegmentPath(closingEndHandle).closed).toBe(true);
    expect(activeSegmentPath(closingEndPreview).closed).toBe(true);
    expect(activeSegmentPath(closingEndPreview).nodes[0]!.handleIn).toEqual(vec(30, 20));
  });

  it("cancels and restores the pre-tool document", () => {
    const initial = editState();
    const started = startSegmentPath(initial);
    const withEndpoint = editorReducer(started, { type: "segment-click", point: vec(100, 0) });
    const cancelled = editorReducer(withEndpoint, { type: "cancel-segment-tool" });

    expect(cancelled.segmentTool).toBeNull();
    expect(cancelled.document).toEqual(initial.document);
    expect(cancelled.history.undoStack).toHaveLength(0);
  });

  it("undoes and redoes construction steps inside the active tool", () => {
    const started = startSegmentPath();
    const startHandle = editorReducer(started, { type: "segment-click", point: vec(100, 0) });
    const endHandle = editorReducer(startHandle, { type: "segment-click", point: vec(70, 30) });
    const undoneStartHandle = editorReducer(endHandle, { type: "undo" });
    const undoneNode = editorReducer(undoneStartHandle, { type: "undo" });
    const redoneNode = editorReducer(undoneNode, { type: "redo" });
    const redoneStartHandle = editorReducer(redoneNode, { type: "redo" });

    expect(undoneStartHandle.segmentTool?.phase).toBe("start-handle");
    expect(activeSegmentPath(undoneStartHandle).nodes[0]!.handleOut).toEqual(vec());
    expect(undoneNode.segmentTool?.phase).toBe("node");
    expect(activeSegmentPath(undoneNode).nodes).toHaveLength(1);
    expect(redoneNode.segmentTool?.phase).toBe("start-handle");
    expect(activeSegmentPath(redoneNode).nodes).toHaveLength(2);
    expect(redoneStartHandle.segmentTool?.phase).toBe("end-handle");
    expect(activeSegmentPath(redoneStartHandle).nodes[0]!.handleOut).toEqual(vec(70, 30));
  });

  it("supports normal undo and redo after completing the path", () => {
    const initial = editState();
    const completed = editorReducer(startSegmentPath(initial), { type: "complete-segment-tool" });
    const undone = editorReducer(completed, { type: "undo" });
    const redone = editorReducer(undone, { type: "redo" });

    expect(completed.document.paths).toHaveLength(initial.document.paths.length + 1);
    expect(undone.document.paths).toHaveLength(initial.document.paths.length);
    expect(redone.document.paths).toHaveLength(initial.document.paths.length + 1);
  });

  it("uses normal history for completed Segment edits", () => {
    const completed = editorReducer(
      completeSegmentNode(startSegmentPath(), vec(100, 0), vec(70, 30), vec(130, -20)),
      { type: "complete-segment-tool" }
    );
    const undone = editorReducer(completed, { type: "undo" });
    const redone = editorReducer(undone, { type: "redo" });

    expect(completed.segmentTool).toBeNull();
    expect(completed.document.paths.at(-1)!.nodes[1]!.handleIn).toEqual(vec(30, -20));
    expect(undone.document.paths.at(-1)!.nodes[1]!.handleIn).toEqual(vec());
    expect(redone.document.paths.at(-1)!.nodes[1]!.handleIn).toEqual(vec(30, -20));
  });

  it("uses supplied snapped points for node and handle placement", () => {
    const point = segmentPlacementPoint(vec(12.25, 19.75));
    const started = editorReducer(editorReducer(editState(), { type: "activate-segment-tool" }), {
      type: "segment-click",
      point
    });

    expect(activeSegmentPath(started).nodes[0]!.position).toEqual(point);
  });

  it("closes on the starting node even when a handle overlaps it", () => {
    const first = completeSegmentNode(startSegmentPath(), vec(100, 0), vec(80, 30), vec(0, 0));
    const closing = editorReducer(first, { type: "segment-click", point: vec(0, 0), closePath: true });

    expect(closing.segmentTool?.phase).toBe("start-handle");
    expect(closing.segmentTool?.activeNodeId).toBe(activeSegmentPath(closing).nodes[1]!.id);
  });

  it("switches away without leaving temporary geometry", () => {
    const initial = editState();
    const started = editorReducer(startSegmentPath(initial), { type: "segment-click", point: vec(100, 0) });
    const switched = editorReducer(started, { type: "toggle-mode" });

    expect(switched.segmentTool).toBeNull();
    expect(switched.document).toEqual(initial.document);
    expect(switched.mode).toBe("object");
  });
});

describe("endpoint extrusion modal", () => {
  it("previews a duplicated endpoint at the pointer and confirms one history entry", () => {
    const initial = createInitialEditorState();
    const path = initial.document.paths[0]!;
    const endpoint = path.nodes.at(-1)!;
    const selected = {
      selected: new Set([refKey({ kind: "anchor", pathId: path.id, nodeId: endpoint.id })]),
      active: { kind: "anchor" as const, pathId: path.id, nodeId: endpoint.id }
    };
    const withSelection = { ...initial, selection: selected };
    const extruding = editorReducer(withSelection, { type: "start-endpoint-extrude" });
    expect(extruding.modal?.kind).toBe("move");
    expect(extruding.document.paths[0]!.nodes).toHaveLength(4);
    expect(extruding.document.paths[0]!.nodes.at(-1)!.position).toEqual(endpoint.position);

    const preview = editorReducer(extruding, { type: "update-modal", pointer: vec(700, 320) });
    expect(preview.document.paths[0]!.nodes.at(-1)!.position).toEqual(vec(700, 320));

    const confirmed = editorReducer(preview, { type: "confirm-modal" });
    expect(confirmed.modal).toBeNull();
    expect(confirmed.history.undoStack).toHaveLength(1);
  });

  it("cancels endpoint extrusion back to the original document", () => {
    const initial = createInitialEditorState();
    const path = initial.document.paths[0]!;
    const endpoint = path.nodes.at(-1)!;
    const extruding = editorReducer(
      {
        ...initial,
        selection: {
          selected: new Set([refKey({ kind: "anchor", pathId: path.id, nodeId: endpoint.id })]),
          active: null
        }
      },
      { type: "start-endpoint-extrude" }
    );
    const cancelled = editorReducer(extruding, { type: "cancel-modal" });
    expect(cancelled.document.paths[0]!.nodes).toHaveLength(3);
    expect(cancelled.history.undoStack).toHaveLength(0);
  });

  it("previews a multi-node extrusion by moving only the active duplicate", () => {
    const initial = createInitialEditorState();
    const path = initial.document.paths[0]!;
    const first = path.nodes[0]!;
    const second = path.nodes[1]!;
    const selected = {
      selected: new Set([
        refKey({ kind: "anchor", pathId: path.id, nodeId: first.id }),
        refKey({ kind: "anchor", pathId: path.id, nodeId: second.id })
      ]),
      active: { kind: "anchor" as const, pathId: path.id, nodeId: second.id }
    };
    const extruding = editorReducer({ ...initial, selection: selected }, { type: "start-endpoint-extrude" });
    expect(extruding.modal?.kind).toBe("move");
    expect(extruding.document.paths).toHaveLength(2);
    const startedPath = extruding.document.paths[1]!;
    expect(startedPath.closed).toBe(true);
    expect(startedPath.nodes.map((node) => node.position)).toEqual([
      first.position,
      second.position,
      second.position,
      first.position
    ]);

    const preview = editorReducer(extruding, { type: "update-modal", pointer: vec(700, 320) });
    const previewPath = preview.document.paths[1]!;
    expect(previewPath.nodes[0]!.position).toEqual(first.position);
    expect(previewPath.nodes[1]!.position).toEqual(second.position);
    expect(previewPath.nodes[2]!.position).toEqual(vec(800, 230));
    expect(previewPath.nodes[3]!.position).toEqual(vec(600, 410));
  });
});

describe("subdivision preview modal", () => {
  it("starts subdivision preview with one new node and confirms one history entry", () => {
    const initial = createInitialEditorState();
    const path = initial.document.paths[0]!;
    const withSelection = {
      ...initial,
      mode: "edit" as const,
      selection: {
        selected: new Set([refKey({ kind: "segment", pathId: path.id, startNodeId: path.nodes[0]!.id })]),
        active: { kind: "segment" as const, pathId: path.id, startNodeId: path.nodes[0]!.id }
      }
    };

    const preview = editorReducer(withSelection, { type: "start-subdivide" });
    expect(preview.subdivideModal?.count).toBe(1);
    expect(preview.document.paths[0]!.nodes).toHaveLength(path.nodes.length + 1);
    expect(preview.selection.selected.size).toBeGreaterThan(withSelection.selection.selected.size);

    const confirmed = editorReducer(preview, { type: "confirm-subdivide" });
    expect(confirmed.subdivideModal).toBeNull();
    expect(confirmed.history.undoStack).toHaveLength(1);
  });

  it("updates subdivision preview count from the original document", () => {
    const initial = createInitialEditorState();
    const path = initial.document.paths[0]!;
    const preview = editorReducer(
      {
        ...initial,
        mode: "edit" as const,
        selection: {
          selected: new Set([refKey({ kind: "segment", pathId: path.id, startNodeId: path.nodes[0]!.id })]),
          active: null
        }
      },
      { type: "start-subdivide" }
    );

    const increased = editorReducer(preview, { type: "update-subdivide-count", delta: 2 });
    expect(increased.subdivideModal?.count).toBe(3);
    expect(increased.document.paths[0]!.nodes).toHaveLength(path.nodes.length + 3);

    const decreased = editorReducer(increased, { type: "update-subdivide-count", delta: -1 });
    expect(decreased.subdivideModal?.count).toBe(2);
    expect(decreased.document.paths[0]!.nodes).toHaveLength(path.nodes.length + 2);
  });

  it("cancels subdivision preview back to the original document and selection", () => {
    const initial = createInitialEditorState();
    const path = initial.document.paths[0]!;
    const selection = {
      selected: new Set([refKey({ kind: "segment", pathId: path.id, startNodeId: path.nodes[0]!.id })]),
      active: { kind: "segment" as const, pathId: path.id, startNodeId: path.nodes[0]!.id }
    };
    const preview = editorReducer({ ...initial, mode: "edit" as const, selection }, { type: "start-subdivide" });

    const cancelled = editorReducer(preview, { type: "cancel-subdivide" });
    expect(cancelled.subdivideModal).toBeNull();
    expect(cancelled.document.paths[0]!.nodes).toHaveLength(path.nodes.length);
    expect(cancelled.selection).toEqual(selection);
    expect(cancelled.history.undoStack).toHaveLength(0);
  });
});

describe("inset modal", () => {
  it("does not start inset in object mode", () => {
    const initial = createInitialEditorState();
    const result = editorReducer({ ...initial, mode: "object" }, { type: "start-inset", pointer: vec(100, 50) });
    expect(result.modal).toBeNull();
    expect(result.status).toBe("Inset is available in Edit Mode");
  });

  it("duplicates a closed path, previews inward offset, and confirms one history entry", () => {
    const initial = createInitialEditorState();
    const a = createNode(vec(0, 0));
    const b = createNode(vec(100, 0));
    const c = createNode(vec(100, 100));
    const d = createNode(vec(0, 100));
    [a, b, c, d].forEach((node) => {
      node.handleInBehavior = "vector";
      node.handleOutBehavior = "vector";
    });
    const path = createPath([a, b, c, d], true);
    path.id = "square";
    const withSquare = {
      ...initial,
      mode: "edit" as const,
      document: { ...initial.document, paths: [path] },
      selection: {
        selected: new Set([refKey({ kind: "path", pathId: "square" })]),
        active: { kind: "path" as const, pathId: "square" }
      }
    };

    const insetting = editorReducer(withSquare, { type: "start-inset", pointer: vec(100, 50) });
    expect(insetting.modal?.kind).toBe("inset");
    expect(insetting.document.paths).toHaveLength(2);

    const preview = editorReducer(insetting, { type: "update-modal", pointer: vec(90, 50) });
    expect(preview.document.paths[1]!.nodes.length).toBeGreaterThan(path.nodes.length);
    expect(bounds(preview.document.paths[1]!.nodes.map((node) => node.position))).toEqual({
      minX: 10,
      minY: 10,
      maxX: 90,
      maxY: 90
    });

    const confirmed = editorReducer(preview, { type: "confirm-modal" });
    expect(confirmed.modal).toBeNull();
    expect(confirmed.history.undoStack).toHaveLength(1);
  });

  it("starts inset from the single editable path when edit selection is empty", () => {
    const initial = createInitialEditorState();
    const a = createNode(vec(0, 0));
    const b = createNode(vec(100, 0));
    const c = createNode(vec(100, 100));
    const d = createNode(vec(0, 100));
    const path = createPath([a, b, c, d], true);
    path.id = "square";
    const insetting = editorReducer(
      {
        ...initial,
        mode: "edit" as const,
        document: { ...initial.document, paths: [path] },
        selection: { selected: new Set(), active: null },
        visibility: { ...initial.visibility, editablePathIds: new Set(["square"]) }
      },
      { type: "start-inset", pointer: vec(100, 50) }
    );

    expect(insetting.modal?.kind).toBe("inset");
    expect(insetting.document.paths).toHaveLength(2);
    const insetPath = insetting.document.paths[1]!;
    expect(insetting.visibility.editablePathIds?.has(insetPath.id)).toBe(true);

    const preview = editorReducer(insetting, { type: "update-modal", pointer: vec(90, 50) });
    expect(preview.document.paths[1]!.nodes.length).toBeGreaterThan(insetPath.nodes.length);
  });

  it("uses the dissolve crossings inset setting during live preview", () => {
    const initial = createInitialEditorState();
    const path = concaveInsetPath();
    const baseState = {
      ...initial,
      mode: "edit" as const,
      document: { ...initial.document, paths: [path] },
      selection: {
        selected: new Set([refKey({ kind: "path", pathId: path.id })]),
        active: { kind: "path" as const, pathId: path.id }
      }
    };
    const normal = editorReducer(
      editorReducer(baseState, { type: "start-inset", pointer: vec(100, 50) }),
      { type: "update-modal", pointer: vec(65, 50) }
    );
    const dissolved = editorReducer(
      editorReducer(
        editorReducer(baseState, { type: "set-inset-settings", inset: { dissolveCrossings: true } }),
        { type: "start-inset", pointer: vec(100, 50) }
      ),
      { type: "update-modal", pointer: vec(65, 50) }
    );

    expect(dissolved.inset.dissolveCrossings).toBe(true);
    expect(dissolved.document.paths[1]!.nodes.length).toBeLessThan(normal.document.paths[1]!.nodes.length);
  });
});

describe("working document restore", () => {
  it("restores document and history so undo and redo continue from the opened state", () => {
    const initial = referenceState().document;
    const afterMove = {
      ...initial,
      referenceImage: { ...initial.referenceImage, position: vec(64, 80) }
    };
    const afterOpacity = {
      ...afterMove,
      referenceImage: { ...afterMove.referenceImage, opacity: 0.2 }
    };
    const redoDocument = {
      ...afterOpacity,
      referenceImage: { ...afterOpacity.referenceImage, rotation: Math.PI / 4 }
    };
    const history = {
      ...pushHistory(pushHistory(createHistory(), "Move reference", initial, afterMove), "Reference opacity", afterMove, afterOpacity),
      redoStack: [{ label: "Rotate reference", before: afterOpacity, after: redoDocument }]
    };

    const restored = editorReducer(createInitialEditorState(), {
      type: "restore-working-document",
      document: afterOpacity,
      history,
      status: "Opened test.bezziator"
    });
    const undone = editorReducer(restored, { type: "undo" });
    const redone = editorReducer(restored, { type: "redo" });

    expect(restored.document.referenceImage).toEqual(afterOpacity.referenceImage);
    expect(restored.history.undoStack).toHaveLength(2);
    expect(restored.history.redoStack).toHaveLength(1);
    expect(undone.document.referenceImage).toEqual(afterMove.referenceImage);
    expect(redone.document.referenceImage).toEqual(redoDocument.referenceImage);
  });
});

describe("segment direct manipulation", () => {
  it("previews segment handle reshaping and confirms it as one undo entry", () => {
    const initial = createInitialEditorState();
    const a = createNode(vec(0, 0));
    const b = createNode(vec(120, 0));
    a.id = "a";
    b.id = "b";
    a.handleOut = vec(40, 0);
    b.handleIn = vec(-40, 0);
    a.pairConstraint = "smooth";
    b.pairConstraint = "smooth";
    const path = createPath([a, b], false);
    path.id = "path";
    const editState = {
      ...initial,
      mode: "edit" as const,
      document: { ...initial.document, paths: [path] },
      selection: selectOnlyRef({ kind: "segment", pathId: "path", startNodeId: "a" })
    };

    const reshaping = editorReducer(editState, {
      type: "start-segment-reshape",
      ref: { kind: "segment", pathId: "path", startNodeId: "a" },
      pointer: vec(60, 0),
      t: 0.5
    });
    const preview = editorReducer(reshaping, { type: "update-segment-reshape", pointer: vec(60, 36) });
    const previewPath = preview.document.paths[0]!;

    expect(previewPath.nodes[0]!.position).toEqual(vec(0, 0));
    expect(previewPath.nodes[1]!.position).toEqual(vec(120, 0));
    expect(previewPath.nodes[0]!.handleOut.y).toBeGreaterThan(0);
    expect(previewPath.nodes[1]!.handleIn.y).toBeGreaterThan(0);
    expect(previewPath.nodes[0]!.pairConstraint).toBe("independent");
    expect(previewPath.nodes[1]!.pairConstraint).toBe("independent");

    const confirmed = editorReducer(preview, { type: "confirm-segment-reshape" });
    const undone = editorReducer(confirmed, { type: "undo" });
    expect(confirmed.segmentReshape).toBeNull();
    expect(confirmed.history.undoStack).toHaveLength(1);
    expect(undone.document.paths[0]).toEqual(path);
  });
});

const round = (value: number) => Math.round(value * 1e6) / 1e6;

const bounds = (points: ReturnType<typeof vec>[]) => ({
  minX: round(Math.min(...points.map((point) => point.x))),
  minY: round(Math.min(...points.map((point) => point.y))),
  maxX: round(Math.max(...points.map((point) => point.x))),
  maxY: round(Math.max(...points.map((point) => point.y)))
});

const twoPathState = () => {
  const initial = createInitialEditorState();
  const a = createNode(vec(0, 0));
  const b = createNode(vec(100, 0));
  a.id = "a";
  b.id = "b";
  const selected = createPath([a, b], false);
  selected.id = "selected";
  const c = createNode(vec(0, 100));
  const d = createNode(vec(100, 100));
  c.id = "c";
  d.id = "d";
  const other = createPath([c, d], false);
  other.id = "other";
  return {
    ...initial,
    document: { ...initial.document, paths: [selected, other] },
    selection: {
      selected: new Set([refKey({ kind: "path", pathId: "selected" })]),
      active: { kind: "path" as const, pathId: "selected" }
    }
  };
};

const referenceState = () => {
  const initial = createInitialEditorState();
  return {
    ...initial,
    document: {
      ...initial.document,
      referenceImage: {
        dataUrl: "data:image/png;base64,reference",
        visible: true,
        locked: true,
        opacity: 0.4,
        position: vec(40, 70),
        scale: 2,
        rotation: 0
      }
    }
  };
};

const editState = () => editorReducer(createInitialEditorState(), { type: "toggle-mode" });

const linePath = (id: string, count: number) => {
  const path = createPath(
    Array.from({ length: count }, (_, index) => createNode(vec(index * 20, 100))),
    false
  );
  path.id = id;
  return path;
};

const concaveInsetPath = () => {
  const path = createPath([
    vec(0, 0),
    vec(160, 0),
    vec(160, 60),
    vec(90, 60),
    vec(90, 140),
    vec(70, 140),
    vec(70, 60),
    vec(0, 60)
  ].map((point) => {
    const node = createNode(point);
    node.handleInBehavior = "vector";
    node.handleOutBehavior = "vector";
    return node;
  }), true);
  path.id = "concave";
  return path;
};

const selectOnlyRef = (ref: Parameters<typeof refKey>[0]) => ({
  selected: new Set([refKey(ref)]),
  active: ref
});

const startSegmentPath = (state = editState()) => {
  const active = editorReducer(state, { type: "activate-segment-tool" });
  return editorReducer(active, { type: "segment-click", point: vec(0, 0) });
};

const completeSegmentNode = (
  state: ReturnType<typeof createInitialEditorState>,
  nodePoint: ReturnType<typeof vec>,
  incomingPoint: ReturnType<typeof vec>,
  outgoingPoint: ReturnType<typeof vec>
) => {
  const withNode = editorReducer(state, { type: "segment-click", point: nodePoint });
  const withIncoming = editorReducer(withNode, { type: "segment-click", point: incomingPoint });
  return editorReducer(withIncoming, { type: "segment-click", point: outgoingPoint });
};

const activeSegmentPath = (state: ReturnType<typeof createInitialEditorState>) => {
  const pathId = state.segmentTool?.pathId ?? state.document.paths.at(-1)?.id;
  const path = state.document.paths.find((candidate) => candidate.id === pathId);
  if (!path) {
    throw new Error("Expected active segment path");
  }
  return path;
};
