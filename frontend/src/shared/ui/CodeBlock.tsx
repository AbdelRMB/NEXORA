import { Check, Copy } from "lucide-react";
import { type CSSProperties, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import { ipc } from "@/shared/lib/ipc";
import { IconButton } from "@/shared/ui/Button";
import { cn } from "@/shared/ui/cn";
import { type CodeToken, highlight } from "@/shared/ui/highlight";

export interface CodeBlockProps {
  code: string;
  /** Language name or file extension ("ts", "go", "powershell"…). */
  language?: string;
  lineNumbers?: boolean;
  /** Number of the first line (a part of a file). */
  startLine?: number;
  /** Hides the copy button. */
  noCopy?: boolean;
  className?: string;
}

/** Colours a token in both themes; the stylesheet picks the active one. */
/** Colours of a highlighted token, read by the .nx-code styles. */
export function tokenStyle(token: CodeToken): CSSProperties | undefined {
  if (!token.light && !token.dark) return undefined;
  return { "--nx-code-light": token.light, "--nx-code-dark": token.dark } as CSSProperties;
}

/**
 * Read-only code with syntax highlighting (loaded on demand: plain text
 * first), optional line numbers and a copy button. The code is rendered as
 * text, never as HTML.
 */
export function CodeBlock({
  code,
  language = "",
  lineNumbers = false,
  startLine = 1,
  noCopy = false,
  className,
}: CodeBlockProps) {
  const { t } = useTranslation();
  const [tokens, setTokens] = useState<{ code: string; lines: CodeToken[][] } | null>(null);
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    let cancelled = false;
    void highlight(code, language).then((lines) => {
      if (!cancelled && lines) setTokens({ code, lines });
    });
    return () => {
      cancelled = true;
    };
  }, [code, language]);

  const lines =
    tokens?.code === code
      ? tokens.lines
      : code.split(/\r?\n/).map((line): CodeToken[] => [{ content: line }]);
  if (lines.length > 1 && lines.at(-1)?.every((token) => token.content === "")) lines.pop();

  return (
    <div className={cn("border-border bg-bg-subtle group relative rounded-md border", className)}>
      {!noCopy && (
        <IconButton
          icon={copied ? Check : Copy}
          size="xs"
          label={copied ? t("ui:codeBlock.copied") : t("ui:codeBlock.copy")}
          className="absolute top-1.5 right-1.5 opacity-0 group-hover:opacity-100 focus-visible:opacity-100"
          onClick={() => {
            void ipc.clipboard.writeText(code).then(() => {
              setCopied(true);
              setTimeout(() => {
                setCopied(false);
              }, 1500);
            });
          }}
        />
      )}
      <pre
        data-selectable
        className="nx-code overflow-auto py-2 font-mono text-xs leading-5"
        {...(language ? { "data-language": language } : {})}
      >
        <code className="grid">
          {lines.map((line, index) => (
            // Lines have no identity of their own: their position is it.
            <span key={index} className="flex pr-8">
              {lineNumbers && (
                <span
                  aria-hidden
                  className="text-faint w-10 shrink-0 pr-3 text-right select-none tabular-nums"
                >
                  {startLine + index}
                </span>
              )}
              <span className={cn("whitespace-pre", !lineNumbers && "pl-3")}>
                {line.map((token, i) => (
                  <span key={i} style={tokenStyle(token)}>
                    {token.content}
                  </span>
                ))}
                {line.length === 0 || line.every((tk) => tk.content === "") ? "\n" : null}
              </span>
            </span>
          ))}
        </code>
      </pre>
    </div>
  );
}
