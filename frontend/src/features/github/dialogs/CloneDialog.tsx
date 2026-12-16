import { useQuery } from "@tanstack/react-query";
import { useNavigate } from "@tanstack/react-router";
import { Lock } from "lucide-react";
import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";

import { ipc } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import {
  Badge,
  Button,
  cn,
  Dialog,
  Field,
  Input,
  SearchInput,
  SegmentedControl,
  toast,
  useErrorMessage,
} from "@/shared/ui";

import { useGitHubMutation, useGitHubStatus } from "../hooks";
import { FolderField } from "./FolderField";

/** The folder name of a clone URL ("…/app.git" → "app"). */
export function nameFromURL(url: string): string {
  const last = url.trim().replace(/\/+$/, "").split(/[/:]/).pop() ?? "";
  return last.replace(/\.git$/i, "");
}

/** Clones a repository of the account, or any URL, into a chosen folder. */
export function CloneDialog({
  open,
  onOpenChange,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const errorMessage = useErrorMessage();
  const status = useGitHubStatus();
  const connected = status.data?.account?.status === "connected";
  const [tab, setTab] = useState<"account" | "url">(connected ? "account" : "url");
  const [search, setSearch] = useState("");
  const [url, setUrl] = useState("");
  const [name, setName] = useState("");
  const [parent, setParent] = useState("");
  const repos = useQuery({
    queryKey: queryKeys.github.userRepositories(),
    queryFn: () => ipc.github.userRepositories(false),
    enabled: open && connected && tab === "account",
  });
  const list = useMemo(
    () =>
      (repos.data ?? [])
        .filter((r) => r.fullName.toLowerCase().includes(search.trim().toLowerCase()))
        .slice(0, 200),
    [repos.data, search],
  );
  const clone = useGitHubMutation(() => ipc.github.clone(url, parent, name), {
    onSuccess: (projectId) => {
      toast.success(t("github:dialogs.cloned", { name }));
      onOpenChange(false);
      void navigate({ to: "/projects/$projectId", params: { projectId } });
    },
    onError: () => true,
  });
  return (
    <Dialog
      open={open}
      onOpenChange={onOpenChange}
      size="md"
      title={t("github:dialogs.cloneTitle")}
      footer={
        <Button
          variant="primary"
          disabled={url === "" || name === "" || parent === ""}
          loading={clone.isPending}
          onClick={() => {
            clone.mutate();
          }}
        >
          {t("github:dialogs.clone")}
        </Button>
      }
    >
      <div className="flex flex-col gap-3">
        <SegmentedControl
          label={t("github:dialogs.source")}
          value={tab}
          onValueChange={setTab}
          options={[
            { value: "account", label: t("github:dialogs.fromAccount") },
            { value: "url", label: t("github:dialogs.fromURL") },
          ]}
        />
        {tab === "account" ? (
          connected ? (
            <div className="flex flex-col gap-2">
              <SearchInput
                value={search}
                onValueChange={setSearch}
                placeholder={t("github:dialogs.searchRepos")}
                aria-label={t("github:dialogs.searchRepos")}
              />
              <ul
                role="listbox"
                aria-label={t("github:dialogs.yourRepos")}
                className="border-border max-h-56 overflow-auto rounded-md border"
              >
                {list.map((r) => (
                  <li key={r.fullName}>
                    <button
                      type="button"
                      role="option"
                      aria-selected={url === r.cloneUrl}
                      onClick={() => {
                        setUrl(r.cloneUrl);
                        setName(nameFromURL(r.cloneUrl));
                      }}
                      className={cn(
                        "hover:bg-surface-hover flex w-full items-center gap-2 px-2 py-1.5 text-left text-sm",
                        url === r.cloneUrl && "bg-accent/15",
                      )}
                    >
                      <span className="min-w-0 flex-1 truncate">{r.fullName}</span>
                      {r.private && (
                        <Lock
                          aria-label={t("github:visibility.private")}
                          className="text-muted size-3.5"
                        />
                      )}
                      {r.fork && <Badge>{t("github:table.fork")}</Badge>}
                    </button>
                  </li>
                ))}
                {repos.isSuccess && list.length === 0 && (
                  <li className="text-faint p-3 text-sm">{t("github:dialogs.noRepo")}</li>
                )}
              </ul>
            </div>
          ) : (
            <p className="text-muted text-sm">{t("github:dialogs.connectToList")}</p>
          )
        ) : (
          <Field label={t("github:dialogs.url")} description={t("github:dialogs.urlHelp")}>
            {(props) => (
              <Input
                {...props}
                value={url}
                placeholder={t("github:dialogs.urlPlaceholder")}
                onChange={(event) => {
                  setUrl(event.target.value.trim());
                  setName(nameFromURL(event.target.value));
                }}
              />
            )}
          </Field>
        )}
        <FolderField label={t("github:dialogs.parent")} value={parent} onChange={setParent} />
        <Field label={t("github:dialogs.folderName")}>
          {(props) => (
            <Input
              {...props}
              value={name}
              maxLength={255}
              onChange={(event) => {
                setName(event.target.value);
              }}
            />
          )}
        </Field>
        {clone.error && (
          <p role="alert" className="text-danger text-sm">
            {errorMessage(clone.error)}
          </p>
        )}
      </div>
    </Dialog>
  );
}
