import { useState } from "react";
import { useTranslation } from "react-i18next";

import { ipc } from "@/shared/lib/ipc";
import { Button, Dialog, Field, Input, RadioGroup, useErrorMessage } from "@/shared/ui";

import { useGitMutation } from "../hooks";

/** Sets user.name and user.email, for this repository or for every one. */
export function IdentityDialog({
  projectId,
  open,
  onOpenChange,
  name: initialName,
  email: initialEmail,
}: {
  projectId: string;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  name: string;
  email: string;
}) {
  const { t } = useTranslation();
  const errorMessage = useErrorMessage();
  const [name, setName] = useState(initialName);
  const [email, setEmail] = useState(initialEmail);
  const [scope, setScope] = useState<"repository" | "global">("global");
  const save = useGitMutation(
    projectId,
    () => ipc.git.setIdentity(projectId, name, email, scope === "global"),
    {
      onSuccess: () => {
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
      title={t("git:identity.title")}
      description={t("git:identity.description")}
      footer={
        <Button
          type="submit"
          form="nexora-git-identity"
          variant="primary"
          disabled={name.trim() === "" || !email.includes("@")}
          loading={save.isPending}
        >
          {t("git:identity.save")}
        </Button>
      }
    >
      <form
        id="nexora-git-identity"
        className="flex flex-col gap-3"
        onSubmit={(event) => {
          event.preventDefault();
          save.mutate();
        }}
      >
        <Field label={t("git:identity.name")}>
          {(props) => (
            <Input
              {...props}
              autoFocus
              maxLength={200}
              value={name}
              onChange={(event) => {
                setName(event.target.value);
              }}
            />
          )}
        </Field>
        <Field label={t("git:identity.email")}>
          {(props) => (
            <Input
              {...props}
              type="email"
              maxLength={200}
              value={email}
              onChange={(event) => {
                setEmail(event.target.value);
              }}
            />
          )}
        </Field>
        <RadioGroup
          label={t("git:identity.scope")}
          value={scope}
          onValueChange={setScope}
          options={[
            { value: "global", label: t("git:identity.global") },
            { value: "repository", label: t("git:identity.repository") },
          ]}
        />
        {save.error && (
          <p role="alert" className="text-danger text-sm">
            {errorMessage(save.error)}
          </p>
        )}
      </form>
    </Dialog>
  );
}
