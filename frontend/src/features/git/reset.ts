import { useBranchPicker } from "./branches/BranchPicker";
import { useDiffPrefs } from "./diff/ChangeDiff";
import { resetCommitDrafts } from "./drafts";

/** Back to the defaults: drafts, diff display, branch picker (tests). */
export function resetGitStores(): void {
  resetCommitDrafts();
  useDiffPrefs.setState({ mode: "unified", ignoreWhitespace: false });
  useBranchPicker.setState({ projectId: null, open: false });
}
