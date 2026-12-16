import { create } from "zustand";
import { persist } from "zustand/middleware";

/** The commit message being written, per project. */
export interface CommitDraft {
  title: string;
  body: string;
}

interface DraftsState {
  drafts: Record<string, CommitDraft>;
  setDraft: (projectId: string, draft: CommitDraft) => void;
  clearDraft: (projectId: string) => void;
}

/** Commit drafts survive a restart (localStorage, "nexora.git.drafts"). */
export const useCommitDrafts = create<DraftsState>()(
  persist(
    (set) => ({
      drafts: {},
      setDraft: (projectId, draft) => {
        set((s) => ({ drafts: { ...s.drafts, [projectId]: draft } }));
      },
      clearDraft: (projectId) => {
        set((s) => {
          const drafts = { ...s.drafts };
          Reflect.deleteProperty(drafts, projectId);
          return { drafts };
        });
      },
    }),
    { name: "nexora.git.drafts" },
  ),
);

/** Forgets every draft (tests). */
export function resetCommitDrafts(): void {
  useCommitDrafts.setState({ drafts: {} });
}

/** Builds the message given to git: title, blank line, body. */
export function commitMessage(draft: CommitDraft): string {
  const title = draft.title.trim();
  const body = draft.body.trim();
  return body === "" ? title : `${title}\n\n${body}`;
}
