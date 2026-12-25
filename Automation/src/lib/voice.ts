interface SpeechRecognitionResultLike {
  isFinal: boolean;
  0: { transcript: string };
}

interface SpeechRecognitionEventLike {
  resultIndex: number;
  results: {
    length: number;
    [index: number]: SpeechRecognitionResultLike;
  };
}

interface MinimalSpeechRecognition {
  lang: string;
  continuous: boolean;
  interimResults: boolean;
  maxAlternatives: number;
  onresult: ((e: SpeechRecognitionEventLike) => void) | null;
  onerror: ((e: { error: string }) => void) | null;
  onend: (() => void) | null;
  start: () => void;
  stop: () => void;
}

type SpeechRecognitionCtor = new () => MinimalSpeechRecognition;

function getSpeechCtor(): SpeechRecognitionCtor | null {
  const w = window as unknown as {
    SpeechRecognition?: SpeechRecognitionCtor;
    webkitSpeechRecognition?: SpeechRecognitionCtor;
  };
  return w.SpeechRecognition ?? w.webkitSpeechRecognition ?? null;
}

const MALAY_KEYWORDS = new Set([
  "berapa", "untung", "aliran", "tunai", "cukai", "ramalan", "pelanggan",
  "invois", "sebut", "harga", "aset", "saya", "tolong", "bagaimana", "apa",
  "khabar", "sihat", "cuaca", "terima", "kasih", "selamat", "pagi", "petang",
  "malam", "hai", "macam", "mana", "jumlah", "bayaran", "bulan", "tahun",
  "pendapatan", "perbelanjaan", "baki", "ringkasan", "semak", "tunjuk",
  "kewangan", "modal", "jual",
]);

export function detectLanguageFromText(text: string): "ms" | "en" {
  const tokens = text
    .toLowerCase()
    .split(/\s+/)
    .map((w) => w.replace(/[^a-z]/g, ""));
  return tokens.some((t) => MALAY_KEYWORDS.has(t)) ? "ms" : "en";
}

export interface RealtimeDictationCallbacks {
  onUpdate: (
    committedText: string,
    interimText: string,
    detectedLang: "en" | "ms"
  ) => void;
  onError: (msg: string) => void;
  onEnd: () => void;
}

/**
 * Lightweight browser Web Speech API live dictation straight into the prompt input.
 * Streams interim words and replaces them with finalized self-corrected text in real time.
 */
export function startRealtimeDictation(
  lang: "en" | "ms",
  callbacks: RealtimeDictationCallbacks
): { stop: () => void } | null {
  const Ctor = getSpeechCtor();
  if (!Ctor) {
    callbacks.onError(
      "Live dictation isn't available in this WebView. Tip: click the text box and press Win + H for Windows built-in voice typing."
    );
    return null;
  }

  const rec = new Ctor();
  rec.lang = lang === "ms" ? "ms-MY" : "en-MY";
  rec.continuous = true;
  rec.interimResults = true;
  rec.maxAlternatives = 1;

  rec.onresult = (ev) => {
    let committed = "";
    let interim = "";
    for (let i = 0; i < ev.results.length; i++) {
      const res = ev.results[i];
      const chunk = res[0]?.transcript ?? "";
      if (res.isFinal) {
        committed += chunk;
      } else {
        interim += chunk;
      }
    }
    const combined = `${committed} ${interim}`.trim();
    const detected =
      lang === "ms" ? "ms" : detectLanguageFromText(combined || "");
    callbacks.onUpdate(committed.trim(), interim.trim(), detected);
  };

  rec.onerror = (ev) => {
    if (ev.error === "no-speech" || ev.error === "aborted") return;
    if (ev.error === "not-allowed" || ev.error === "service-not-allowed") {
      callbacks.onError(
        "Microphone access blocked. Allow mic permission or press Win + H inside the prompt box."
      );
      return;
    }
    if (ev.error === "network") {
      callbacks.onError(
        "Speech service unavailable offline. Press Win + H inside the prompt box for Windows dictation."
      );
      return;
    }
    callbacks.onError(`Dictation error: ${ev.error}`);
  };

  rec.onend = () => {
    callbacks.onEnd();
  };

  try {
    rec.start();
  } catch (err) {
    callbacks.onError(
      err instanceof Error ? err.message : "Could not start live dictation."
    );
    return null;
  }

  return {
    stop: () => {
      try {
        rec.stop();
      } catch {
        // Ignore already stopped
      }
    },
  };
}
