import { useConnectDialog } from "./auth/ConnectDialog";
import { useExternalLink } from "./ExternalLink";
import { useGitHubPage } from "./page/GitHubPage";

/** Back to the defaults: dialogs closed, page on the repositories (tests). */
export function resetGitHubStores(): void {
  useConnectDialog.setState({ open: false, extraScopes: [] });
  useExternalLink.setState({ url: null });
  useGitHubPage.setState({ tab: "repositories", projectId: null });
}
