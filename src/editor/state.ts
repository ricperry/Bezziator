import type {
  AxisConstraint,
  ControlElementRef,
  EditorMode,
  EditablePath,
  BezziatorDocument,
  PivotMode,
  ProportionalSettings,
  SelectionState,
  TransformKind,
  Vec2
} from "../core/types";
import { cloneDocument, createNode, createPath, createSampleDocument, findPath, nodeIndex, normalizeDocument } from "../core/document";
import { createHistory, type HistoryState, normalizeHistory, pushHistory, redo, undo } from "../core/history";
import { reshapeSegmentHandles } from "../core/handles";
import { applyInsetOffset, beginInset } from "../core/inset";
import { parseRefKey, refKey } from "../core/refs";
import { emptySelection, selectAllForMode, selectOnly, selectedBoundsPoints, selectedRefs, toggleSelection } from "../core/selection";
import { simplifySelection, simplifyToleranceFromDrag } from "../core/simplify";
import { subdivideSelection, subdivisionCuts } from "../core/subdivision";
import { beginExtrude } from "../core/topology";
import { applyTransformWithWarnings, resolveTransformPivot, type MoveConstraint, type TransformWarning } from "../core/transforms";
import { add, distance, subtract, vec } from "../core/vec";
import { defaultViewport, type ViewportState } from "./viewport";

export type ModalTarget = "selection" | "reference-image";

export type ModalState = {
  kind: TransformKind;
  target: ModalTarget;
  moveTarget: MoveTarget;
  moveConstraint: MoveConstraint;
  startDocument: BezziatorDocument;
  historyStartDocument: BezziatorDocument;
  historyLabel: string;
  startPointer: Vec2;
  currentPointer: Vec2;
  axis: AxisConstraint;
  preserveHandleAngle: boolean;
  precision: boolean;
  numericInput: string | null;
  warningStatus: string | null;
};

export type MoveTarget = "handle" | "node" | "other";

export type SubdivideModalState = {
  startDocument: BezziatorDocument;
  startSelection: SelectionState;
  count: number;
};

export type SimplifyModalState = {
  startDocument: BezziatorDocument;
  startSelection: SelectionState;
  startPointer: Vec2;
  currentPointer: Vec2;
  tolerance: number;
  removedNodeCount: number;
  maxDeviation: number;
};

export type SegmentToolPhase = "start" | "node" | "start-handle" | "end-handle";

type SegmentToolSnapshot = {
  phase: SegmentToolPhase;
  pathId: string | null;
  activeNodeId: string | null;
  segmentStartNodeId: string | null;
  segmentEndNodeId: string | null;
  closing: boolean;
  previewPoint: Vec2 | null;
  direction: "append" | "prepend";
  selection: SelectionState;
};

export type SegmentToolState = SegmentToolSnapshot & {
  startDocument: BezziatorDocument;
  startHistory: HistoryState;
  confirmedDocument: BezziatorDocument;
  phaseUndoStack: SegmentToolSnapshot[];
  phaseRedoStack: SegmentToolSnapshot[];
};

export type SegmentReshapeState = {
  ref: Extract<ControlElementRef, { kind: "segment" }>;
  startDocument: BezziatorDocument;
  startPointer: Vec2;
  currentPointer: Vec2;
  t: number;
};

export type InsetSettings = {
  dissolveCrossings: boolean;
};

export type VisibilityState = {
  hiddenPathIds: Set<string>;
  hiddenControlRefs: Set<string>;
  editablePathIds: Set<string> | null;
};

export type EditorState = {
  document: BezziatorDocument;
  selection: SelectionState;
  mode: EditorMode;
  visibility: VisibilityState;
  pivotMode: PivotMode;
  cursor: Vec2;
  proportional: ProportionalSettings;
  inset: InsetSettings;
  viewport: ViewportState;
  previousFocusViewport: ViewportState | null;
  history: HistoryState;
  modal: ModalState | null;
  subdivideModal: SubdivideModalState | null;
  simplifyModal: SimplifyModalState | null;
  segmentTool: SegmentToolState | null;
  segmentReshape: SegmentReshapeState | null;
  backgroundAdjustmentMode: boolean;
  status: string;
};

export type EditorAction =
  | { type: "set-document"; document: BezziatorDocument; label: string }
  | { type: "replace-document"; document: BezziatorDocument; status?: string }
  | { type: "restore-working-document"; document: BezziatorDocument; history: HistoryState; status?: string }
  | { type: "set-selection"; selection: SelectionState }
  | { type: "select-ref"; ref: ControlElementRef; additive: boolean }
  | { type: "select-refs"; refs: ControlElementRef[]; additive: boolean }
  | { type: "clear-selection" }
  | { type: "select-all" }
  | { type: "toggle-mode" }
  | { type: "toggle-focus-selection" }
  | { type: "hide-selection" }
  | { type: "show-hidden" }
  | { type: "set-pivot"; pivotMode: PivotMode }
  | { type: "set-cursor"; cursor: Vec2 }
  | { type: "set-proportional"; proportional: Partial<ProportionalSettings> }
  | { type: "set-inset-settings"; inset: Partial<InsetSettings> }
  | { type: "set-viewport"; viewport: ViewportState }
  | { type: "toggle-selection-frame"; screenSize: Vec2 }
  | { type: "enter-background-adjustment" }
  | { type: "exit-background-adjustment" }
  | { type: "activate-segment-tool" }
  | { type: "cancel-segment-tool" }
  | { type: "complete-segment-tool" }
  | { type: "segment-pointer"; point: Vec2 }
  | { type: "segment-click"; point: Vec2; closePath?: boolean }
  | { type: "start-modal"; kind: TransformKind; pointer: Vec2; target?: ModalTarget }
  | { type: "start-endpoint-extrude" }
  | { type: "start-inset"; pointer: Vec2 }
  | { type: "start-subdivide" }
  | { type: "update-subdivide-count"; delta: number }
  | { type: "confirm-subdivide" }
  | { type: "cancel-subdivide" }
  | { type: "start-simplify"; pointer: Vec2 }
  | { type: "update-simplify"; pointer: Vec2 }
  | { type: "confirm-simplify" }
  | { type: "cancel-simplify" }
  | { type: "start-segment-reshape"; ref: Extract<ControlElementRef, { kind: "segment" }>; pointer: Vec2; t: number }
  | { type: "update-segment-reshape"; pointer: Vec2 }
  | { type: "confirm-segment-reshape" }
  | { type: "cancel-segment-reshape" }
  | { type: "update-modal"; pointer: Vec2; precision?: boolean }
  | { type: "set-modal-precision"; precision: boolean }
  | { type: "set-modal-axis"; axis: AxisConstraint }
  | { type: "set-modal-numeric-input"; input: string }
  | { type: "cycle-modal-move-constraint"; alternate: boolean }
  | { type: "toggle-modal-handle-angle" }
  | { type: "confirm-modal" }
  | { type: "cancel-modal" }
  | { type: "undo" }
  | { type: "redo" }
  | { type: "status"; status: string };

export const createInitialEditorState = (): EditorState => ({
  document: createSampleDocument(),
  selection: emptySelection(),
  mode: "object",
  visibility: {
    hiddenPathIds: new Set<string>(),
    hiddenControlRefs: new Set<string>(),
    editablePathIds: null
  },
  pivotMode: "selection-median",
  cursor: vec(512, 384),
  proportional: {
    enabled: false,
    radius: 160,
    falloff: "smooth",
    connectedOnly: true
  },
  inset: {
    dissolveCrossings: false
  },
  viewport: defaultViewport(),
  previousFocusViewport: null,
  history: createHistory(),
  modal: null,
  subdivideModal: null,
  simplifyModal: null,
  segmentTool: null,
  segmentReshape: null,
  backgroundAdjustmentMode: false,
  status: "Ready"
});

export const editorReducer = (state: EditorState, action: EditorAction): EditorState => {
  switch (action.type) {
    case "set-document": {
      const document = normalizeDocument(action.document);
      const hasReference = Boolean(document.referenceImage.dataUrl);
      return {
        ...state,
        document,
        visibility: reconcileVisibility(document, state.visibility),
        previousFocusViewport: null,
        modal: hasReference ? state.modal : null,
        subdivideModal: null,
        simplifyModal: null,
        segmentTool: null,
        segmentReshape: null,
        backgroundAdjustmentMode: hasReference ? state.backgroundAdjustmentMode : false,
        history: pushHistory(state.history, action.label, state.document, document),
        status: action.label
      };
    }
    case "replace-document": {
      const document = normalizeDocument(action.document);
      const hasReference = Boolean(document.referenceImage.dataUrl);
      return {
        ...state,
        document,
        visibility: emptyVisibility(),
        previousFocusViewport: null,
        modal: hasReference ? state.modal : null,
        subdivideModal: null,
        simplifyModal: null,
        segmentTool: null,
        segmentReshape: null,
        backgroundAdjustmentMode: hasReference ? state.backgroundAdjustmentMode : false,
        status: action.status ?? state.status
      };
    }
    case "restore-working-document": {
      const document = normalizeDocument(action.document);
      const hasReference = Boolean(document.referenceImage.dataUrl);
      return {
        ...state,
        document,
        selection: emptySelection(),
        visibility: emptyVisibility(),
        previousFocusViewport: null,
        history: normalizeHistory(action.history),
        modal: null,
        subdivideModal: null,
        simplifyModal: null,
        segmentTool: null,
        segmentReshape: null,
        backgroundAdjustmentMode: hasReference ? state.backgroundAdjustmentMode : false,
        status: action.status ?? "Opened Bezziator document"
      };
    }
    case "set-selection":
      return { ...state, selection: action.selection };
    case "select-ref":
      return {
        ...state,
        selection: action.additive ? toggleSelection(state.selection, action.ref) : selectOnly(action.ref),
        status: action.ref.kind
      };
    case "select-refs": {
      const selected = action.additive ? new Set(state.selection.selected) : new Set<string>();
      action.refs.forEach((ref) => selected.add(refKey(ref)));
      return {
        ...state,
        selection: { selected, active: action.refs.at(-1) ?? state.selection.active },
        status: `Selected ${selected.size}`
      };
    }
    case "clear-selection":
      return { ...state, selection: emptySelection(), status: "Deselected" };
    case "select-all":
      return {
        ...state,
        selection: filterSelectionForVisibility(
          selectAllForMode(state.document, state.mode === "edit"),
          state.document,
          state.mode,
          state.visibility
        ),
        status: "Selected all"
      };
    case "toggle-mode":
      if (state.segmentTool) {
        return toggleMode(cancelSegmentTool(state, "Segment cancelled"));
      }
      return toggleMode(state);
    case "toggle-focus-selection":
      return toggleFocusSelection(state);
    case "hide-selection":
      return hideSelection(state);
    case "show-hidden":
      return {
        ...state,
        selection: filterSelectionForVisibility(state.selection, state.document, state.mode, emptyVisibility()),
        visibility: { ...emptyVisibility(), editablePathIds: state.visibility.editablePathIds },
        status: "Revealed hidden"
      };
    case "set-pivot":
      return { ...state, pivotMode: action.pivotMode };
    case "set-cursor":
      return { ...state, cursor: action.cursor, status: "Cursor placed" };
    case "set-proportional":
      return { ...state, proportional: { ...state.proportional, ...action.proportional } };
    case "set-inset-settings":
      return { ...state, inset: { ...state.inset, ...action.inset } };
    case "set-viewport":
      return { ...state, viewport: action.viewport };
    case "toggle-selection-frame":
      return toggleSelectionFrame(state, action.screenSize);
    case "enter-background-adjustment":
      if (state.segmentTool) {
        return editorReducer(cancelSegmentTool(state, "Segment cancelled"), action);
      }
      if (!state.document.referenceImage.dataUrl) {
        return { ...state, status: "Load a reference image first" };
      }
      return {
        ...state,
        backgroundAdjustmentMode: true,
        subdivideModal: null,
        simplifyModal: null,
        status: "Background adjustment: G move | S scale | R rotate | Esc exit"
      };
    case "exit-background-adjustment":
      return {
        ...state,
        backgroundAdjustmentMode: false,
        modal: null,
        simplifyModal: null,
        status: "Background adjustment off"
      };
    case "activate-segment-tool":
      return activateSegmentTool(state);
    case "cancel-segment-tool":
      return cancelSegmentTool(state, "Segment cancelled");
    case "complete-segment-tool":
      return completeSegmentTool(state);
    case "segment-pointer":
      return updateSegmentPointer(state, action.point);
    case "segment-click":
      return clickSegmentTool(state, action.point, Boolean(action.closePath));
    case "start-modal":
      if (state.segmentTool) {
        return { ...state, status: "Finish or cancel Segment sub-mode first" };
      }
      if (state.segmentReshape) {
        return { ...state, status: "Finish or cancel segment reshape first" };
      }
      if (state.simplifyModal) {
        return { ...state, status: "Finish or cancel simplification first" };
      }
      return startModal(state, action.kind, action.pointer, action.target);
    case "start-endpoint-extrude": {
      const result = beginExtrude(state.document, selectionForEditableScope(state));
      if (result.changedCount === 0 || !result.startPoint) {
        return { ...state, status: result.message };
      }
      return {
        ...state,
        document: result.document,
        selection: result.selection,
        modal: {
          kind: "move",
          target: "selection",
          moveTarget: "node",
          moveConstraint: "free",
          startDocument: cloneDocument(result.document),
          historyStartDocument: cloneDocument(state.document),
          historyLabel: result.message,
          startPointer: result.startPoint,
          currentPointer: result.startPoint,
          axis: null,
          preserveHandleAngle: false,
          precision: false,
          numericInput: null,
          warningStatus: null
        },
        subdivideModal: null,
        simplifyModal: null,
        segmentReshape: null,
        status: "Extrude: move pointer | click or Enter confirms | Esc cancels"
      };
    }
    case "start-inset": {
      if (state.mode !== "edit") {
        return { ...state, status: "Inset is available in Edit Mode" };
      }
      const result = beginInset(state.document, insetSelectionForState(state));
      if (result.changedCount === 0 || !result.startPoint) {
        return { ...state, status: result.message };
      }
      return {
        ...state,
        document: result.document,
        selection: result.selection,
        visibility: {
          ...state.visibility,
          editablePathIds: expandEditablePathIds(state.visibility.editablePathIds, selectedPathIds(result.selection))
        },
        modal: {
          kind: "inset",
          target: "selection",
          moveTarget: "other",
          moveConstraint: "free",
          startDocument: cloneDocument(result.document),
          historyStartDocument: cloneDocument(state.document),
          historyLabel: result.message,
          startPointer: action.pointer,
          currentPointer: action.pointer,
          axis: null,
          preserveHandleAngle: false,
          precision: false,
          numericInput: null,
          warningStatus: null
        },
        subdivideModal: null,
        simplifyModal: null,
        segmentReshape: null,
        status: "Inset: drag inward/outward | Enter confirm | Esc cancel"
      };
    }
    case "start-subdivide": {
      if (state.segmentTool) {
        return { ...state, status: "Finish or cancel Segment sub-mode first" };
      }
      if (state.simplifyModal) {
        return { ...state, status: "Finish or cancel simplification first" };
      }
      const startDocument = cloneDocument(state.document);
      const startSelection = cloneSelection(selectionForEditableScope(state));
      const result = subdivideSelection(startDocument, startSelection, subdivisionCuts(1));
      if (result.changedCount === 0) {
        return { ...state, status: "Select segment(s) or adjacent nodes first" };
      }
      return {
        ...state,
        document: result.document,
        selection: result.selection,
        modal: null,
        simplifyModal: null,
        segmentReshape: null,
        subdivideModal: {
          startDocument,
          startSelection,
          count: 1
        },
        status: subdivisionModalStatus(1)
      };
    }
    case "update-subdivide-count": {
      if (!state.subdivideModal) {
        return state;
      }
      const count = clampSubdivisionCount(state.subdivideModal.count + action.delta);
      if (count === state.subdivideModal.count) {
        return state;
      }
      const result = subdivideSelection(
        state.subdivideModal.startDocument,
        state.subdivideModal.startSelection,
        subdivisionCuts(count)
      );
      return {
        ...state,
        document: result.document,
        selection: result.selection,
        subdivideModal: { ...state.subdivideModal, count },
        status: subdivisionModalStatus(count)
      };
    }
    case "confirm-subdivide":
      if (!state.subdivideModal) {
        return state;
      }
      return {
        ...state,
        history: pushHistory(
          state.history,
          `Subdivide ${state.subdivideModal.count}`,
          state.subdivideModal.startDocument,
          state.document
        ),
        subdivideModal: null,
        status: `Subdivided with ${state.subdivideModal.count} new node${state.subdivideModal.count === 1 ? "" : "s"} per segment`
      };
    case "cancel-subdivide":
      if (!state.subdivideModal) {
        return state;
      }
      return {
        ...state,
        document: state.subdivideModal.startDocument,
        selection: state.subdivideModal.startSelection,
        subdivideModal: null,
        status: "Subdivide cancelled"
      };
    case "start-simplify":
      return startSimplify(state, action.pointer);
    case "update-simplify":
      if (!state.simplifyModal) {
        return state;
      }
      return previewSimplify({
        ...state,
        simplifyModal: { ...state.simplifyModal, currentPointer: action.pointer }
      });
    case "confirm-simplify":
      if (!state.simplifyModal) {
        return state;
      }
      if (state.simplifyModal.removedNodeCount === 0) {
        return {
          ...state,
          document: state.simplifyModal.startDocument,
          selection: state.simplifyModal.startSelection,
          simplifyModal: null,
          status: "Simplify left the selection unchanged"
        };
      }
      return {
        ...state,
        history: pushHistory(state.history, "Simplify curves", state.simplifyModal.startDocument, state.document),
        simplifyModal: null,
        status: simplifyConfirmedStatus(state.simplifyModal)
      };
    case "cancel-simplify":
      if (!state.simplifyModal) {
        return state;
      }
      return {
        ...state,
        document: state.simplifyModal.startDocument,
        selection: state.simplifyModal.startSelection,
        simplifyModal: null,
        status: "Simplify cancelled"
      };
    case "start-segment-reshape":
      if (state.mode !== "edit") {
        return state;
      }
      if (!segmentEditable(state, action.ref)) {
        return state;
      }
      return {
        ...state,
        modal: null,
        subdivideModal: null,
        simplifyModal: null,
        segmentTool: null,
        segmentReshape: {
          ref: action.ref,
          startDocument: cloneDocument(state.document),
          startPointer: action.pointer,
          currentPointer: action.pointer,
          t: action.t
        },
        status: "Reshape segment"
      };
    case "update-segment-reshape":
      if (!state.segmentReshape) {
        return state;
      }
      return previewSegmentReshape({
        ...state,
        segmentReshape: { ...state.segmentReshape, currentPointer: action.pointer }
      });
    case "confirm-segment-reshape":
      if (!state.segmentReshape) {
        return state;
      }
      return {
        ...state,
        history: pushHistory(state.history, "Reshape segment", state.segmentReshape.startDocument, state.document),
        segmentReshape: null,
        status: "Segment reshaped"
      };
    case "cancel-segment-reshape":
      if (!state.segmentReshape) {
        return state;
      }
      return {
        ...state,
        document: state.segmentReshape.startDocument,
        segmentReshape: null,
        status: "Segment reshape cancelled"
      };
    case "update-modal":
      if (!state.modal) {
        return state;
      }
      return previewModal({
        ...state,
        modal: { ...state.modal, currentPointer: action.pointer, precision: action.precision ?? state.modal.precision }
      });
    case "set-modal-precision":
      if (!state.modal || state.modal.precision === action.precision) {
        return state;
      }
      return previewModal({ ...state, modal: { ...state.modal, precision: action.precision } });
    case "set-modal-axis":
      if (!state.modal) {
        return state;
      }
      return previewModal({ ...state, modal: { ...state.modal, axis: action.axis } });
    case "set-modal-numeric-input":
      if (!state.modal || state.modal.kind !== "scale") {
        return state;
      }
      return previewModal({ ...state, modal: { ...state.modal, numericInput: action.input } });
    case "cycle-modal-move-constraint":
      if (!state.modal || state.modal.kind !== "move" || state.modal.target !== "selection") {
        return state;
      }
      return previewModal({
        ...state,
        modal: {
          ...state.modal,
          moveConstraint: nextMoveConstraint(state.modal.moveTarget, state.modal.moveConstraint, action.alternate),
        }
      });
    case "toggle-modal-handle-angle":
      if (!state.modal) {
        return state;
      }
      return previewModal({
        ...state,
        modal: { ...state.modal, preserveHandleAngle: !state.modal.preserveHandleAngle }
      });
    case "confirm-modal":
      if (!state.modal) {
        return state;
      }
      return {
        ...state,
        history: pushHistory(state.history, state.modal.historyLabel, state.modal.historyStartDocument, state.document),
        modal: null,
        status: state.modal.warningStatus ?? "Transform confirmed"
      };
    case "cancel-modal":
      if (!state.modal) {
        return state;
      }
      return {
        ...state,
        document: state.modal.historyStartDocument,
        visibility: reconcileVisibility(state.modal.historyStartDocument, state.visibility),
        modal: null,
        status: "Transform cancelled"
      };
    case "undo": {
      if (state.segmentTool) {
        return undoSegmentStep(state);
      }
      const result = undo(state.history, state.document);
      return { ...state, document: result.document, history: result.history, modal: null, subdivideModal: null, simplifyModal: null, segmentTool: null, segmentReshape: null, status: "Undo" };
    }
    case "redo": {
      if (state.segmentTool) {
        return redoSegmentStep(state);
      }
      const result = redo(state.history, state.document);
      return { ...state, document: result.document, history: result.history, modal: null, subdivideModal: null, simplifyModal: null, segmentTool: null, segmentReshape: null, status: "Redo" };
    }
    case "status":
      return { ...state, status: action.status };
  }
};

const toggleMode = (state: EditorState): EditorState => ({
  ...state,
  mode: state.mode === "edit" ? "object" : "edit",
  selection: emptySelection(),
  visibility: {
    ...state.visibility,
    editablePathIds: state.mode === "edit" ? null : editScopePathIds(state)
  },
  status: state.mode === "edit" ? "Object Mode" : "Edit Mode"
});

export const segmentPlacementPoint = (point: Vec2): Vec2 => point;

const activateSegmentTool = (state: EditorState): EditorState => {
  if (state.segmentTool) {
    return { ...state, status: segmentStatus(state.segmentTool.phase) };
  }
  const editState = state.mode === "edit"
    ? state
    : {
        ...state,
        mode: "edit" as const,
        selection: emptySelection(),
        visibility: {
          ...state.visibility,
          editablePathIds: selectedObjectPathIds(state)
        }
      };
  const endpoint = selectedOpenEndpoint(editState);
  const selection = endpoint
    ? selectOnly({ kind: "anchor", pathId: endpoint.pathId, nodeId: endpoint.nodeId })
    : editState.selection;
  return {
    ...editState,
    modal: null,
    subdivideModal: null,
    simplifyModal: null,
    backgroundAdjustmentMode: false,
    selection,
    visibility: endpoint
      ? {
          ...editState.visibility,
          editablePathIds: expandEditablePathIds(editState.visibility.editablePathIds, new Set([endpoint.pathId]))
        }
      : editState.visibility,
    segmentTool: {
      startDocument: cloneDocument(editState.document),
      startHistory: editState.history,
      confirmedDocument: cloneDocument(editState.document),
      phase: endpoint ? "node" : "start",
      pathId: endpoint?.pathId ?? null,
      activeNodeId: null,
      segmentStartNodeId: null,
      segmentEndNodeId: null,
      closing: false,
      previewPoint: null,
      direction: endpoint?.direction ?? "append",
      selection: cloneSelection(selection),
      phaseUndoStack: [],
      phaseRedoStack: []
    },
    status: segmentStatus(endpoint ? "node" : "start")
  };
};

const clickSegmentTool = (state: EditorState, rawPoint: Vec2, closePath: boolean): EditorState => {
  const tool = state.segmentTool;
  if (!tool) {
    return state;
  }
  const point = segmentPlacementPoint(rawPoint);
  const before = segmentSnapshot(state);
  if (tool.phase === "start") {
    const node = createNode(point);
    const path = createPath([node], false);
    return updateSegmentToolState(state, before, {
      document: { ...state.document, paths: [...state.document.paths, path] },
      phase: "node",
      pathId: path.id,
      activeNodeId: null,
      segmentStartNodeId: null,
      segmentEndNodeId: null,
      closing: false,
      previewPoint: null,
      direction: "append",
      selection: selectOnly({ kind: "anchor", pathId: path.id, nodeId: node.id }),
      status: segmentStatus("node")
    });
  }
  const path = findSegmentPath(state.document, tool.pathId);
  if (!path) {
    return cancelSegmentTool(state, "Segment cancelled");
  }
  if (tool.phase === "node") {
    const startNode = tool.direction === "append" ? path.nodes.at(-1)! : path.nodes[0]!;
    if (closePath && path.nodes.length > 1) {
      const endNode = tool.direction === "append" ? path.nodes[0]! : path.nodes.at(-1)!;
      const startHandleRef = segmentHandleRef(tool.direction, "start-handle", path.id, startNode.id);
      const closedDocument = updateSegmentPath(state.document, path.id, (currentPath) => ({
        ...currentPath,
        closed: true
      }));
      return updateSegmentToolState(state, before, {
        document: closedDocument,
        phase: "start-handle",
        pathId: path.id,
        activeNodeId: startNode.id,
        segmentStartNodeId: startNode.id,
        segmentEndNodeId: endNode.id,
        closing: true,
        previewPoint: null,
        direction: tool.direction,
        selection: selectOnly(startHandleRef),
        status: "Segment: place closing start handle"
      });
    }
    const node = createNode(point);
    const document = updateSegmentPath(state.document, path.id, (currentPath) => ({
      ...currentPath,
      nodes: tool.direction === "prepend" ? [node, ...currentPath.nodes] : [...currentPath.nodes, node]
    }));
    return updateSegmentToolState(state, before, {
      document,
      phase: "start-handle",
      pathId: path.id,
      activeNodeId: startNode.id,
      segmentStartNodeId: startNode.id,
      segmentEndNodeId: node.id,
      closing: false,
      previewPoint: null,
      direction: tool.direction,
      selection: selectOnly(segmentHandleRef(tool.direction, "start-handle", path.id, startNode.id)),
      status: segmentStatus("start-handle")
    });
  }
  if (!tool.activeNodeId) {
    return state;
  }
  if (tool.phase === "start-handle") {
    const document = updateSegmentNodeHandle(
      state.document,
      tool.pathId,
      tool.activeNodeId,
      segmentHandleSide(tool.direction, "start-handle"),
      point
    );
    const nextActiveNodeId = tool.segmentEndNodeId ?? tool.activeNodeId;
    return updateSegmentToolState(state, before, {
      document,
      phase: "end-handle",
      pathId: tool.pathId,
      activeNodeId: nextActiveNodeId,
      segmentStartNodeId: tool.segmentStartNodeId,
      segmentEndNodeId: tool.segmentEndNodeId,
      closing: tool.closing,
      previewPoint: null,
      direction: tool.direction,
      selection: selectOnly(segmentHandleRef(tool.direction, "end-handle", tool.pathId!, nextActiveNodeId)),
      status: tool.closing ? "Segment: place closing end handle" : segmentStatus("end-handle")
    });
  }
  const documentWithHandle = updateSegmentNodeHandle(
    state.document,
    tool.pathId,
    tool.activeNodeId,
    segmentHandleSide(tool.direction, "end-handle"),
    point
  );
  if (tool.closing) {
    const closedDocument = updateSegmentPath(documentWithHandle, tool.pathId, (currentPath) => ({
      ...currentPath,
      closed: true
    }));
    const withClosedStep = updateSegmentToolState(state, before, {
      document: closedDocument,
      phase: "end-handle",
      pathId: tool.pathId,
      activeNodeId: tool.activeNodeId,
      segmentStartNodeId: tool.segmentStartNodeId,
      segmentEndNodeId: tool.segmentEndNodeId,
      closing: true,
      previewPoint: null,
      direction: tool.direction,
      selection: selectOnly(segmentHandleRef(tool.direction, "end-handle", tool.pathId!, tool.activeNodeId)),
      status: "Segment path closed"
    });
    return completeSegmentTool(withClosedStep);
  }
  return updateSegmentToolState(state, before, {
    document: documentWithHandle,
    phase: "node",
    pathId: tool.pathId,
    activeNodeId: null,
    segmentStartNodeId: null,
    segmentEndNodeId: null,
    closing: false,
    previewPoint: null,
    direction: tool.direction,
    selection: selectOnly({ kind: "anchor", pathId: tool.pathId!, nodeId: tool.activeNodeId }),
    status: segmentStatus("node")
  });
};

const updateSegmentPointer = (state: EditorState, rawPoint: Vec2): EditorState => {
  if (!state.segmentTool) {
    return state;
  }
  if (
    (state.segmentTool.phase === "start-handle" || state.segmentTool.phase === "end-handle") &&
    state.segmentTool.pathId &&
    state.segmentTool.activeNodeId
  ) {
    const point = segmentPlacementPoint(rawPoint);
    return {
      ...state,
      document: updateSegmentNodeHandle(
        state.document,
        state.segmentTool.pathId,
        state.segmentTool.activeNodeId,
        segmentHandleSide(state.segmentTool.direction, state.segmentTool.phase),
        point
      ),
      segmentTool: {
        ...state.segmentTool,
        previewPoint: point
      }
    };
  }
  return {
    ...state,
    segmentTool: {
      ...state.segmentTool,
      previewPoint: segmentPlacementPoint(rawPoint)
    }
  };
};

const completeSegmentTool = (state: EditorState): EditorState => {
  const tool = state.segmentTool;
  if (!tool) {
    return state;
  }
  if (!tool.pathId) {
    return {
      ...state,
      document: tool.startDocument,
      history: tool.startHistory,
      segmentTool: null,
      status: "Segment cancelled"
    };
  }
  return {
    ...state,
    document: tool.confirmedDocument,
    segmentTool: null,
    selection: selectOnly({ kind: "path", pathId: tool.pathId }),
    status: "Segment path completed"
  };
};

const cancelSegmentTool = (state: EditorState, status: string): EditorState => {
  if (!state.segmentTool) {
    return state;
  }
  return {
    ...state,
    document: state.segmentTool.startDocument,
    history: state.segmentTool.startHistory,
    segmentTool: null,
    status
  };
};

const undoSegmentStep = (state: EditorState): EditorState => {
  const tool = state.segmentTool;
  const previous = tool?.phaseUndoStack.at(-1);
  if (!tool || !previous) {
    return state;
  }
  const current = segmentSnapshot(state);
  const result = undo(state.history, state.document);
  return {
    ...state,
    document: result.document,
    history: result.history,
    selection: cloneSelection(previous.selection),
    segmentTool: {
      ...tool,
      ...previous,
      confirmedDocument: cloneDocument(result.document),
      phaseUndoStack: tool.phaseUndoStack.slice(0, -1),
      phaseRedoStack: [...tool.phaseRedoStack, current]
    },
    status: segmentStatus(previous.phase)
  };
};

const redoSegmentStep = (state: EditorState): EditorState => {
  const tool = state.segmentTool;
  const next = tool?.phaseRedoStack.at(-1);
  if (!tool || !next) {
    return state;
  }
  const current = segmentSnapshot(state);
  const result = redo(state.history, state.document);
  return {
    ...state,
    document: result.document,
    history: result.history,
    selection: cloneSelection(next.selection),
    segmentTool: {
      ...tool,
      ...next,
      confirmedDocument: cloneDocument(result.document),
      phaseUndoStack: [...tool.phaseUndoStack, current],
      phaseRedoStack: tool.phaseRedoStack.slice(0, -1)
    },
    status: segmentStatus(next.phase)
  };
};

const updateSegmentToolState = (
  state: EditorState,
  before: SegmentToolSnapshot,
  next: {
    document: BezziatorDocument;
    phase: SegmentToolPhase;
    pathId: string | null;
    activeNodeId: string | null;
    segmentStartNodeId: string | null;
    segmentEndNodeId: string | null;
    closing: boolean;
    previewPoint: Vec2 | null;
    direction: "append" | "prepend";
    selection?: SelectionState;
    status: string;
  }
): EditorState => {
  if (!state.segmentTool) {
    return state;
  }
  return {
    ...state,
    document: next.document,
    history: pushHistory(state.history, "Segment step", state.segmentTool.confirmedDocument, next.document),
    selection: next.selection ?? state.selection,
    visibility: {
      ...state.visibility,
      editablePathIds: next.pathId
        ? expandEditablePathIds(state.visibility.editablePathIds, new Set([next.pathId]))
        : state.visibility.editablePathIds
    },
    segmentTool: {
      ...state.segmentTool,
      confirmedDocument: cloneDocument(next.document),
      phase: next.phase,
      pathId: next.pathId,
      activeNodeId: next.activeNodeId,
      segmentStartNodeId: next.segmentStartNodeId,
      segmentEndNodeId: next.segmentEndNodeId,
      closing: next.closing,
      previewPoint: next.previewPoint,
      direction: next.direction,
      selection: cloneSelection(next.selection ?? state.selection),
      phaseUndoStack: [...state.segmentTool.phaseUndoStack, before],
      phaseRedoStack: []
    },
    status: next.status
  };
};

const segmentSnapshot = (state: EditorState): SegmentToolSnapshot => {
  const tool = state.segmentTool;
  if (!tool) {
    return {
      phase: "start",
      pathId: null,
      activeNodeId: null,
      segmentStartNodeId: null,
      segmentEndNodeId: null,
      closing: false,
      previewPoint: null,
      direction: "append",
      selection: emptySelection()
    };
  }
  return {
    phase: tool.phase,
    pathId: tool.pathId,
    activeNodeId: tool.activeNodeId,
    segmentStartNodeId: tool.segmentStartNodeId,
    segmentEndNodeId: tool.segmentEndNodeId,
    closing: tool.closing,
    previewPoint: tool.previewPoint,
    direction: tool.direction,
    selection: cloneSelection(state.selection)
  };
};

const selectedOpenEndpoint = (
  state: EditorState
): { pathId: string; nodeId: string; direction: "append" | "prepend" } | null => {
  const anchors = selectedRefs(selectionForEditableScope(state)).filter((ref) => ref.kind === "anchor");
  if (anchors.length !== 1) {
    return null;
  }
  const anchor = anchors[0]!;
  const path = findPath(state.document, anchor.pathId);
  if (!path || path.closed || path.nodes.length === 0) {
    return null;
  }
  const index = nodeIndex(path, anchor.nodeId);
  if (index === path.nodes.length - 1) {
    return { pathId: path.id, nodeId: anchor.nodeId, direction: "append" };
  }
  if (index === 0) {
    return { pathId: path.id, nodeId: anchor.nodeId, direction: "prepend" };
  }
  return null;
};

const findSegmentPath = (document: BezziatorDocument, pathId: string | null): BezziatorDocument["paths"][number] | null =>
  pathId ? document.paths.find((path) => path.id === pathId) ?? null : null;

const updateSegmentPath = (
  document: BezziatorDocument,
  pathId: string | null,
  update: (path: BezziatorDocument["paths"][number]) => BezziatorDocument["paths"][number]
): BezziatorDocument => ({
  ...document,
  paths: document.paths.map((path) => path.id === pathId ? update(path) : path)
});

const updateSegmentNodeHandle = (
  document: BezziatorDocument,
  pathId: string | null,
  nodeId: string,
  side: "in" | "out",
  endpoint: Vec2
): BezziatorDocument =>
  updateSegmentPath(document, pathId, (path) => ({
    ...path,
    nodes: path.nodes.map((node) => {
      if (node.id !== nodeId) {
        return node;
      }
      const handle = subtract(endpoint, node.position);
      return side === "in" ? { ...node, handleIn: handle } : { ...node, handleOut: handle };
    })
  }));

const segmentStatus = (phase: SegmentToolPhase): string => {
  if (phase === "start") {
    return "Segment: place starting endpoint";
  }
  if (phase === "node") {
    return "Segment: place segment endpoint | Enter complete | Esc cancel";
  }
  if (phase === "start-handle") {
    return "Segment: place segment start handle | Enter complete | Esc cancel";
  }
  return "Segment: place segment end handle | Enter complete | Esc cancel";
};

const segmentHandleSide = (
  direction: "append" | "prepend",
  phase: Extract<SegmentToolPhase, "start-handle" | "end-handle">
): "in" | "out" => {
  if (direction === "append") {
    return phase === "start-handle" ? "out" : "in";
  }
  return phase === "start-handle" ? "in" : "out";
};

const segmentHandleRef = (
  direction: "append" | "prepend",
  phase: Extract<SegmentToolPhase, "start-handle" | "end-handle">,
  pathId: string,
  nodeId: string
): ControlElementRef => ({
  kind: segmentHandleSide(direction, phase) === "in" ? "handle-in" : "handle-out",
  pathId,
  nodeId
});

const previewModal = (state: EditorState): EditorState => {
  if (!state.modal) {
    return state;
  }
  if (state.modal.target === "reference-image") {
    return previewReferenceImageModal(state);
  }
  const scopedSelection = selectionForEditableScope(state);
  if (state.modal.kind === "inset") {
    const amount = directionalTransformAmount(
      state.modal.startPointer,
      state.modal.currentPointer,
      state.modal.precision
    );
    return {
      ...state,
      document: applyInsetOffset(state.modal.startDocument, scopedSelection, amount, state.inset),
      status: modalStatus(state.modal.kind)
    };
  }
  const delta = {
    x: state.modal.currentPointer.x - state.modal.startPointer.x,
    y: state.modal.currentPointer.y - state.modal.startPointer.y
  };
  const precisionDelta = state.modal.precision ? { x: delta.x * PRECISION_FACTOR, y: delta.y * PRECISION_FACTOR } : delta;
  const interactionPivot = resolveTransformPivot(
    state.modal.startDocument,
    scopedSelection,
    state.pivotMode,
    state.cursor
  );
  const startVector = subtract(state.modal.startPointer, interactionPivot);
  const currentVector = subtract(state.modal.currentPointer, interactionPivot);
  const scaleFactor = modalScaleFactor(state.modal);
  const angleStart = Math.atan2(startVector.y, startVector.x);
  const angleCurrent = Math.atan2(currentVector.y, currentVector.x);
  const angleRadians = (angleCurrent - angleStart) * (state.modal.precision ? PRECISION_FACTOR : 1);
  const result = applyTransformWithWarnings(state.modal.startDocument, scopedSelection, {
    kind: state.modal.kind,
    delta: precisionDelta,
    scaleFactor,
    angleRadians,
    axis: state.modal.axis,
    pivotMode: state.pivotMode,
    cursor: state.cursor,
    proportional: state.proportional,
    preserveHandleAngle: state.modal.preserveHandleAngle,
    moveConstraint: state.modal.moveConstraint
  });
  const warningStatus = formatTransformWarnings(result.warnings);
  return {
    ...state,
    document: result.document,
    modal: {
      ...state.modal,
      warningStatus
    },
    status: warningStatus ?? moveConstraintStatus(state.modal) ?? modalStatus(state.modal.kind)
  };
};

const startSimplify = (state: EditorState, pointer: Vec2): EditorState => {
  if (state.segmentTool) {
    return { ...state, status: "Finish or cancel Segment sub-mode first" };
  }
  if (state.segmentReshape) {
    return { ...state, status: "Finish or cancel segment reshape first" };
  }
  if (state.modal || state.subdivideModal) {
    return { ...state, status: "Finish or cancel the active operation first" };
  }
  const startDocument = cloneDocument(state.document);
  const startSelection = cloneSelection(selectionForEditableScope(state));
  const tolerance = simplifyToleranceFromDrag(startDocument, startSelection, 0);
  const result = simplifySelection(startDocument, startSelection, tolerance);
  if (result.eligibleCount === 0) {
    return { ...state, status: "Select path(s) with enough nodes to simplify" };
  }
  return {
    ...state,
    document: result.document,
    selection: result.selection,
    modal: null,
    subdivideModal: null,
    simplifyModal: {
      startDocument,
      startSelection,
      startPointer: pointer,
      currentPointer: pointer,
      tolerance,
      removedNodeCount: result.removedNodeCount,
      maxDeviation: result.maxDeviation
    },
    segmentReshape: null,
    status: simplifyPreviewStatus(tolerance, result.removedNodeCount, result.maxDeviation)
  };
};

const previewSimplify = (state: EditorState): EditorState => {
  const modal = state.simplifyModal;
  if (!modal) {
    return state;
  }
  const tolerance = simplifyToleranceFromDrag(
    modal.startDocument,
    modal.startSelection,
    distance(modal.startPointer, modal.currentPointer)
  );
  const result = simplifySelection(modal.startDocument, modal.startSelection, tolerance);
  return {
    ...state,
    document: result.document,
    selection: result.selection,
    simplifyModal: {
      ...modal,
      tolerance,
      removedNodeCount: result.removedNodeCount,
      maxDeviation: result.maxDeviation
    },
    status: simplifyPreviewStatus(tolerance, result.removedNodeCount, result.maxDeviation)
  };
};

const previewSegmentReshape = (state: EditorState): EditorState => {
  const reshape = state.segmentReshape;
  if (!reshape) {
    return state;
  }
  const delta = subtract(reshape.currentPointer, reshape.startPointer);
  return {
    ...state,
    document: updateSegmentPath(reshape.startDocument, reshape.ref.pathId, (path) =>
      reshapeSegmentHandles(path, reshape.ref.startNodeId, reshape.t, delta)
    ),
    status: "Reshape segment"
  };
};

const startModal = (
  state: EditorState,
  kind: TransformKind,
  pointer: Vec2,
  target: ModalTarget = state.backgroundAdjustmentMode ? "reference-image" : "selection"
): EditorState => {
  if (target === "reference-image") {
    if (!state.document.referenceImage.dataUrl) {
      return { ...state, status: "Load a reference image first" };
    }
    if (kind === "inset") {
      return { ...state, status: "Inset is not available for background images" };
    }
    return {
      ...state,
      modal: {
        kind,
        target,
        moveTarget: "other",
        moveConstraint: "free",
        startDocument: cloneDocument(state.document),
        historyStartDocument: cloneDocument(state.document),
        historyLabel: `Reference ${transformLabel(kind)}`,
        startPointer: pointer,
        currentPointer: pointer,
        axis: null,
        preserveHandleAngle: false,
        precision: false,
        numericInput: null,
        warningStatus: null
      },
      subdivideModal: null,
      simplifyModal: null,
      segmentReshape: null,
      backgroundAdjustmentMode: true,
      status: modalStatus(kind, target)
    };
  }
  if (selectionForEditableScope(state).selected.size === 0) {
    return { ...state, status: "Nothing selected" };
  }
  return {
    ...state,
    modal: {
      kind,
      target,
      moveTarget: kind === "move" ? moveTargetForSelection(selectionForEditableScope(state)) : "other",
      moveConstraint: "free",
      startDocument: cloneDocument(state.document),
      historyStartDocument: cloneDocument(state.document),
      historyLabel: kind,
      startPointer: pointer,
      currentPointer: pointer,
      axis: null,
      preserveHandleAngle: false,
      precision: false,
      numericInput: null,
      warningStatus: null
    },
    subdivideModal: null,
    simplifyModal: null,
    segmentReshape: null,
    status: modalStatus(kind, target)
  };
};

const previewReferenceImageModal = (state: EditorState): EditorState => {
  if (!state.modal) {
    return state;
  }
  const image = state.modal.startDocument.referenceImage;
  const delta = subtract(state.modal.currentPointer, state.modal.startPointer);
  const precisionDelta = state.modal.precision ? { x: delta.x * PRECISION_FACTOR, y: delta.y * PRECISION_FACTOR } : delta;
  const axisDelta = constrainedDelta(precisionDelta, state.modal.axis);
  const pivot = image.position;
  const startVector = subtract(state.modal.startPointer, pivot);
  const currentVector = subtract(state.modal.currentPointer, pivot);
  const angleStart = Math.atan2(startVector.y, startVector.x);
  const angleCurrent = Math.atan2(currentVector.y, currentVector.x);
  const angleRadians = (angleCurrent - angleStart) * (state.modal.precision ? PRECISION_FACTOR : 1);
  const scaleFactor = modalScaleFactor(state.modal);
  const rotation = image.rotation ?? 0;
  const referenceImage = {
    ...image,
    position: state.modal.kind === "move" ? add(image.position, axisDelta) : image.position,
    scale: state.modal.kind === "scale" ? Math.max(MIN_REFERENCE_IMAGE_SCALE, image.scale * scaleFactor) : image.scale,
    rotation: state.modal.kind === "rotate" ? rotation + angleRadians : rotation
  };
  return {
    ...state,
    document: {
      ...state.modal.startDocument,
      referenceImage
    },
    status: modalStatus(state.modal.kind, "reference-image")
  };
};

const constrainedDelta = (delta: Vec2, axis: AxisConstraint): Vec2 => {
  if (axis === "x") {
    return { x: delta.x, y: 0 };
  }
  if (axis === "y") {
    return { x: 0, y: delta.y };
  }
  return delta;
};

const modalStatus = (kind: TransformKind, target: ModalTarget = "selection"): string => {
  if (target === "reference-image") {
    if (kind === "move") {
      return "Background Move: pointer | X/Y constrain | Enter confirm | Esc cancel";
    }
    if (kind === "scale") {
      return "Background Scale: pointer or type multiplier | Enter confirm | Esc cancel";
    }
    return "Background Rotate: pointer | Enter confirm | Esc cancel";
  }
  if (kind === "move") {
    return "Move: pointer | X/Y constrain | G/Shift+G contextual constraints | Enter confirm | Esc cancel";
  }
  if (kind === "scale") {
    return "Scale: pointer or type multiplier | X/Y constrain | Enter confirm | Esc cancel";
  }
  if (kind === "inset") {
    return "Inset: drag inward/outward | Enter confirm | Esc cancel";
  }
  return "Rotate: pointer | Enter confirm | Esc cancel";
};

const moveConstraintStatus = (modal: ModalState): string | null => {
  if (modal.kind !== "move" || modal.target !== "selection" || modal.moveConstraint === "free") {
    return null;
  }
  if (modal.moveConstraint === "handle-angle") {
    return "Move Handle: angle locked | G free | Shift+G lock length | Enter confirm | Esc cancel";
  }
  if (modal.moveConstraint === "handle-length") {
    return "Move Handle: length locked | Shift+G free | G lock angle | Enter confirm | Esc cancel";
  }
  if (modal.moveConstraint === "node-curve-slide") {
    return "Move Node: curve slide | G free | Shift+G normal | Enter confirm | Esc cancel";
  }
  return "Move Node: normal constrained | Shift+G free | G curve slide | Enter confirm | Esc cancel";
};

const nextMoveConstraint = (
  moveTarget: MoveTarget,
  current: MoveConstraint,
  alternate: boolean
): MoveConstraint => {
  if (moveTarget === "handle") {
    const requested = alternate ? "handle-length" : "handle-angle";
    return current === requested ? "free" : requested;
  }
  if (moveTarget === "node") {
    const requested = alternate ? "node-normal" : "node-curve-slide";
    return current === requested ? "free" : requested;
  }
  return "free";
};

const moveTargetForSelection = (selection: SelectionState): MoveTarget => {
  const refs = selectedRefs(selection);
  if (refs.length > 0 && refs.every((ref) => ref.kind === "handle-in" || ref.kind === "handle-out")) {
    return "handle";
  }
  if (refs.length > 0 && refs.every((ref) => ref.kind === "anchor")) {
    return "node";
  }
  return "other";
};

const transformLabel = (kind: TransformKind): string => {
  if (kind === "move") {
    return "Move";
  }
  if (kind === "scale") {
    return "Scale";
  }
  if (kind === "rotate") {
    return "Rotate";
  }
  return "Inset";
};

const formatTransformWarnings = (warnings: TransformWarning[]): string | null => {
  if (warnings.length === 0) {
    return null;
  }
  const parts = warnings.map((warning) => {
    const nodeLabel = warning.count === 1 ? "node" : "nodes";
    return `${warning.count} ${nodeLabel} converted from ${constraintLabel(warning.from)} to Free`;
  });
  return parts.join("; ");
};

const constraintLabel = (constraint: TransformWarning["from"]): string =>
  constraint === "smooth" ? "Smooth" : "Symmetrical";

const SCALE_PIXELS_PER_UNIT = 100;
const PRECISION_FACTOR = 0.1;
const MIN_REFERENCE_IMAGE_SCALE = 0.01;
const MIN_SUBDIVISION_COUNT = 1;
const MAX_SUBDIVISION_COUNT = 64;

export const directionalTransformAmount = (startPointer: Vec2, currentPointer: Vec2, precision = false): number => {
  const delta = subtract(currentPointer, startPointer);
  const amount = delta.x - delta.y;
  return precision ? amount * PRECISION_FACTOR : amount;
};

export const signedScaleFactor = (startPointer: Vec2, currentPointer: Vec2, precision = false): number =>
  1 + directionalTransformAmount(startPointer, currentPointer, precision) / SCALE_PIXELS_PER_UNIT;

export const parsedScaleInput = (input: string | null): number | null => {
  if (!input || input === "-" || input === "." || input === "-.") {
    return null;
  }
  if (!/^-?(?:\d+\.?\d*|\.\d+)$/.test(input)) {
    return null;
  }
  const value = Number(input);
  return Number.isFinite(value) ? value : null;
};

const modalScaleFactor = (modal: ModalState): number =>
  parsedScaleInput(modal.numericInput) ?? signedScaleFactor(modal.startPointer, modal.currentPointer, modal.precision);

const clampSubdivisionCount = (count: number): number =>
  Math.min(MAX_SUBDIVISION_COUNT, Math.max(MIN_SUBDIVISION_COUNT, count));

const subdivisionModalStatus = (count: number): string =>
  `Subdivide: ${count} new node${count === 1 ? "" : "s"} per segment | wheel adjust | click/Enter confirm | Esc cancel`;

const simplifyPreviewStatus = (tolerance: number, removedNodeCount: number, maxDeviation: number): string =>
  `Simplify: tolerance ${formatStatusNumber(tolerance)}px | removed ${removedNodeCount} | max error ${formatStatusNumber(maxDeviation)}px | click/Enter confirm | Esc cancel`;

const simplifyConfirmedStatus = (modal: SimplifyModalState): string =>
  `Simplified curves: removed ${modal.removedNodeCount} node${modal.removedNodeCount === 1 ? "" : "s"} at ${formatStatusNumber(modal.tolerance)}px tolerance`;

const formatStatusNumber = (value: number): string =>
  String(Math.round(value * 100) / 100);

const cloneSelection = (selection: SelectionState): SelectionState => ({
  selected: new Set(selection.selected),
  active: selection.active
});

const insetSelectionForState = (state: EditorState): SelectionState => {
  const scopedSelection = selectionForEditableScope(state);
  if (scopedSelection.selected.size > 0) {
    return scopedSelection;
  }
  const editablePaths = state.document.paths.filter((path) =>
    !state.visibility.hiddenPathIds.has(path.id) &&
    (state.visibility.editablePathIds === null || state.visibility.editablePathIds.has(path.id))
  );
  return editablePaths.length === 1 ? selectOnly({ kind: "path", pathId: editablePaths[0]!.id }) : scopedSelection;
};

const selectedPathIds = (selection: SelectionState): Set<string> =>
  new Set(selectedRefs(selection).map((ref) => ref.pathId));

const expandEditablePathIds = (editablePathIds: Set<string> | null, pathIds: Set<string>): Set<string> | null => {
  if (editablePathIds === null) {
    return null;
  }
  return new Set([...editablePathIds, ...pathIds]);
};

const emptyVisibility = (): VisibilityState => ({
  hiddenPathIds: new Set<string>(),
  hiddenControlRefs: new Set<string>(),
  editablePathIds: null
});

const reconcileVisibility = (document: BezziatorDocument, visibility: VisibilityState): VisibilityState => {
  const pathIds = new Set(document.paths.map((path) => path.id));
  return {
    hiddenPathIds: new Set([...visibility.hiddenPathIds].filter((pathId) => pathIds.has(pathId))),
    hiddenControlRefs: new Set([...visibility.hiddenControlRefs].filter((key) => {
      const ref = parseRefKey(key);
      return ref ? pathIds.has(ref.pathId) : false;
    })),
    editablePathIds: visibility.editablePathIds
      ? new Set([...visibility.editablePathIds].filter((pathId) => pathIds.has(pathId)))
      : null
  };
};

const toggleSelectionFrame = (state: EditorState, screenSize: Vec2): EditorState => {
  if (state.previousFocusViewport) {
    return {
      ...state,
      viewport: state.previousFocusViewport,
      previousFocusViewport: null,
      status: "Restored viewport"
    };
  }
  const points = selectedBoundsPoints(state.document, state.selection);
  if (points.length === 0) {
    return { ...state, status: "Nothing selected" };
  }
  return {
    ...state,
    viewport: viewportForBounds(points, screenSize),
    previousFocusViewport: state.viewport,
    status: "Framed selection"
  };
};

const viewportForBounds = (points: Vec2[], screenSize: Vec2): ViewportState => {
  const xs = points.map((point) => point.x);
  const ys = points.map((point) => point.y);
  const minX = Math.min(...xs);
  const maxX = Math.max(...xs);
  const minY = Math.min(...ys);
  const maxY = Math.max(...ys);
  const width = Math.max(1, maxX - minX);
  const height = Math.max(1, maxY - minY);
  const padding = Math.min(80, Math.max(24, Math.min(screenSize.x, screenSize.y) * 0.12));
  const availableWidth = Math.max(1, screenSize.x - padding * 2);
  const availableHeight = Math.max(1, screenSize.y - padding * 2);
  const zoom = Math.max(0.1, Math.min(8, Math.min(availableWidth / width, availableHeight / height)));
  const center = vec((minX + maxX) / 2, (minY + maxY) / 2);
  return {
    zoom,
    pan: vec(screenSize.x / 2 - center.x * zoom, screenSize.y / 2 - center.y * zoom)
  };
};

const editScopePathIds = (state: EditorState): Set<string> => {
  if (state.mode === "object") {
    return selectedObjectPathIds(state);
  }
  return new Set(
    state.document.paths
      .filter((path) => !state.visibility.hiddenPathIds.has(path.id))
      .map((path) => path.id)
  );
};

const selectedObjectPathIds = (state: EditorState): Set<string> =>
  new Set(
    selectedRefs(state.selection)
      .filter((ref) => ref.kind === "path" && !state.visibility.hiddenPathIds.has(ref.pathId))
      .map((ref) => ref.pathId)
  );

const toggleFocusSelection = (state: EditorState): EditorState => {
  if (state.visibility.hiddenPathIds.size > 0 || state.visibility.hiddenControlRefs.size > 0) {
    return {
      ...state,
      selection: filterSelectionForVisibility(state.selection, state.document, state.mode, emptyVisibility()),
      visibility: { ...emptyVisibility(), editablePathIds: state.visibility.editablePathIds },
      status: "Revealed hidden"
    };
  }
  if (state.selection.selected.size === 0) {
    return { ...state, status: "Nothing selected" };
  }
  if (state.mode === "object") {
    const selectedPathIds = new Set(
      selectedRefs(state.selection)
        .filter((ref) => ref.kind === "path")
        .map((ref) => ref.pathId)
    );
    if (selectedPathIds.size === 0) {
      return { ...state, status: "Select paths to isolate" };
    }
    return {
      ...state,
      visibility: {
        ...state.visibility,
        hiddenPathIds: new Set(state.document.paths.filter((path) => !selectedPathIds.has(path.id)).map((path) => path.id))
      },
      status: "Isolated selection"
    };
  }
  const visibleRefs = editVisibilityRefs(state);
  if (visibleRefs.size === 0) {
    return { ...state, status: "Select nodes to isolate" };
  }
  const hiddenControlRefs = new Set(editUniverseRefs(state).filter((key) => !visibleRefs.has(key)));
  return {
    ...state,
    visibility: { ...state.visibility, hiddenControlRefs },
    status: "Isolated selection"
  };
};

const hideSelection = (state: EditorState): EditorState => {
  if (state.selection.selected.size === 0) {
    return { ...state, status: "Nothing selected" };
  }
  if (state.mode === "object") {
    const hiddenPathIds = new Set(state.visibility.hiddenPathIds);
    selectedRefs(state.selection)
      .filter((ref) => ref.kind === "path")
      .forEach((ref) => hiddenPathIds.add(ref.pathId));
    const visibility = { ...state.visibility, hiddenPathIds };
    return {
      ...state,
      selection: filterSelectionForVisibility(state.selection, state.document, state.mode, visibility),
      visibility,
      status: "Hid selection"
    };
  }
  const hiddenControlRefs = new Set(state.visibility.hiddenControlRefs);
  editVisibilityRefs(state).forEach((key) => hiddenControlRefs.add(key));
  const visibility = { ...state.visibility, hiddenControlRefs };
  return {
    ...state,
    selection: filterSelectionForVisibility(state.selection, state.document, state.mode, visibility),
    visibility,
    status: "Hid selection"
  };
};

const editVisibilityRefs = (state: EditorState): Set<string> => {
  const refs = new Set<string>();
  selectedRefs(state.selection).forEach((ref) => {
    if (!pathEditableInState(state, ref.pathId)) {
      return;
    }
    if (ref.kind === "anchor") {
      refs.add(refKey(ref));
      refs.add(refKey({ kind: "handle-in", pathId: ref.pathId, nodeId: ref.nodeId }));
      refs.add(refKey({ kind: "handle-out", pathId: ref.pathId, nodeId: ref.nodeId }));
      return;
    }
    refs.add(refKey(ref));
  });
  return refs;
};

const editUniverseRefs = (state: EditorState): string[] =>
  state.document.paths
    .filter((path) => pathEditableInState(state, path.id))
    .flatMap((path) =>
      path.nodes.flatMap((node, index) => {
        const refs = [
          refKey({ kind: "anchor", pathId: path.id, nodeId: node.id }),
          refKey({ kind: "handle-in", pathId: path.id, nodeId: node.id }),
          refKey({ kind: "handle-out", pathId: path.id, nodeId: node.id })
        ];
        if (path.closed || index < path.nodes.length - 1) {
          refs.push(refKey({ kind: "segment", pathId: path.id, startNodeId: node.id }));
        }
        return refs;
      })
    );

const pathEditableInState = (state: EditorState, pathId: string): boolean =>
  !state.visibility.hiddenPathIds.has(pathId) &&
  (state.visibility.editablePathIds === null || state.visibility.editablePathIds.has(pathId));

const segmentEditable = (state: EditorState, ref: Extract<ControlElementRef, { kind: "segment" }>): boolean => {
  if (!pathEditableInState(state, ref.pathId) || state.visibility.hiddenControlRefs.has(refKey(ref))) {
    return false;
  }
  const path = state.document.paths.find((candidate): candidate is EditablePath => candidate.id === ref.pathId);
  if (!path) {
    return false;
  }
  const startIndex = path.nodes.findIndex((node) => node.id === ref.startNodeId);
  return startIndex >= 0 && (startIndex < path.nodes.length - 1 || path.closed);
};

export const selectionForEditableScope = (state: EditorState): SelectionState =>
  filterSelectionForVisibility(state.selection, state.document, state.mode, state.visibility);

const filterSelectionForVisibility = (
  selection: SelectionState,
  document: BezziatorDocument,
  mode: EditorMode,
  visibility: VisibilityState
): SelectionState => {
  const selected = new Set<string>();
  const refs = selectedRefs(selection).filter((ref) => {
    if (visibility.hiddenPathIds.has(ref.pathId)) {
      return false;
    }
    if (mode === "edit") {
      if (visibility.editablePathIds !== null && !visibility.editablePathIds.has(ref.pathId)) {
        return false;
      }
      if (visibility.hiddenControlRefs.has(refKey(ref))) {
        return false;
      }
    }
    return document.paths.some((path) => path.id === ref.pathId);
  });
  refs.forEach((ref) => selected.add(refKey(ref)));
  const active = selection.active && selected.has(refKey(selection.active)) ? selection.active : refs.at(-1) ?? null;
  return { selected, active };
};
