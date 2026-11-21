import { parseRefKey } from "../core/refs";
import { controlPointForRef, selectedControlPoints } from "../core/selection";
import { resolveTransformPivot } from "../core/transforms";
import type { ControlElementRef, TransformKind, Vec2 } from "../core/types";
import { angleOf, distance, subtract } from "../core/vec";
import type { EditorState } from "../editor/state";
import { parsedScaleInput } from "../editor/state";

type Props = {
  state: EditorState;
  placingCursor: boolean;
};

export const HintsOverlay = ({ state, placingCursor }: Props) => {
  const selectedRefs = [...state.selection.selected].flatMap((key) => {
    const ref = parseRefKey(key);
    return ref ? [ref] : [];
  });
  const counts = selectedRefs.reduce(
    (acc, ref) => {
      acc[ref.kind] += 1;
      return acc;
    },
    {
      path: 0,
      segment: 0,
      anchor: 0,
      "handle-in": 0,
      "handle-out": 0
    } satisfies Record<ControlElementRef["kind"], number>
  );
  const activePoint = state.selection.active ? controlPointForRef(state.document, state.selection.active) : null;
  const points = selectedControlPoints(state.document, state.selection);
  const pivot = state.modal?.target === "reference-image"
    ? state.document.referenceImage.position
    : resolveTransformPivot(state.document, state.selection, state.pivotMode, state.cursor);
  const modalValues = state.modal ? modalHints(state, pivot) : operationHints(state);

  return (
    <aside className="bz-hints" aria-label="Editor hints">
      <div className="bz-hints-title">Hints</div>
      <Hint label="Mode" value={state.backgroundAdjustmentMode ? "Background" : state.mode === "edit" ? "Edit" : "Object"} />
      <Hint label="Tool" value={toolLabel(state, placingCursor)} />
      <Hint label="Operation" value={operationLabel(state)} />
      {modalValues.map((hint) => (
        <Hint key={hint.label} label={hint.label} value={hint.value} />
      ))}
      <Hint label="Pivot" value={state.modal?.target === "reference-image" ? "Image Center" : pivotLabel(state.pivotMode)} />
      <Hint label="Pivot Point" value={formatPoint(pivot)} />
      <Hint label="2D Cursor" value={formatPoint(state.cursor)} />
      <Hint label="Selected" value={`${state.selection.selected.size}`} />
      <Hint label="Refs" value={formatCounts(counts)} />
      <Hint label="Bounds" value={formatBounds(points)} />
      <Hint label="Active" value={state.selection.active ? refLabel(state.selection.active) : "None"} />
      <Hint label="Active Point" value={activePoint ? formatPoint(activePoint) : "None"} />
      <Hint label="Zoom" value={`${Math.round(state.viewport.zoom * 100)}%`} />
      <Hint label="Status" value={state.status} />
    </aside>
  );
};

const operationHints = (state: EditorState): Array<{ label: string; value: string }> => {
  if (state.subdivideModal) {
    return [{ label: "Cuts", value: `${state.subdivideModal.count}` }];
  }
  if (state.simplifyModal) {
    return [
      { label: "Tolerance", value: `${formatNumber(state.simplifyModal.tolerance)} px` },
      { label: "Removed", value: `${state.simplifyModal.removedNodeCount}` },
      { label: "Max Error", value: `${formatNumber(state.simplifyModal.maxDeviation)} px` }
    ];
  }
  return [];
};

const Hint = ({ label, value }: { label: string; value: string }) => (
  <div className="bz-hint-row">
    <span>{label}</span>
    <strong>{value}</strong>
  </div>
);

const modalHints = (state: EditorState, pivot: Vec2): Array<{ label: string; value: string }> => {
  if (!state.modal) {
    return [];
  }
  const delta = subtract(state.modal.currentPointer, state.modal.startPointer);
  const startVector = subtract(state.modal.startPointer, pivot);
  const currentVector = subtract(state.modal.currentPointer, pivot);
  const angle = angleOf(currentVector) - angleOf(startVector);
  const values = [
    { label: "Delta", value: formatPoint(delta) },
    { label: "Distance", value: formatNumber(distance(state.modal.currentPointer, state.modal.startPointer)) },
    ...(state.modal.kind === "scale" ? [{ label: "Multiplier", value: scaleMultiplierLabel(state.modal.numericInput) }] : []),
    { label: "Angle", value: `${formatNumber((angle * 180) / Math.PI)} deg` }
  ];
  if (state.modal.target === "reference-image") {
    return values;
  }
  return [
    ...values,
    { label: "Axis", value: state.modal.axis?.toUpperCase() ?? "Free" },
    ...(state.modal.kind === "move" ? [{ label: "Move Constraint", value: moveConstraintLabel(state.modal.moveConstraint) }] : []),
    { label: "Handle Angle", value: state.modal.preserveHandleAngle ? "Locked" : "Free" }
  ];
};

const moveConstraintLabel = (constraint: NonNullable<EditorState["modal"]>["moveConstraint"]): string => {
  if (constraint === "handle-angle") {
    return "Handle angle";
  }
  if (constraint === "handle-length") {
    return "Handle length";
  }
  if (constraint === "node-curve-slide") {
    return "Curve slide";
  }
  if (constraint === "node-normal") {
    return "Node normal";
  }
  return "Free";
};

const scaleMultiplierLabel = (input: string | null): string => {
  const parsed = parsedScaleInput(input);
  if (parsed !== null) {
    return formatNumber(parsed);
  }
  return input && input.length > 0 ? input : "Mouse";
};

const formatCounts = (counts: Record<ControlElementRef["kind"], number>): string => {
  const parts = [
    counts.path ? `${counts.path} path` : "",
    counts.segment ? `${counts.segment} seg` : "",
    counts.anchor ? `${counts.anchor} node` : "",
    counts["handle-in"] + counts["handle-out"] ? `${counts["handle-in"] + counts["handle-out"]} handle` : ""
  ].filter(Boolean);
  return parts.length > 0 ? parts.join(", ") : "None";
};

const formatBounds = (points: Vec2[]): string => {
  if (points.length === 0) {
    return "None";
  }
  const xs = points.map((point) => point.x);
  const ys = points.map((point) => point.y);
  return `${formatNumber(Math.min(...xs))}, ${formatNumber(Math.min(...ys))} to ${formatNumber(Math.max(...xs))}, ${formatNumber(Math.max(...ys))}`;
};

const formatPoint = (point: Vec2): string => `${formatNumber(point.x)}, ${formatNumber(point.y)}`;

const formatNumber = (value: number): string => String(Math.round(value * 100) / 100);

const transformOperationLabel = (operation: TransformKind): string => {
  if (operation === "move") {
    return "Move";
  }
  if (operation === "scale") {
    return "Scale";
  }
  if (operation === "inset") {
    return "Inset";
  }
  return "Rotate";
};

const operationLabel = (state: EditorState): string => {
  if (state.modal) {
    return state.modal.target === "reference-image"
      ? `Background ${transformOperationLabel(state.modal.kind)}`
      : transformOperationLabel(state.modal.kind);
  }
  if (state.subdivideModal) {
    return "Subdivide";
  }
  if (state.simplifyModal) {
    return "Simplify";
  }
  if (state.backgroundAdjustmentMode) {
    return "Background Adjust";
  }
  if (state.segmentTool) {
    return segmentOperationLabel(state.segmentTool.phase);
  }
  return "None";
};

const toolLabel = (state: EditorState, placingCursor: boolean): string => {
  if (state.segmentTool) {
    return "Segment";
  }
  if (state.backgroundAdjustmentMode) {
    return "Adjust Background";
  }
  return placingCursor ? "Place 2D Cursor" : "Select";
};

const segmentOperationLabel = (phase: NonNullable<EditorState["segmentTool"]>["phase"]): string => {
  if (phase === "start") {
    return "Place Start Endpoint";
  }
  if (phase === "node") {
    return "Place Segment Endpoint";
  }
  if (phase === "start-handle") {
    return "Place Start Handle";
  }
  return "Place End Handle";
};

const pivotLabel = (pivot: EditorState["pivotMode"]): string => {
  if (pivot === "selection-median") {
    return "Median";
  }
  if (pivot === "bounding-box-center") {
    return "Bounds";
  }
  if (pivot === "active-element") {
    return "Active";
  }
  if (pivot === "individual-origins") {
    return "Individual";
  }
  if (pivot === "page-center") {
    return "Page Center";
  }
  return "2D Cursor";
};

const refLabel = (ref: ControlElementRef): string => {
  if (ref.kind === "path") {
    return `Path ${ref.pathId}`;
  }
  if (ref.kind === "segment") {
    return `Segment ${ref.startNodeId}`;
  }
  if (ref.kind === "anchor") {
    return `Node ${ref.nodeId}`;
  }
  return `${ref.kind === "handle-in" ? "In" : "Out"} handle ${ref.nodeId}`;
};
