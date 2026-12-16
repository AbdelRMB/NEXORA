import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { FolderOpen, Plus, Trash2 } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { type Exclusion, ipc, type UserRuleKind } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import {
  Badge,
  Button,
  ConfirmDialog,
  Field,
  IconButton,
  Input,
  Select,
  Switch,
  toast,
  useAppErrorHandler,
  useErrorMessage,
} from "@/shared/ui";

const KIND_LABELS: Record<string, string> = {
  path: "discovery:exclusions.kinds.path",
  name: "discovery:exclusions.kinds.name",
  glob: "discovery:exclusions.kinds.glob",
  suffix: "discovery:exclusions.kinds.suffix",
  buildOutput: "discovery:exclusions.kinds.buildOutput",
};

export function useExclusions() {
  return useQuery({
    queryKey: queryKeys.discovery.exclusions(),
    queryFn: ipc.discovery.exclusions,
  });
}

function useInvalidate() {
  const queryClient = useQueryClient();
  return () => queryClient.invalidateQueries({ queryKey: queryKeys.discovery.exclusions() });
}

/** Form that adds an exclusion of the user. */
function AddExclusion() {
  const { t } = useTranslation();
  const invalidate = useInvalidate();
  const errorMessage = useErrorMessage();
  const [kind, setKind] = useState<UserRuleKind>("name");
  const [pattern, setPattern] = useState("");
  const [scope, setScope] = useState("");
  const add = useMutation({
    mutationFn: () => ipc.discovery.addExclusion(kind, pattern, scope),
    onSuccess: () => {
      setPattern("");
      setScope("");
      toast.success(t("discovery:exclusions.added"));
    },
    onSettled: invalidate,
  });
  const chooseScope = async () => {
    const folder = await ipc.dialogs.chooseFolder(t("discovery:exclusions.scopeDialog"));
    if (folder) setScope(folder);
  };
  const choosePath = async () => {
    const folder = await ipc.dialogs.chooseFolder(t("discovery:exclusions.pathDialog"));
    if (folder) setPattern(folder);
  };
  return (
    <form
      className="flex flex-col gap-2"
      onSubmit={(event) => {
        event.preventDefault();
        if (pattern.trim() !== "") add.mutate();
      }}
    >
      <div className="flex items-end gap-2">
        <Field label={t("discovery:exclusions.kind")}>
          {({ id }) => (
            <Select
              id={id}
              label={t("discovery:exclusions.kind")}
              value={kind}
              onValueChange={(v) => {
                setKind(v);
              }}
              options={(["name", "glob", "path"] as const).map((k) => ({
                value: k,
                label: t(KIND_LABELS[k] ?? ""),
              }))}
              className="w-40"
            />
          )}
        </Field>
        <Field
          label={t("discovery:exclusions.pattern")}
          className="min-w-0 flex-1"
          {...(add.error ? { error: errorMessage(add.error) } : {})}
        >
          {(props) => (
            <Input
              {...props}
              value={pattern}
              spellCheck={false}
              placeholder={t(`discovery:exclusions.placeholders.${kind}`)}
              onChange={(event) => {
                setPattern(event.target.value);
              }}
              className="font-mono text-xs"
            />
          )}
        </Field>
        {kind === "path" && (
          <IconButton
            icon={FolderOpen}
            label={t("discovery:exclusions.pathDialog")}
            onClick={() => void choosePath()}
          />
        )}
        <Button type="submit" icon={Plus} disabled={pattern.trim() === "" || add.isPending}>
          {t("discovery:exclusions.add")}
        </Button>
      </div>
      {kind !== "path" && (
        <div className="text-muted flex items-center gap-2 text-xs">
          <span>
            {scope === ""
              ? t("discovery:exclusions.everywhere")
              : t("discovery:exclusions.onlyIn", { path: scope })}
          </span>
          <Button size="xs" variant="ghost" onClick={() => void chooseScope()}>
            {t("discovery:exclusions.limit")}
          </Button>
          {scope !== "" && (
            <Button
              size="xs"
              variant="ghost"
              onClick={() => {
                setScope("");
              }}
            >
              {t("discovery:exclusions.everywhereAction")}
            </Button>
          )}
        </div>
      )}
    </form>
  );
}

/** Tells whether a folder would be skipped, and by which rule. */
function TestPath() {
  const { t } = useTranslation();
  const errorMessage = useErrorMessage();
  const [path, setPath] = useState("");
  const test = useMutation({ mutationFn: () => ipc.discovery.testExclusion(path) });
  const result = test.data;
  return (
    <form
      className="flex flex-col gap-1"
      onSubmit={(event) => {
        event.preventDefault();
        if (path.trim() !== "") test.mutate();
      }}
    >
      <div className="flex items-end gap-2">
        <Field label={t("discovery:exclusions.test")} className="min-w-0 flex-1">
          {(props) => (
            <Input
              {...props}
              value={path}
              spellCheck={false}
              placeholder={t("discovery:exclusions.testPlaceholder")}
              onChange={(event) => {
                setPath(event.target.value);
                test.reset();
              }}
              className="font-mono text-xs"
            />
          )}
        </Field>
        <Button type="submit" variant="secondary" disabled={path.trim() === ""}>
          {t("discovery:exclusions.testAction")}
        </Button>
      </div>
      <p role="status" className="text-xs">
        {test.error
          ? errorMessage(test.error)
          : result &&
            (result.excluded && result.rule
              ? t("discovery:exclusions.excludedBy", {
                  kind: t(KIND_LABELS[result.rule.kind] ?? ""),
                  pattern: result.rule.pattern,
                })
              : t("discovery:exclusions.notExcluded"))}
      </p>
    </form>
  );
}

function RuleText({ rule }: { rule: Exclusion }) {
  const { t } = useTranslation();
  return (
    <span className="flex min-w-0 flex-col">
      <span data-selectable className="truncate font-mono text-xs" title={rule.pattern}>
        {rule.pattern}
      </span>
      <span className="text-faint text-2xs">
        {t(KIND_LABELS[rule.kind] ?? "")}
        {rule.scope ? ` · ${t("discovery:exclusions.onlyIn", { path: rule.scope })}` : ""}
      </span>
    </span>
  );
}

/** Rules of the user, with removal. */
function UserRules({ rules }: { rules: Exclusion[] }) {
  const { t } = useTranslation();
  const invalidate = useInvalidate();
  const onError = useAppErrorHandler();
  const remove = useMutation({
    mutationFn: (id: string) => ipc.discovery.removeExclusion(id),
    onError,
    onSettled: invalidate,
  });
  if (rules.length === 0) {
    return <p className="text-faint text-xs">{t("discovery:exclusions.noUserRules")}</p>;
  }
  return (
    <ul className="border-border divide-border divide-y rounded-md border">
      {rules.map((rule) => (
        <li key={rule.id} className="flex items-center gap-2 px-2 py-1.5">
          <div className="min-w-0 flex-1">
            <RuleText rule={rule} />
          </div>
          <IconButton
            icon={Trash2}
            size="xs"
            label={t("discovery:exclusions.remove", { pattern: rule.pattern })}
            onClick={() => {
              if (rule.id) remove.mutate(rule.id);
            }}
          />
        </li>
      ))}
    </ul>
  );
}

/** Built-in rules, which can be switched off one by one. */
function BuiltInRules({ rules }: { rules: Exclusion[] }) {
  const { t } = useTranslation();
  const invalidate = useInvalidate();
  const onError = useAppErrorHandler();
  const [open, setOpen] = useState(false);
  const [confirm, setConfirm] = useState<Exclusion | null>(null);
  const toggle = useMutation({
    mutationFn: ({ rule, enabled }: { rule: Exclusion; enabled: boolean }) =>
      ipc.discovery.setDefaultExclusion(rule.kind, rule.pattern, enabled),
    onError,
    onSettled: invalidate,
  });
  const off = rules.filter((r) => !r.enabled).length;
  return (
    <div className="flex flex-col gap-2">
      <Button
        size="xs"
        variant="ghost"
        className="self-start"
        aria-expanded={open}
        onClick={() => {
          setOpen(!open);
        }}
      >
        {t("discovery:exclusions.builtIn", { count: rules.length })}
        {off > 0 && <Badge tone="warning">{t("discovery:exclusions.off", { count: off })}</Badge>}
      </Button>
      {open && (
        <ul className="border-border divide-border max-h-80 divide-y overflow-auto rounded-md border">
          {rules.map((rule) => (
            <li key={`${rule.kind}:${rule.pattern}`} className="flex items-center gap-2 px-2 py-1">
              <div className="min-w-0 flex-1">
                <RuleText rule={rule} />
              </div>
              {rule.source === "system" && (
                <Badge tone="neutral">{t("discovery:exclusions.system")}</Badge>
              )}
              <Switch
                label={t("discovery:exclusions.toggle", { pattern: rule.pattern })}
                hideLabel
                checked={rule.enabled}
                onCheckedChange={(enabled) => {
                  if (!enabled && rule.source === "system") setConfirm(rule);
                  else toggle.mutate({ rule, enabled });
                }}
              />
            </li>
          ))}
        </ul>
      )}
      <ConfirmDialog
        open={confirm !== null}
        onOpenChange={(o) => {
          if (!o) setConfirm(null);
        }}
        title={t("discovery:exclusions.systemTitle")}
        description={confirm?.pattern}
        consequences={[t("discovery:exclusions.systemWarning")]}
        confirmLabel={t("discovery:exclusions.systemConfirm")}
        onConfirm={() => {
          if (confirm) toggle.mutate({ rule: confirm, enabled: false });
        }}
      />
    </div>
  );
}

/** Exclusions of the scans: the user's, a path test, and the built-in ones. */
export function ExclusionsEditor() {
  const exclusions = useExclusions();
  const list = exclusions.data ?? [];
  return (
    <div className="flex flex-col gap-4">
      <AddExclusion />
      <UserRules rules={list.filter((r) => r.source === "user")} />
      <TestPath />
      <BuiltInRules rules={list.filter((r) => r.source !== "user")} />
    </div>
  );
}
