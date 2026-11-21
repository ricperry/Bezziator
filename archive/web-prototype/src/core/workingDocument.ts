import { cloneDocument, normalizeDocument } from "./document";
import { cloneHistory, normalizeHistory, type HistoryEntry, type HistoryState } from "./history";
import type { BezziatorDocument } from "./types";

export const WORKING_DOCUMENT_FORMAT = "bezziator-working-document";
export const WORKING_DOCUMENT_VERSION = 1;

export type WorkingDocumentFile = {
  format: typeof WORKING_DOCUMENT_FORMAT;
  version: typeof WORKING_DOCUMENT_VERSION;
  document: BezziatorDocument;
  history: HistoryState;
};

export type WorkingDocumentState = {
  document: BezziatorDocument;
  history: HistoryState;
};

export const serializeWorkingDocument = (
  document: BezziatorDocument,
  history: HistoryState
): string =>
  JSON.stringify(
    {
      format: WORKING_DOCUMENT_FORMAT,
      version: WORKING_DOCUMENT_VERSION,
      document: cloneDocument(normalizeDocument(document)),
      history: cloneHistory(normalizeHistory(history))
    } satisfies WorkingDocumentFile,
    null,
    2
  );

export const deserializeWorkingDocument = (source: string): WorkingDocumentState => {
  let parsed: unknown;
  try {
    parsed = JSON.parse(source);
  } catch {
    throw new Error("Bezziator document is not valid JSON");
  }

  if (!isRecord(parsed)) {
    throw new Error("Bezziator document must be a JSON object");
  }
  if (parsed.format !== WORKING_DOCUMENT_FORMAT) {
    throw new Error("File is not a Bezziator working document");
  }
  if (parsed.version !== WORKING_DOCUMENT_VERSION) {
    throw new Error(`Unsupported Bezziator document version: ${String(parsed.version)}`);
  }

  return {
    document: coerceDocument(parsed.document),
    history: coerceHistory(parsed.history)
  };
};

const coerceDocument = (value: unknown): BezziatorDocument => {
  if (!isRecord(value)) {
    throw new Error("Bezziator document is missing document data");
  }
  if (!Array.isArray(value.paths)) {
    throw new Error("Bezziator document paths must be an array");
  }
  if (!isRecord(value.page)) {
    throw new Error("Bezziator document page data is missing");
  }
  return cloneDocument(normalizeDocument(value as BezziatorDocument));
};

const coerceHistory = (value: unknown): HistoryState => {
  if (!isRecord(value)) {
    throw new Error("Bezziator document is missing history data");
  }
  if (!Array.isArray(value.undoStack) || !Array.isArray(value.redoStack)) {
    throw new Error("Bezziator document history stacks must be arrays");
  }
  return normalizeHistory({
    undoStack: value.undoStack.map(coerceHistoryEntry),
    redoStack: value.redoStack.map(coerceHistoryEntry)
  });
};

const coerceHistoryEntry = (value: unknown): HistoryEntry => {
  if (!isRecord(value)) {
    throw new Error("Bezziator history entries must be objects");
  }
  return {
    label: typeof value.label === "string" ? value.label : "Change",
    before: coerceDocument(value.before),
    after: coerceDocument(value.after)
  };
};

const isRecord = (value: unknown): value is Record<string, unknown> =>
  typeof value === "object" && value !== null && !Array.isArray(value);
