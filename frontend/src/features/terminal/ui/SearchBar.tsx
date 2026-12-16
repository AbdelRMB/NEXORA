import { ArrowDown, ArrowUp, CaseSensitive, Regex, X } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { cn, IconButton } from "@/shared/ui";

import { terminalManager } from "../manager";
import { useTerminals } from "../store";

/** Search in the output (Ctrl+F): case, regular expression, next and previous. */
export function SearchBar({ sessionId }: { sessionId: string }) {
  const { t } = useTranslation();
  const [text, setText] = useState("");
  const [caseSensitive, setCase] = useState(false);
  const [regex, setRegex] = useState(false);
  const [found, setFound] = useState(true);
  const find = (previous: boolean) => {
    const inst = terminalManager.instance(sessionId);
    if (!inst || text === "") return;
    setFound(inst.find(text, { caseSensitive, regex }, previous));
  };
  const close = () => {
    terminalManager.instance(sessionId)?.clearSearch();
    useTerminals.setState({ searching: null });
    terminalManager.instance(sessionId)?.focus();
  };
  const toggle = (on: boolean, label: string, icon: typeof Regex, change: () => void) => (
    <IconButton
      size="xs"
      icon={icon}
      label={label}
      aria-pressed={on}
      onClick={change}
      className={cn(on && "bg-accent/20 text-fg")}
    />
  );
  return (
    <div
      role="search"
      className="border-border bg-bg-subtle flex items-center gap-1 border-b px-2 py-1"
    >
      <input
        autoFocus
        aria-label={t("terminal:search.label")}
        placeholder={t("terminal:search.placeholder")}
        value={text}
        onChange={(event) => {
          setText(event.target.value);
          setFound(true);
        }}
        onKeyDown={(event) => {
          if (event.key === "Enter") {
            event.preventDefault();
            find(event.shiftKey);
          } else if (event.key === "Escape") {
            event.preventDefault();
            close();
          }
        }}
        className={cn(
          "border-border bg-bg h-6 min-w-0 flex-1 rounded border px-2 text-xs outline-none",
          !found && "border-danger",
        )}
      />
      {!found && <span className="text-danger text-xs">{t("terminal:search.none")}</span>}
      {toggle(caseSensitive, t("terminal:search.case"), CaseSensitive, () => {
        setCase(!caseSensitive);
      })}
      {toggle(regex, t("terminal:search.regex"), Regex, () => {
        setRegex(!regex);
      })}
      <IconButton
        size="xs"
        icon={ArrowUp}
        label={t("terminal:search.previous")}
        onClick={() => {
          find(true);
        }}
      />
      <IconButton
        size="xs"
        icon={ArrowDown}
        label={t("terminal:search.next")}
        onClick={() => {
          find(false);
        }}
      />
      <IconButton size="xs" icon={X} label={t("terminal:search.close")} onClick={close} />
    </div>
  );
}
