export type Vec2 = {
  x: number;
  y: number;
};

export type HandleBehavior = "free" | "vector" | "auto";

export type HandlePairConstraint = "independent" | "smooth" | "symmetrical";

export type PathNode = {
  id: string;
  position: Vec2;
  handleIn: Vec2;
  handleOut: Vec2;
  handleInBehavior: HandleBehavior;
  handleOutBehavior: HandleBehavior;
  pairConstraint: HandlePairConstraint;
};

export type EditablePath = {
  id: string;
  nodes: PathNode[];
  closed: boolean;
  fill: string;
  stroke: string;
  strokeWidth: number;
};

export type ReferenceImageState = {
  dataUrl: string | null;
  visible: boolean;
  locked: boolean;
  opacity: number;
  position: Vec2;
  scale: number;
  rotation: number;
};

export type BezziatorDocument = {
  paths: EditablePath[];
  page: {
    width: number;
    height: number;
  };
  referenceImage: ReferenceImageState;
};

export type ControlElementRef =
  | { kind: "path"; pathId: string }
  | { kind: "segment"; pathId: string; startNodeId: string }
  | { kind: "anchor"; pathId: string; nodeId: string }
  | { kind: "handle-in"; pathId: string; nodeId: string }
  | { kind: "handle-out"; pathId: string; nodeId: string };

export type SelectionState = {
  selected: Set<string>;
  active: ControlElementRef | null;
};

export type EditorMode = "object" | "edit";

export type PivotMode =
  | "selection-median"
  | "bounding-box-center"
  | "active-element"
  | "individual-origins"
  | "page-center"
  | "2d-cursor";

export type TransformKind = "move" | "scale" | "rotate" | "inset";

export type AxisConstraint = "x" | "y" | null;

export type ProportionalFalloff = "smooth" | "linear" | "constant";

export type ProportionalSettings = {
  enabled: boolean;
  radius: number;
  falloff: ProportionalFalloff;
  connectedOnly: boolean;
};
