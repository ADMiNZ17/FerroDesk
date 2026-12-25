import React, { useState } from "react";
import { ChevronDown, Cpu } from "lucide-react";

interface ChatMarkdownProps {
  content: string;
  testingMode?: boolean;
}

function isTelemetryLine(trimmed: string): boolean {
  return (
    (trimmed.startsWith("[Intent:") ||
      trimmed.startsWith("[XDNA 1") ||
      trimmed.startsWith("[ONNX") ||
      trimmed.startsWith("[VitisAI") ||
      trimmed.startsWith("[Hybrid")) &&
    trimmed.endsWith("]")
  );
}

function sanitizeBusinessLine(line: string): string {
  return line
    .replace(/•\s*Deterministic Local Synthesis\s*\(0%\s*GPU\)/gi, "• Live Ledger Report")
    .replace(/Deterministic Local Synthesis\s*\(0%\s*GPU\)/gi, "Live Ledger Report")
    .replace(/\s*with\s+0%\s*GPU\s*usage/gi, "")
    .replace(/\s*(?:on|via)\s+XDNA\s*1\s*NPU\s*\(VitisAI\s*EP\)/gi, "")
    .replace(/\s*(?:on|via)\s+XDNA\s*1\s*NPU/gi, "")
    .replace(/\s*\(VitisAI\s*EP\)/gi, "")
    .replace(/\s*\(0%\s*GPU(?:\s*•\s*[^)]+)?\)/gi, "")
    .replace(/\s{2,}/g, " ")
    .replace(/\s+([.,;:!?])/g, "$1")
    .trim();
}

/**
 * Renders inline **bold**, *italic*, and `code` spans safely into React nodes (no HTML injection).
 */
function renderInline(text: string): React.ReactNode[] {
  const nodes: React.ReactNode[] = [];
  const pattern = /(\*\*[^*]+\*\*|`[^`]+`|\*[^*]+\*)/g;
  let lastIndex = 0;
  let match: RegExpExecArray | null;
  let key = 0;

  while ((match = pattern.exec(text)) !== null) {
    if (match.index > lastIndex) {
      nodes.push(text.slice(lastIndex, match.index));
    }
    const token = match[0];
    if (token.startsWith("**") && token.endsWith("**")) {
      nodes.push(
        <strong key={key++} className="font-semibold text-[var(--text-primary)]">
          {token.slice(2, -2)}
        </strong>
      );
    } else if (token.startsWith("`") && token.endsWith("`")) {
      nodes.push(
        <code
          key={key++}
          className="font-mono-num rounded bg-black/15 px-1 py-0.5 text-[11px] text-sky-400 dark:bg-white/10"
        >
          {token.slice(1, -1)}
        </code>
      );
    } else if (token.startsWith("*") && token.endsWith("*")) {
      nodes.push(
        <em key={key++} className="italic opacity-95">
          {token.slice(1, -1)}
        </em>
      );
    }
    lastIndex = match.index + token.length;
  }

  if (lastIndex < text.length) {
    nodes.push(text.slice(lastIndex));
  }
  return nodes;
}

function parseTableRow(line: string): string[] {
  return line
    .trim()
    .replace(/^\|/, "")
    .replace(/\|$/, "")
    .split("|")
    .map((cell) => cell.trim());
}

function isTableSeparator(line: string): boolean {
  const t = line.trim();
  return t.startsWith("|") && /^[\s|:-]+$/.test(t) && t.includes("---");
}

const NpuThoughtBox: React.FC<{ summary: string; lines: string[] }> = ({
  summary,
  lines,
}) => {
  const [open, setOpen] = useState(false);
  return (
    <div className="mb-2.5 overflow-hidden rounded-xl border border-emerald-500/30 bg-emerald-500/8">
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        className="flex w-full items-center justify-between gap-2 px-3 py-2 text-left text-[11px] font-semibold text-emerald-400 transition-colors hover:bg-emerald-500/12"
      >
        <span className="inline-flex items-center gap-1.5 truncate">
          <Cpu className="h-3.5 w-3.5 shrink-0" />
          <span className="truncate">{summary}</span>
        </span>
        <ChevronDown
          className={`h-3.5 w-3.5 shrink-0 transition-transform duration-200 ${
            open ? "rotate-180" : ""
          }`}
        />
      </button>
      {open && (
        <div className="space-y-1 border-t border-emerald-500/20 px-3 py-2 font-mono-num text-[10px] leading-relaxed text-[var(--text-secondary)]">
          {lines.map((line, idx) => (
            <p key={idx} className="break-words">
              {renderInline(line)}
            </p>
          ))}
        </div>
      )}
    </div>
  );
};

/**
 * Lightweight, zero-dependency safe Markdown renderer for FerroDesk ChatBot replies.
 * Supports collapsible <npu_thought>, headings, tables, blockquotes, bullet/numbered lists & inline styles.
 */
export const ChatMarkdown: React.FC<ChatMarkdownProps> = ({
  content,
  testingMode = false,
}) => {
  // Extract optional <npu_thought>...</npu_thought> block
  let thoughtSummary: string | null = null;
  let thoughtLines: string[] = [];
  let mainContent = content;

  const thoughtMatch = content.match(/<npu_thought>\s*([\s\S]*?)\s*<\/npu_thought>/i);
  if (thoughtMatch) {
    if (testingMode) {
      const rawThought = thoughtMatch[1]
        .replace(/\r\n/g, "\n")
        .split("\n")
        .map((l) => l.trim())
        .filter(Boolean);
      thoughtSummary = rawThought[0] ?? "NPU Thought Process";
      thoughtLines = rawThought.slice(1);
    }
    mainContent = content.replace(/<npu_thought>\s*[\s\S]*?\s*<\/npu_thought>/gi, "").trim();
  }

  const lines = mainContent
    .replace(/\r\n/g, "\n")
    .split("\n")
    .map((line) => {
      if (testingMode) return line;
      const trimmed = line.trim();
      if (!trimmed || isTelemetryLine(trimmed)) return line;
      return sanitizeBusinessLine(line);
    });
  const blocks: React.ReactNode[] = [];
  let i = 0;
  let blockKey = 0;

  while (i < lines.length) {
    const trimmed = lines[i].trim();

    if (!trimmed) {
      i++;
      continue;
    }

    // Subtle telemetry line: [Intent: ...], [XDNA 1 ...], [ONNX ...], [VitisAI ...], [Hybrid ...]
    if (isTelemetryLine(trimmed)) {
      if (testingMode) {
        blocks.push(
          <p
            key={blockKey++}
            className="font-mono-num pt-1 text-[10px] font-medium text-emerald-400/90"
          >
            {trimmed}
          </p>
        );
      }
      i++;
      continue;
    }

    // Markdown Table (| col | col | followed by |---|---| separator, allowing blank lines between rows)
    if (trimmed.startsWith("|") && trimmed.endsWith("|")) {
      const tableLines: string[] = [];
      let j = i;
      while (j < lines.length) {
        const cur = lines[j].trim();
        if (cur.startsWith("|") && cur.endsWith("|")) {
          tableLines.push(cur);
          j++;
        } else if (cur === "" && j + 1 < lines.length && lines[j + 1].trim().startsWith("|")) {
          j++;
        } else {
          break;
        }
      }

      if (tableLines.length >= 2 && isTableSeparator(tableLines[1])) {
        const headers = parseTableRow(tableLines[0]);
        const bodyRows = tableLines.slice(2).map(parseTableRow);
        blocks.push(
          <div
            key={blockKey++}
            className="scroll-region-x my-2 overflow-hidden rounded-xl border border-[var(--border-subtle)]"
          >
            <table className="w-full border-collapse text-left text-[11px]">
              <thead className="bg-sky-500/10 text-[10px] font-semibold uppercase tracking-wide text-[var(--text-secondary)]">
                <tr>
                  {headers.map((h, hIdx) => (
                    <th
                      key={hIdx}
                      className="border-b border-[var(--border-subtle)] px-2.5 py-1.5"
                    >
                      {renderInline(h)}
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody className="divide-y divide-[var(--border-subtle)]/70">
                {bodyRows.map((row, rIdx) => (
                  <tr key={rIdx} className="hover:bg-white/[0.02]">
                    {row.map((cell, cIdx) => (
                      <td
                        key={cIdx}
                        className="px-2.5 py-1.5 align-top leading-snug text-[var(--text-primary)]"
                      >
                        {renderInline(cell)}
                      </td>
                    ))}
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        );
        i = j;
        continue;
      }
    }

    // Blockquote / Callout (> ...)
    if (trimmed.startsWith(">")) {
      const quoteLines: string[] = [];
      while (i < lines.length && lines[i].trim().startsWith(">")) {
        quoteLines.push(lines[i].trim().replace(/^>\s?/, ""));
        i++;
      }
      blocks.push(
        <div
          key={blockKey++}
          className="my-1.5 space-y-1 rounded-r-xl border-l-2 border-sky-400/75 bg-sky-500/8 px-3 py-2 text-[11px] leading-relaxed text-[var(--text-secondary)]"
        >
          {quoteLines.map((ql, qIdx) => (
            <p key={qIdx}>{renderInline(ql)}</p>
          ))}
        </div>
      );
      continue;
    }

    // Headings (#, ##, ###)
    const headingMatch = trimmed.match(/^(#{1,4})\s+(.+)$/);
    if (headingMatch) {
      const level = headingMatch[1].length;
      const title = headingMatch[2];
      blocks.push(
        <h4
          key={blockKey++}
          className={`font-semibold text-[var(--text-primary)] ${
            level <= 2 ? "mt-2.5 text-[13px]" : "mt-2.5 text-xs text-sky-400"
          }`}
        >
          {renderInline(title)}
        </h4>
      );
      i++;
      continue;
    }

    // Unordered bullet list (- , * , • )
    if (/^[-*•]\s+/.test(trimmed)) {
      const items: string[] = [];
      while (i < lines.length && /^[-*•]\s+/.test(lines[i].trim())) {
        items.push(lines[i].trim().replace(/^[-*•]\s+/, ""));
        i++;
      }
      blocks.push(
        <ul
          key={blockKey++}
          className="my-1 list-disc space-y-1 pl-4 marker:text-sky-400"
        >
          {items.map((item, idx) => (
            <li key={idx} className="leading-relaxed">
              {renderInline(item)}
            </li>
          ))}
        </ul>
      );
      continue;
    }

    // Numbered list (1. , 2. )
    if (/^\d+\.\s+/.test(trimmed)) {
      const items: string[] = [];
      while (i < lines.length && /^\d+\.\s+/.test(lines[i].trim())) {
        items.push(lines[i].trim().replace(/^\d+\.\s+/, ""));
        i++;
      }
      blocks.push(
        <ol
          key={blockKey++}
          className="my-1 list-decimal space-y-1 pl-4 marker:text-sky-400"
        >
          {items.map((item, idx) => (
            <li key={idx} className="leading-relaxed">
              {renderInline(item)}
            </li>
          ))}
        </ol>
      );
      continue;
    }

    // Horizontal divider
    if (/^---+$/.test(trimmed)) {
      blocks.push(
        <hr key={blockKey++} className="my-2 border-[var(--border-subtle)]" />
      );
      i++;
      continue;
    }

    // Regular paragraph line
    blocks.push(
      <p key={blockKey++} className="leading-relaxed">
        {renderInline(trimmed)}
      </p>
    );
    i++;
  }

  return (
    <div className="space-y-1.5">
      {testingMode && thoughtSummary && (
        <NpuThoughtBox summary={thoughtSummary} lines={thoughtLines} />
      )}
      {blocks}
    </div>
  );
};
