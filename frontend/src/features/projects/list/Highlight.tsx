/** Text with the characters found by the search in bold. */
export function Highlight({ text, indices }: { text: string; indices: readonly number[] }) {
  if (indices.length === 0) return <>{text}</>;
  const marked = new Set(indices);
  const parts: { text: string; mark: boolean }[] = [];
  Array.from(text).forEach((ch, i) => {
    const mark = marked.has(i);
    const last = parts.at(-1);
    if (last?.mark === mark) last.text += ch;
    else parts.push({ text: ch, mark });
  });
  return (
    <>
      {parts.map((part, i) =>
        part.mark ? (
          // Parts have no identity of their own: their position is it.
          <mark key={i} className="text-accent-text bg-transparent font-semibold">
            {part.text}
          </mark>
        ) : (
          <span key={i}>{part.text}</span>
        ),
      )}
    </>
  );
}
