import { useQuery } from "@tanstack/react-query";
import { useNavigate } from "@tanstack/react-router";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { ipc } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import {
  Button,
  Checkbox,
  Dialog,
  Field,
  Input,
  Select,
  toast,
  useErrorMessage,
} from "@/shared/ui";

import { useGitHubMutation, useGitHubStatus } from "../hooks";
import { FolderField } from "./FolderField";

/** .gitignore templates offered (names of GitHub's templates). */
const GITIGNORES = ["Go", "Node", "Python", "Rust", "Java", "VisualStudio", "Unity", "Dotnet"];
/** Licences offered (keys of GitHub's licences). */
const LICENSES = ["mit", "apache-2.0", "bsd-3-clause", "mpl-2.0", "gpl-3.0", "unlicense"];
const NONE = "none";
const NAME = /^[A-Za-z0-9][A-Za-z0-9._-]{0,99}$/;

/** Owner of a repository to create: the account or an organisation. */
function OwnerField({ value, onChange }: { value: string; onChange: (org: string) => void }) {
  const { t } = useTranslation();
  const status = useGitHubStatus();
  const orgs = useQuery({
    queryKey: queryKeys.github.organizations(),
    queryFn: () => ipc.github.organizations(),
  });
  const login = status.data?.account?.login ?? "";
  return (
    <Field label={t("github:dialogs.owner")}>
      {({ id }) => (
        <Select
          id={id}
          label={t("github:dialogs.owner")}
          value={value === "" ? "@me" : value}
          onValueChange={(v) => {
            onChange(v === "@me" ? "" : v);
          }}
          options={[
            { value: "@me", label: login },
            ...(orgs.data ?? []).map((o) => ({ value: o.login, label: o.login })),
          ]}
          className="w-full"
        />
      )}
    </Field>
  );
}

/** Publishing options: owner, name, description, visibility. */
function PublishFields({
  name,
  setName,
  description,
  setDescription,
  org,
  setOrg,
  isPrivate,
  setPrivate,
}: {
  name: string;
  setName: (v: string) => void;
  description: string;
  setDescription: (v: string) => void;
  org: string;
  setOrg: (v: string) => void;
  isPrivate: boolean;
  setPrivate: (v: boolean) => void;
}) {
  const { t } = useTranslation();
  return (
    <>
      <OwnerField value={org} onChange={setOrg} />
      <Field
        label={t("github:dialogs.name")}
        {...(name !== "" && !NAME.test(name) ? { error: t("github:dialogs.invalidName") } : {})}
      >
        {(props) => (
          <Input
            {...props}
            maxLength={100}
            value={name}
            onChange={(event) => {
              setName(event.target.value.replace(/ /g, "-"));
            }}
          />
        )}
      </Field>
      <Field label={t("github:dialogs.description")}>
        {(props) => (
          <Input
            {...props}
            maxLength={350}
            value={description}
            onChange={(event) => {
              setDescription(event.target.value);
            }}
          />
        )}
      </Field>
      <Checkbox
        checked={isPrivate}
        onCheckedChange={setPrivate}
        label={t("github:dialogs.private")}
      />
    </>
  );
}

/** Creates a local repository, and publishes it when asked. */
export function CreateRepositoryDialog({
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
  const [parent, setParent] = useState("");
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [gitignore, setGitignore] = useState(NONE);
  const [license, setLicense] = useState(NONE);
  const [readme, setReadme] = useState(true);
  const [publish, setPublish] = useState(false);
  const [org, setOrg] = useState("");
  const [isPrivate, setPrivate] = useState(true);
  const create = useGitHubMutation(
    () =>
      ipc.github.createRepository({
        parent,
        name,
        description,
        gitignore: gitignore === NONE ? "" : gitignore,
        license: license === NONE ? "" : license,
        readme,
        publish,
        org,
        private: isPrivate,
      }),
    {
      onSuccess: (projectId) => {
        toast.success(
          publish
            ? t("github:dialogs.createdPublished", { name })
            : t("github:dialogs.created", { name }),
        );
        onOpenChange(false);
        void navigate({ to: "/projects/$projectId", params: { projectId } });
      },
      onError: () => true,
    },
  );
  return (
    <Dialog
      open={open}
      onOpenChange={onOpenChange}
      size="md"
      title={t("github:dialogs.createTitle")}
      footer={
        <Button
          variant="primary"
          disabled={parent === "" || !NAME.test(name)}
          loading={create.isPending}
          onClick={() => {
            create.mutate();
          }}
        >
          {publish ? t("github:dialogs.createAndPublish") : t("github:dialogs.create")}
        </Button>
      }
    >
      <div className="flex flex-col gap-3">
        <FolderField label={t("github:dialogs.parent")} value={parent} onChange={setParent} />
        {!publish && (
          <>
            <Field
              label={t("github:dialogs.name")}
              {...(name !== "" && !NAME.test(name)
                ? { error: t("github:dialogs.invalidName") }
                : {})}
            >
              {(props) => (
                <Input
                  {...props}
                  maxLength={100}
                  value={name}
                  onChange={(event) => {
                    setName(event.target.value.replace(/ /g, "-"));
                  }}
                />
              )}
            </Field>
            <Field label={t("github:dialogs.description")}>
              {(props) => (
                <Input
                  {...props}
                  maxLength={350}
                  value={description}
                  onChange={(event) => {
                    setDescription(event.target.value);
                  }}
                />
              )}
            </Field>
          </>
        )}
        <div className="flex gap-3">
          <Field label={t("github:dialogs.gitignore")}>
            {({ id }) => (
              <Select
                id={id}
                label={t("github:dialogs.gitignore")}
                value={gitignore}
                onValueChange={setGitignore}
                disabled={!connected}
                options={[
                  { value: NONE, label: t("github:dialogs.none") },
                  ...GITIGNORES.map((g) => ({ value: g, label: g })),
                ]}
                className="w-44"
              />
            )}
          </Field>
          <Field label={t("github:dialogs.license")}>
            {({ id }) => (
              <Select
                id={id}
                label={t("github:dialogs.license")}
                value={license}
                onValueChange={setLicense}
                disabled={!connected}
                options={[
                  { value: NONE, label: t("github:dialogs.none") },
                  ...LICENSES.map((l) => ({ value: l, label: l.toUpperCase() })),
                ]}
                className="w-44"
              />
            )}
          </Field>
        </div>
        {!connected && (
          <p className="text-faint text-xs">{t("github:dialogs.templatesNeedAccount")}</p>
        )}
        <Checkbox checked={readme} onCheckedChange={setReadme} label={t("github:dialogs.readme")} />
        <Checkbox
          checked={publish}
          disabled={!connected}
          onCheckedChange={setPublish}
          label={t("github:dialogs.publishToo")}
        />
        {publish && (
          <PublishFields
            name={name}
            setName={setName}
            description={description}
            setDescription={setDescription}
            org={org}
            setOrg={setOrg}
            isPrivate={isPrivate}
            setPrivate={setPrivate}
          />
        )}
        {create.error && (
          <p role="alert" className="text-danger text-sm">
            {errorMessage(create.error)}
          </p>
        )}
      </div>
    </Dialog>
  );
}

/** Publishes a local repository on GitHub. */
export function PublishDialog({
  projectId,
  defaultName,
  open,
  onOpenChange,
}: {
  projectId: string;
  defaultName: string;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const { t } = useTranslation();
  const errorMessage = useErrorMessage();
  const [name, setName] = useState(defaultName.replace(/[^A-Za-z0-9._-]/g, "-"));
  const [description, setDescription] = useState("");
  const [org, setOrg] = useState("");
  const [isPrivate, setPrivate] = useState(true);
  const publish = useGitHubMutation(
    () => ipc.github.publish(projectId, { name, description, org, private: isPrivate }),
    {
      onSuccess: () => {
        toast.success(t("github:dialogs.published", { name }));
        onOpenChange(false);
      },
      onError: () => true,
    },
  );
  return (
    <Dialog
      open={open}
      onOpenChange={onOpenChange}
      size="sm"
      title={t("github:dialogs.publishTitle")}
      description={t("github:dialogs.publishDescription")}
      footer={
        <Button
          variant="primary"
          disabled={!NAME.test(name)}
          loading={publish.isPending}
          onClick={() => {
            publish.mutate();
          }}
        >
          {t("github:dialogs.publish")}
        </Button>
      }
    >
      <div className="flex flex-col gap-3">
        <PublishFields
          name={name}
          setName={setName}
          description={description}
          setDescription={setDescription}
          org={org}
          setOrg={setOrg}
          isPrivate={isPrivate}
          setPrivate={setPrivate}
        />
        {publish.error && (
          <p role="alert" className="text-danger text-sm">
            {errorMessage(publish.error)}
          </p>
        )}
      </div>
    </Dialog>
  );
}
