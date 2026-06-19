import { deserializeWorkingDocument, serializeWorkingDocument, type WorkingDocumentState } from "../core/workingDocument";
import type { EditorState } from "./state";

export const WORKING_DOCUMENT_FILE_EXTENSION = ".bezvg";
export const LEGACY_WORKING_DOCUMENT_FILE_EXTENSION = ".bezziator";
export const WORKING_DOCUMENT_ACCEPT_EXTENSIONS = [
  WORKING_DOCUMENT_FILE_EXTENSION,
  LEGACY_WORKING_DOCUMENT_FILE_EXTENSION
].join(",");
export const WORKING_DOCUMENT_FILE_NAME = `bezziator${WORKING_DOCUMENT_FILE_EXTENSION}`;

export const downloadWorkingDocumentFile = (state: Pick<EditorState, "document" | "history">): void => {
  const blob = new Blob([serializeWorkingDocument(state.document, state.history)], { type: "application/json" });
  const url = URL.createObjectURL(blob);
  const link = window.document.createElement("a");
  link.href = url;
  link.download = WORKING_DOCUMENT_FILE_NAME;
  link.click();
  URL.revokeObjectURL(url);
};

export const readWorkingDocumentFile = async (file: File): Promise<WorkingDocumentState> =>
  deserializeWorkingDocument(await file.text());
