import React, { useCallback, useEffect, useRef, useState } from "react";
import {
  Archive,
  Bot,
  ChevronDown,
  ExternalLink,
  FolderArchive,
  Mic,
  MicOff,
  Send,
  ShieldCheck,
  Sparkles,
  Trash2,
} from "lucide-react";
import {
  archiveAndResetChat,
  clearChatHistory,
  fetchChatArchives,
  fetchChatHistory,
  openWorkspaceFile,
  sendChatPrompt,
} from "../lib/tauri";
import {
  detectLanguageFromText,
  startRealtimeDictation,
} from "../lib/voice";
import { ChatMarkdown } from "./ChatMarkdown";
import type { ChatArchiveInfo, ChatMessageRecord, QosMode } from "../types/app";

interface BusinessChatPanelProps {
  activeEngine: string;
  activePipelineLabel?: string;
  qosMode?: QosMode;
  reducedMotion?: boolean;
  testingMode?: boolean;
  onNotify: (msg: string, isError?: boolean, openPath?: string) => void;
}

const SESSION_ID = "default";
const AUTO_SEND_SILENCE_MS = 10_000;

const DEFAULT_GREETING_EN =
  "Hi! I am your FerroDesk Business Intelligence Assistant. Feel free to chat casually or ask about your revenue forecast, cashflow, top clients, unpaid invoices, fixed assets, or Malaysia LHDN TCC readiness — all pre-computed locally from SQLite with zero secrets shared.";

const QUICK_PROMPTS_EN = [
  "Hi! How are you today?",
  "Forecast next 90-day revenue",
  "Analyze top clients & unpaid invoices",
  "Summarize Form B & TCC readiness",
];

const QUICK_PROMPTS_MS = [
  "Hai! Apa khabar hari ini?",
  "Ringkasan aliran tunai & ramalan 90 hari",
  "Analisis pelanggan & invois belum dibayar",
  "Semak status Form B & TCC",
];

export const BusinessChatPanel: React.FC<BusinessChatPanelProps> = ({
  activeEngine,
  activePipelineLabel,
  qosMode = "full",
  reducedMotion = false,
  testingMode = false,
  onNotify,
}) => {
  const [isOpen, setIsOpen] = useState(false); // Collapsed by default
  const [messages, setMessages] = useState<ChatMessageRecord[]>([]);
  const [prompt, setPrompt] = useState("");
  const [language, setLanguage] = useState<"en" | "ms">("en");
  const [sending, setSending] = useState(false);
  const [listening, setListening] = useState(false);
  const [archives, setArchives] = useState<ChatArchiveInfo[]>([]);
  const [logsOpen, setLogsOpen] = useState(false);
  const [confirmClear, setConfirmClear] = useState(false);

  // 10-second silence auto-send pie-chart timer state
  const [timerActive, setTimerActive] = useState(false);
  const [autoSendProgress, setAutoSendProgress] = useState(0); // 0..100
  const [autoSendSecsLeft, setAutoSendSecsLeft] = useState(10);

  const messagesBoxRef = useRef<HTMLDivElement | null>(null);
  const dictationRef = useRef<{ stop: () => void } | null>(null);
  const basePromptRef = useRef<string>("");
  const lastSpokenNormRef = useRef<string>("");
  const manualStopRef = useRef<boolean>(false);
  const clearTimerRef = useRef<number | null>(null);

  const silenceStartRef = useRef<number | null>(null);
  const timerIntervalRef = useRef<number | null>(null);
  const latestPromptRef = useRef<string>("");
  const latestLangRef = useRef<"en" | "ms">("en");
  const handleSendRef = useRef<
    (textOverride?: string, langOverride?: "en" | "ms") => Promise<void>
  >(async () => {});

  const clearAutoSendTimer = useCallback(() => {
    silenceStartRef.current = null;
    if (timerIntervalRef.current !== null) {
      window.clearInterval(timerIntervalRef.current);
      timerIntervalRef.current = null;
    }
    setTimerActive(false);
    setAutoSendProgress(0);
    setAutoSendSecsLeft(10);
  }, []);

  const stopListening = useCallback(() => {
    manualStopRef.current = true;
    clearAutoSendTimer();
    if (dictationRef.current) {
      dictationRef.current.stop();
      dictationRef.current = null;
    }
    setListening(false);
  }, [clearAutoSendTimer]);

  const cancelAutoSendForManualEdit = useCallback(() => {
    if (
      silenceStartRef.current !== null ||
      dictationRef.current !== null ||
      timerActive ||
      listening
    ) {
      manualStopRef.current = true;
      clearAutoSendTimer();
      if (dictationRef.current) {
        dictationRef.current.stop();
        dictationRef.current = null;
      }
      setListening(false);
    }
  }, [clearAutoSendTimer, timerActive, listening]);

  const loadChatData = useCallback(async () => {
    try {
      const [hist, arch] = await Promise.all([
        fetchChatHistory(SESSION_ID),
        fetchChatArchives(),
      ]);
      setMessages(hist);
      setArchives(arch);
    } catch {
      // Keep quiet on initial preview load
    }
  }, []);

  useEffect(() => {
    void loadChatData();
    return () => {
      dictationRef.current?.stop();
      if (clearTimerRef.current !== null) {
        window.clearTimeout(clearTimerRef.current);
      }
      if (timerIntervalRef.current !== null) {
        window.clearInterval(timerIntervalRef.current);
      }
    };
  }, [loadChatData]);

  // Keep ONLY the internal chat message list scrolled to bottom (never scroll outer page)
  useEffect(() => {
    if (!isOpen) return;
    const box = messagesBoxRef.current;
    if (box) {
      box.scrollTo({ top: box.scrollHeight, behavior: "smooth" });
    }
  }, [messages, sending, isOpen]);

  const armAutoSendTimer = useCallback(() => {
    silenceStartRef.current = performance.now();
    setTimerActive(true);
    setAutoSendProgress(0.5);
    setAutoSendSecsLeft(10);

    if (timerIntervalRef.current !== null) return;

    timerIntervalRef.current = window.setInterval(() => {
      const started = silenceStartRef.current;
      if (started === null) return;
      const elapsed = performance.now() - started;
      const pct = Math.min(100, (elapsed / AUTO_SEND_SILENCE_MS) * 100);
      const secsLeft = Math.max(
        0,
        Math.ceil((AUTO_SEND_SILENCE_MS - elapsed) / 1000)
      );
      setAutoSendProgress(pct);
      setAutoSendSecsLeft(secsLeft);

      if (elapsed >= AUTO_SEND_SILENCE_MS) {
        const textToSend = latestPromptRef.current.trim();
        const langToSend = latestLangRef.current;
        manualStopRef.current = true;
        clearAutoSendTimer();
        if (dictationRef.current) {
          dictationRef.current.stop();
          dictationRef.current = null;
        }
        setListening(false);
        if (textToSend) {
          void handleSendRef.current(textToSend, langToSend);
        }
      }
    }, 80);
  }, [clearAutoSendTimer]);

  const handleSend = useCallback(
    async (textOverride?: string, langOverride?: "en" | "ms") => {
      if (listening) {
        stopListening();
      } else {
        clearAutoSendTimer();
      }
      const text = (textOverride ?? prompt).trim();
      if (!text || sending) return;
      const effectiveLang =
        langOverride ?? (language === "ms" ? "ms" : detectLanguageFromText(text));
      if (effectiveLang !== language) setLanguage(effectiveLang);

      setPrompt("");
      latestPromptRef.current = "";
      basePromptRef.current = "";
      setIsOpen(true);
      setSending(true);
      try {
        const res = await sendChatPrompt(
          SESSION_ID,
          text,
          effectiveLang,
          activeEngine
        );
        setMessages((prev) => [...prev, res.user_message, res.assistant_message]);
        if (res.compressed_archive_path) {
          onNotify(
            `Auto-compressed older turns → SSM/${res.compressed_archive_path}`,
            false,
            res.compressed_archive_path
          );
          void fetchChatArchives().then(setArchives);
        }
      } catch (err) {
        onNotify(err instanceof Error ? err.message : String(err), true);
        setPrompt(text);
        latestPromptRef.current = text;
      } finally {
        setSending(false);
      }
    },
    [
      prompt,
      sending,
      listening,
      stopListening,
      clearAutoSendTimer,
      language,
      activeEngine,
      onNotify,
    ]
  );

  useEffect(() => {
    handleSendRef.current = handleSend;
  }, [handleSend]);

  useEffect(() => {
    latestPromptRef.current = prompt;
  }, [prompt]);

  useEffect(() => {
    latestLangRef.current = language;
  }, [language]);

  const toggleMic = () => {
    if (listening) {
      stopListening();
      onNotify("Live dictation stopped — review/edit your prompt before sending.");
      return;
    }

    manualStopRef.current = false;
    clearAutoSendTimer();
    const initial = prompt.trim();
    basePromptRef.current = initial;
    latestPromptRef.current = initial;
    lastSpokenNormRef.current = initial.toLowerCase();
    setListening(true);
    const rec = startRealtimeDictation(language, {
      onUpdate: (committed, interim, detected) => {
        const prefix = basePromptRef.current;
        const spoken = [committed, interim].filter(Boolean).join(" ").trim();
        const combined = [prefix, spoken].filter(Boolean).join(" ");
        const norm = combined.trim().toLowerCase();

        setPrompt(combined);
        latestPromptRef.current = combined;
        const nextLang = language === "ms" ? "ms" : detected;
        if (language !== "ms" && detected === "ms") {
          setLanguage("ms");
        }
        latestLangRef.current = nextLang;

        // Only reset the 10s countdown when the transcript text ACTUALLY changed
        if (norm.length > 0 && norm !== lastSpokenNormRef.current) {
          lastSpokenNormRef.current = norm;
          armAutoSendTimer();
        }
      },
      onError: (msg) => {
        manualStopRef.current = true;
        clearAutoSendTimer();
        onNotify(msg, true);
        setListening(false);
        dictationRef.current = null;
      },
      onEnd: () => {
        setListening(false);
        dictationRef.current = null;
        // WebView2 SpeechRecognition ends automatically on silence (~5-8s).
        // Keep the 10s countdown alive so it reaches 0 and auto-sends cleanly!
        if (!manualStopRef.current && latestPromptRef.current.trim().length > 0) {
          if (silenceStartRef.current === null) {
            armAutoSendTimer();
          }
        } else {
          clearAutoSendTimer();
        }
      },
    });

    if (!rec) {
      manualStopRef.current = true;
      clearAutoSendTimer();
      setListening(false);
    } else {
      dictationRef.current = rec;
    }
  };

  const handleArchive = async () => {
    try {
      const rel = await archiveAndResetChat(SESSION_ID);
      setMessages([]);
      setConfirmClear(false);
      const arch = await fetchChatArchives();
      setArchives(arch);
      onNotify(`Compressed chat saved → SSM/${rel}`, false, rel);
    } catch (err) {
      onNotify(err instanceof Error ? err.message : String(err), true);
    }
  };

  const handleClearClick = async () => {
    if (!confirmClear) {
      setConfirmClear(true);
      if (clearTimerRef.current !== null) {
        window.clearTimeout(clearTimerRef.current);
      }
      clearTimerRef.current = window.setTimeout(() => {
        setConfirmClear(false);
      }, 4000);
      return;
    }

    if (clearTimerRef.current !== null) {
      window.clearTimeout(clearTimerRef.current);
      clearTimerRef.current = null;
    }
    setConfirmClear(false);
    try {
      await clearChatHistory(SESSION_ID);
      setMessages([]);
      onNotify("Conversation cleared.");
    } catch (err) {
      onNotify(err instanceof Error ? err.message : String(err), true);
    }
  };

  const quickPrompts = language === "ms" ? QUICK_PROMPTS_MS : QUICK_PROMPTS_EN;
  const visibleMsgCount = messages.filter((m) => m.role !== "summary").length;
  const showBacklight = sending && qosMode !== "eco" && !reducedMotion;
  const isTimerActive = timerActive && autoSendProgress > 0 && !sending;
  const pieDeg = (autoSendProgress / 100) * 360;

  return (
    <div className="relative rounded-2xl">
      {/* RGB TV Backlight Breathing Halo (active strictly while AI is thinking/loading & QoS != Eco) */}
      <div
        aria-hidden="true"
        className={`pointer-events-none absolute -inset-2 z-0 overflow-hidden rounded-[26px] blur-xl transition-opacity duration-500 ${
          showBacklight
            ? "rgb-tv-backlight opacity-100"
            : "animation-paused opacity-0"
        }`}
      >
        <div
          className={`rgb-tv-backlight-spinner absolute -inset-1/2 ${
            showBacklight ? "" : "animation-paused"
          }`}
        />
      </div>

      {/* Foreground ChatBot Card */}
      <div
        className={`surface-card relative z-10 flex flex-col overflow-hidden rounded-2xl transition-colors duration-300 ${
          sending ? "border-sky-400/50 shadow-2xl" : ""
        }`}
      >
        {/* Clickable Collapsible Header Bar */}
        <div
          role="button"
          tabIndex={0}
          aria-expanded={isOpen}
          onClick={() => setIsOpen((v) => !v)}
          onKeyDown={(e) => {
            if (e.key === "Enter" || e.key === " ") {
              e.preventDefault();
              setIsOpen((v) => !v);
            }
          }}
          className={`flex cursor-pointer flex-wrap items-center justify-between gap-3 px-5 py-3.5 transition-colors hover:bg-[var(--bg-surface-elevated)]/40 ${
            isOpen ? "border-b border-[var(--border-subtle)]" : ""
          }`}
        >
          <div className="flex items-center gap-3">
            <div className="relative flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-gradient-to-br from-sky-500 to-emerald-500 text-white shadow-sm">
              <Bot className={`h-4 w-4 ${sending ? "animate-pulse" : ""}`} />
              {sending && (
                <span className="animate-glow-pulse pointer-events-none absolute -right-0.5 -top-0.5 h-2.5 w-2.5 rounded-full bg-emerald-300 ring-2 ring-[var(--bg-surface)]" />
              )}
            </div>
            <div>
              <div className="flex flex-wrap items-center gap-2">
                <h3 className="text-sm font-semibold text-[var(--text-primary)]">
                  FerroDesk Business Intelligence ChatBot
                </h3>
                <span className="inline-flex items-center gap-1 rounded-full bg-emerald-500/12 px-2 py-0.5 text-[10px] font-semibold text-emerald-500">
                  <ShieldCheck className="h-3 w-3" />
                  Guardrails Active
                </span>
                {activeEngine.includes("CLOUD_GEMINI") && (
                  <span className="rounded-full bg-indigo-500/12 px-2 py-0.5 text-[10px] font-semibold text-indigo-400">
                    Web Grounding
                  </span>
                )}
                {visibleMsgCount > 0 && (
                  <span className="font-mono-num rounded-full bg-sky-500/12 px-2 py-0.5 text-[10px] font-semibold text-sky-400">
                    {visibleMsgCount} msg
                  </span>
                )}
                {sending && (
                  <span className="inline-flex items-center gap-1 rounded-full bg-indigo-500/15 px-2 py-0.5 text-[10px] font-semibold text-indigo-400">
                    <Sparkles className="h-3 w-3 animate-pulse" />
                    Thinking...
                  </span>
                )}
              </div>
              <p className="text-[11px] text-[var(--text-muted)]">
                {testingMode ? (
                  <>
                    Pipeline:{" "}
                    <span className="font-mono-num text-[var(--text-secondary)]">
                      {activePipelineLabel ?? activeEngine}
                    </span>
                  </>
                ) : (
                  <span className="text-[var(--text-secondary)]">AI Assistant</span>
                )}{" "}
                • Voice:{" "}
                <span className="text-[var(--text-secondary)]">
                  Live Dictation (10s Auto-Send)
                </span>
                {!isOpen && (
                  <span className="ml-2 text-sky-400/90">
                    — Click to expand chat
                  </span>
                )}
              </p>
            </div>
          </div>

          {/* Right Header Controls */}
          <div
            className="flex flex-wrap items-center gap-2"
            onClick={(e) => e.stopPropagation()}
            onKeyDown={(e) => e.stopPropagation()}
          >
            {isOpen && (
              <>
                <div className="surface-elevated inline-flex rounded-lg p-0.5 text-[11px]">
                  <button
                    type="button"
                    onClick={() => setLanguage("en")}
                    className={`rounded-md px-2.5 py-1 font-semibold transition-colors ${
                      language === "en"
                        ? "bg-sky-600 text-white"
                        : "text-[var(--text-secondary)]"
                    }`}
                  >
                    EN (Default)
                  </button>
                  <button
                    type="button"
                    onClick={() => setLanguage("ms")}
                    className={`rounded-md px-2.5 py-1 font-semibold transition-colors ${
                      language === "ms"
                        ? "bg-emerald-600 text-white"
                        : "text-[var(--text-secondary)]"
                    }`}
                  >
                    BM (+EN)
                  </button>
                </div>

                <button
                  type="button"
                  onClick={() => void handleClearClick()}
                  onBlur={() => {
                    if (confirmClear) {
                      if (clearTimerRef.current !== null) {
                        window.clearTimeout(clearTimerRef.current);
                      }
                      clearTimerRef.current = window.setTimeout(
                        () => setConfirmClear(false),
                        180
                      );
                    }
                  }}
                  disabled={messages.length === 0 || sending}
                  className={`inline-flex items-center gap-1 rounded-lg border px-2.5 py-1.5 text-[11px] font-semibold transition-colors disabled:opacity-40 ${
                    confirmClear
                      ? "border-rose-500 bg-rose-600 text-white shadow-sm shadow-rose-500/30 hover:bg-rose-500"
                      : "border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] text-[var(--text-secondary)] hover:border-rose-500/45 hover:text-rose-400"
                  }`}
                  title="Clear current conversation from SQLite (no archive)"
                >
                  <Trash2 className="h-3.5 w-3.5" />
                  {confirmClear ? "Confirm Clear?" : "Clear"}
                </button>

                <button
                  type="button"
                  onClick={() => void handleArchive()}
                  disabled={messages.length === 0}
                  className="inline-flex items-center gap-1 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-2.5 py-1.5 text-[11px] font-semibold text-[var(--text-secondary)] hover:border-sky-500/40 disabled:opacity-40"
                  title="Compress conversation to SSM\Database\chat_logs\*.zip & start fresh"
                >
                  <Archive className="h-3.5 w-3.5 text-sky-400" />
                  Save & Zip
                </button>

                <div className="relative">
                  <button
                    type="button"
                    onClick={() => setLogsOpen((v) => !v)}
                    className="inline-flex items-center gap-1 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-2.5 py-1.5 text-[11px] font-semibold text-[var(--text-secondary)] hover:border-amber-500/40"
                  >
                    <FolderArchive className="h-3.5 w-3.5 text-amber-400" />
                    Logs ({archives.length})
                  </button>
                  {logsOpen && (
                    <div className="surface-card absolute right-0 top-10 z-30 w-72 rounded-xl p-2 shadow-2xl">
                      <p className="px-2 py-1 text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                        Compressed Logs (chat_logs/)
                      </p>
                      {archives.length === 0 ? (
                        <p className="px-2 py-3 text-center text-[11px] text-[var(--text-muted)]">
                          No archives saved yet.
                        </p>
                      ) : (
                        <div className="max-h-48 space-y-1 overflow-y-auto">
                          {archives.map((a) => (
                            <button
                              key={a.filename}
                              type="button"
                              onClick={() => {
                                setLogsOpen(false);
                                void openWorkspaceFile(a.relative_path).catch(
                                  (e) => onNotify(String(e), true)
                                );
                              }}
                              className="flex w-full items-center justify-between rounded-lg px-2 py-1.5 text-left text-[11px] hover:bg-[var(--bg-surface-elevated)]"
                            >
                              <span className="truncate pr-2 font-mono-num text-[var(--text-primary)]">
                                {a.filename}
                              </span>
                              <ExternalLink className="h-3 w-3 shrink-0 text-sky-400" />
                            </button>
                          ))}
                        </div>
                      )}
                    </div>
                  )}
                </div>
              </>
            )}

            <button
              type="button"
              onClick={() => setIsOpen((v) => !v)}
              className="inline-flex items-center gap-1 rounded-lg border border-sky-500/35 bg-sky-500/12 px-2.5 py-1.5 text-[11px] font-semibold text-sky-400 transition-colors hover:bg-sky-500/20"
            >
              {isOpen ? "Hide" : "Show Chat"}
              <ChevronDown
                className={`h-3.5 w-3.5 transition-transform duration-300 ${
                  isOpen ? "rotate-180" : ""
                }`}
              />
            </button>
          </div>
        </div>

        {/* Smooth CSS Grid Dropdown Body */}
        <div
          className={`grid transition-[grid-template-rows,opacity] duration-300 ease-out ${
            isOpen ? "grid-rows-[1fr] opacity-100" : "grid-rows-[0fr] opacity-0"
          }`}
        >
          <div className="overflow-hidden">
            {/* Message Stream (isolated scroll — never moves outer Analytics page) */}
            <div
              ref={messagesBoxRef}
              className="scroll-region-y h-80 space-y-3 p-5 text-xs"
            >
              {messages.length === 0 && (
                <div className="flex items-start gap-2.5">
                  <div className="mt-0.5 flex h-7 w-7 shrink-0 items-center justify-center rounded-lg bg-sky-500/15 text-sky-400">
                    <Sparkles className="h-3.5 w-3.5" />
                  </div>
                  <div className="surface-elevated max-w-2xl rounded-2xl rounded-tl-sm px-4 py-3 leading-relaxed text-[var(--text-primary)]">
                    <p>{DEFAULT_GREETING_EN}</p>
                    <div className="mt-2.5 flex flex-wrap gap-1.5">
                      {quickPrompts.map((qp) => (
                        <button
                          key={qp}
                          type="button"
                          onClick={() => void handleSend(qp)}
                          className="rounded-full border border-sky-500/30 bg-sky-500/10 px-2.5 py-1 text-[10px] font-semibold text-sky-500 hover:bg-sky-500/20"
                        >
                          {qp}
                        </button>
                      ))}
                    </div>
                  </div>
                </div>
              )}

              {messages.map((m) => {
                if (m.role === "summary") {
                  return (
                    <div
                      key={m.id}
                      className="rounded-xl border border-amber-500/30 bg-amber-500/10 px-3 py-2 text-[10px] text-amber-400"
                    >
                      <strong>Compressed Context:</strong> {m.content}
                    </div>
                  );
                }

                const isUser = m.role === "user";
                return (
                  <div
                    key={m.id}
                    className={`flex items-start gap-2.5 ${
                      isUser ? "justify-end" : ""
                    }`}
                  >
                    {!isUser && (
                      <div className="mt-0.5 flex h-7 w-7 shrink-0 items-center justify-center rounded-lg bg-sky-500/15 text-sky-400">
                        <Bot className="h-3.5 w-3.5" />
                      </div>
                    )}
                    <div
                      className={`max-w-2xl rounded-2xl px-4 py-2.5 leading-relaxed ${
                        isUser
                          ? "rounded-tr-sm bg-sky-600 text-white"
                          : "surface-elevated rounded-tl-sm text-[var(--text-primary)]"
                      }`}
                    >
                      {isUser ? (
                        <p className="whitespace-pre-wrap">{m.content}</p>
                      ) : (
                        <ChatMarkdown content={m.content} testingMode={testingMode} />
                      )}
                      {!isUser && (
                        <div className="mt-2 flex items-center justify-between gap-3 border-t border-[var(--border-subtle)] pt-1.5 text-[10px] text-[var(--text-muted)]">
                          <span className="font-mono-num">
                            {testingMode
                              ? `${m.engine_used ?? activeEngine} • ${m.language.toUpperCase()}`
                              : m.language.toLowerCase() === "ms"
                                ? "BM"
                                : m.language.toUpperCase()}
                          </span>
                        </div>
                      )}
                    </div>
                  </div>
                );
              })}

              {sending && (
                <div className="flex items-start gap-2.5">
                  <div className="mt-0.5 flex h-7 w-7 shrink-0 items-center justify-center rounded-lg bg-emerald-500/15 text-emerald-400">
                    <Sparkles className="h-3.5 w-3.5 animate-pulse" />
                  </div>
                  <div className="relative overflow-hidden rounded-2xl rounded-tl-sm border border-sky-500/35 bg-[var(--bg-surface-elevated)] px-4 py-2.5 text-[var(--text-secondary)]">
                    <div
                      className="animate-aurora pointer-events-none absolute inset-0 opacity-25"
                      style={{ background: "var(--aurora-gradient)" }}
                    />
                    <span className="relative">
                      {language === "ms"
                        ? "Sedang berfikir & menganalisis konteks SSM..."
                        : "Thinking & analyzing pre-computed SSM context..."}
                    </span>
                  </div>
                </div>
              )}
            </div>

            {/* Input Bar with Live Dictation Indicator & 10s Pie-Timer Send Button */}
            <div className="border-t border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)]/60 p-3.5">
              {(listening || isTimerActive) && (
                <div className="mb-2 flex flex-wrap items-center gap-2">
                  {listening && (
                    <div className="inline-flex items-center gap-2 rounded-full border border-rose-500/40 bg-rose-500/12 px-3 py-1 text-[10px] font-semibold text-rose-400">
                      <span className="flex h-3 items-end gap-0.5">
                        <span className="animate-mic-eq-1 h-3 w-0.5 rounded-full bg-rose-400" />
                        <span className="animate-mic-eq-2 h-3 w-0.5 rounded-full bg-rose-400" />
                        <span className="animate-mic-eq-3 h-3 w-0.5 rounded-full bg-rose-400" />
                      </span>
                      {language === "ms"
                        ? "Mendengar secara langsung ke kotak teks..."
                        : "Listening live into prompt box..."}
                    </div>
                  )}
                  {isTimerActive && (
                    <div className="font-mono-num inline-flex items-center gap-2 rounded-full border border-emerald-500/35 bg-emerald-500/12 px-2.5 py-1 text-[10px] font-semibold text-emerald-400">
                      <span>
                        Auto-sending in {autoSendSecsLeft}s — click text box to edit & cancel
                      </span>
                      <button
                        type="button"
                        onClick={cancelAutoSendForManualEdit}
                        className="rounded px-1.5 py-0.5 text-[10px] font-semibold text-rose-300 underline decoration-rose-400/60 hover:bg-rose-500/15"
                      >
                        Cancel
                      </button>
                    </div>
                  )}
                </div>
              )}

              <div className="flex items-end gap-2">
                <button
                  type="button"
                  disabled={sending}
                  onClick={toggleMic}
                  className={`relative flex h-10 w-10 shrink-0 items-center justify-center rounded-xl border transition-all ${
                    listening
                      ? "border-rose-400 bg-rose-600 text-white shadow-lg shadow-rose-500/40"
                      : "border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-secondary)] hover:border-sky-500/50 hover:text-sky-400"
                  }`}
                  title={
                    listening
                      ? "Stop live dictation"
                      : "Start real-time dictation (auto-sends after 10s silence)"
                  }
                >
                  {listening && (
                    <>
                      <span className="animate-mic-sonar pointer-events-none absolute inset-0 rounded-xl border-2 border-rose-400" />
                      <span
                        className="animate-mic-sonar pointer-events-none absolute inset-0 rounded-xl border border-rose-300"
                        style={{ animationDelay: "0.55s" }}
                      />
                    </>
                  )}
                  {listening ? (
                    <MicOff className="relative h-4 w-4 animate-pulse" />
                  ) : (
                    <Mic className="relative h-4 w-4" />
                  )}
                </button>

                <textarea
                  rows={1}
                  value={prompt}
                  onMouseDown={cancelAutoSendForManualEdit}
                  onFocus={cancelAutoSendForManualEdit}
                  onChange={(e) => {
                    const val = e.target.value;
                    setPrompt(val);
                    latestPromptRef.current = val;
                    basePromptRef.current = val;
                    lastSpokenNormRef.current = val.trim().toLowerCase();
                    if (timerActive) {
                      clearAutoSendTimer();
                    }
                  }}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" && !e.shiftKey) {
                      e.preventDefault();
                      void handleSend();
                    }
                  }}
                  placeholder={
                    listening
                      ? language === "ms"
                        ? "Bercakap sekarang — auto-hantar selepas 10s senyap..."
                        : "Speak now — auto-sends after 10s silence..."
                      : language === "ms"
                        ? "Sembang santai atau tanya ramalan hasil, aliran tunai & TCC... (Enter hantar)"
                        : "Chat casually or ask for forecasts, cashflow & TCC status... (Enter to send)"
                  }
                  className={`max-h-28 flex-1 resize-none rounded-xl border bg-[var(--bg-surface)] px-3.5 py-2.5 text-xs text-[var(--text-primary)] outline-none transition-colors ${
                    listening
                      ? "border-rose-500/60 ring-1 ring-rose-500/25"
                      : "border-[var(--border-subtle)] focus:border-sky-500"
                  }`}
                />

                {/* Send Button with Revolving Green Pie-Chart Timer during voice silence */}
                <button
                  type="button"
                  disabled={sending || !prompt.trim()}
                  onClick={() => void handleSend()}
                  className={`relative inline-flex h-10 shrink-0 items-center gap-1.5 overflow-hidden rounded-xl px-4 text-xs font-semibold text-white transition-colors disabled:opacity-40 ${
                    isTimerActive ? "bg-sky-700" : "bg-sky-600 hover:bg-sky-500"
                  }`}
                  title={
                    isTimerActive
                      ? `Auto-sending in ${autoSendSecsLeft}s — click to send immediately`
                      : "Send prompt"
                  }
                >
                  {isTimerActive && (
                    <span
                      aria-hidden="true"
                      className="pointer-events-none absolute inset-0"
                      style={{
                        background: `conic-gradient(from 0deg, rgba(16,185,129,0.92) 0deg ${pieDeg}deg, rgba(2,132,199,0.92) ${pieDeg}deg 360deg)`,
                      }}
                    />
                  )}
                  <span className="relative z-10 inline-flex items-center gap-1.5">
                    {!isTimerActive && <Send className="h-3.5 w-3.5" />}
                    <span>{isTimerActive ? `Send ${autoSendSecsLeft}s` : "Send"}</span>
                  </span>
                </button>
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
};
