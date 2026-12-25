/**
 * weatherScene.ts
 * Live weather + local-time resolver for the city window scenery.
 * Uses the free, key-less Open-Meteo APIs with a 15 minute localStorage cache
 * and a graceful offline fallback to the local system clock.
 */

export type ResolvedTime = "morning" | "day" | "evening" | "night";
export type ResolvedWeather = "clear" | "hot" | "cloudy" | "rain" | "thunder";

export interface LiveWeatherState {
  resolvedTime: ResolvedTime;
  resolvedWeather: ResolvedWeather;
  temperatureC: number | null;
  localTimeStr: string;
  timezone: string;
  conditionLabel: string;
  isLive: boolean;
}

export interface PresetCity {
  name: string;
  country: string;
  latitude: number;
  longitude: number;
}

export interface CityLocation {
  name: string;
  country: string;
  latitude: number;
  longitude: number;
}

export const PRESET_CITIES: PresetCity[] = [
  { name: "Shah Alam", country: "Malaysia", latitude: 3.0733, longitude: 101.5185 },
  { name: "Parit Raja", country: "Malaysia", latitude: 1.8681, longitude: 103.1124 },
  { name: "Kuala Lumpur", country: "Malaysia", latitude: 3.139, longitude: 101.6869 },
  { name: "Penang", country: "Malaysia", latitude: 5.4141, longitude: 100.3288 },
  { name: "Johor Bahru", country: "Malaysia", latitude: 1.4927, longitude: 103.7414 },
  { name: "Singapore", country: "Singapore", latitude: 1.3521, longitude: 103.8198 },
  { name: "Tokyo", country: "Japan", latitude: 35.6762, longitude: 139.6503 },
  { name: "London", country: "United Kingdom", latitude: 51.5072, longitude: -0.1276 },
];

const CACHE_TTL_MS = 15 * 60 * 1000;
const STALE_MAX_MS = 6 * 60 * 60 * 1000;
const FETCH_TIMEOUT_MS = 8000;
const HOT_THRESHOLD_C = 33.5;

/* ------------------------------------------------------------------ */
/* Helpers                                                             */
/* ------------------------------------------------------------------ */

async function fetchJson(url: string, timeoutMs = FETCH_TIMEOUT_MS): Promise<unknown> {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), timeoutMs);
  try {
    const res = await fetch(url, { signal: controller.signal });
    if (!res.ok) throw new Error(`HTTP ${res.status}`);
    return await res.json();
  } finally {
    clearTimeout(timer);
  }
}

export function hourToTimeOfDay(hour: number): ResolvedTime {
  const h = ((Math.floor(hour) % 24) + 24) % 24;
  if (h >= 5 && h <= 9) return "morning";
  if (h >= 10 && h <= 16) return "day";
  if (h >= 17 && h <= 19) return "evening";
  return "night";
}

export function mapWeatherCode(code: number | null | undefined, temperatureC: number | null): ResolvedWeather {
  if (code == null || Number.isNaN(code)) return "clear";
  if (code === 95 || code === 96 || code === 99) return "thunder";
  if ((code >= 51 && code <= 69) || (code >= 80 && code <= 84)) return "rain";
  if (code === 2 || code === 3 || code === 45 || code === 48) return "cloudy";
  if (code === 0 || code === 1) {
    return temperatureC != null && temperatureC >= HOT_THRESHOLD_C ? "hot" : "clear";
  }
  // Snow and other precipitation types render as an overcast sky.
  if (code >= 70) return "cloudy";
  return "clear";
}

export function describeWeatherCode(code: number | null | undefined): string {
  switch (code) {
    case 0: return "Clear sky";
    case 1: return "Mainly clear";
    case 2: return "Partly cloudy";
    case 3: return "Overcast";
    case 45:
    case 48: return "Fog";
    case 51:
    case 53:
    case 55: return "Drizzle";
    case 56:
    case 57: return "Freezing drizzle";
    case 61: return "Light rain";
    case 63: return "Rain";
    case 65: return "Heavy rain";
    case 66:
    case 67: return "Freezing rain";
    case 71:
    case 73:
    case 75:
    case 77: return "Snow";
    case 80:
    case 81:
    case 82: return "Rain showers";
    case 85:
    case 86: return "Snow showers";
    case 95: return "Thunderstorm";
    case 96:
    case 99: return "Thunderstorm with hail";
    default: return "Clear sky";
  }
}

function systemTimezone(): string {
  try {
    return Intl.DateTimeFormat().resolvedOptions().timeZone || "local";
  } catch {
    return "local";
  }
}

function pad(n: number): string {
  return n < 10 ? `0${n}` : String(n);
}

/** Parse Open-Meteo's naive local "YYYY-MM-DDTHH:MM" into a pseudo-UTC epoch. */
function parseNaiveLocal(s: string): number | null {
  const m = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})/.exec(s);
  if (!m) return null;
  return Date.UTC(+m[1], +m[2] - 1, +m[3], +m[4], +m[5]);
}

function offlineState(): LiveWeatherState {
  const now = new Date();
  return {
    resolvedTime: hourToTimeOfDay(now.getHours()),
    resolvedWeather: "clear",
    temperatureC: null,
    localTimeStr: `${pad(now.getHours())}:${pad(now.getMinutes())}`,
    timezone: systemTimezone(),
    conditionLabel: "Offline (local clock)",
    isLive: false,
  };
}

interface CachedWeather {
  ts: number;
  time: string; // naive local time at fetch
  timezone: string;
  temperature: number | null;
  code: number | null;
}

function cacheKey(lat: number, lon: number): string {
  return `ssm.weatherScene.v1:${lat.toFixed(2)},${lon.toFixed(2)}`;
}

function readCache(lat: number, lon: number): CachedWeather | null {
  try {
    const raw = localStorage.getItem(cacheKey(lat, lon));
    if (!raw) return null;
    const parsed = JSON.parse(raw) as CachedWeather;
    if (typeof parsed?.ts !== "number" || typeof parsed.time !== "string") return null;
    return parsed;
  } catch {
    return null;
  }
}

function writeCache(lat: number, lon: number, data: CachedWeather) {
  try {
    localStorage.setItem(cacheKey(lat, lon), JSON.stringify(data));
  } catch {
    /* storage unavailable or full — ignore */
  }
}

function stateFromCache(c: CachedWeather, isLive: boolean): LiveWeatherState | null {
  const base = parseNaiveLocal(c.time);
  if (base == null) return null;
  // Advance the stored city-local time by the time elapsed since it was fetched.
  const local = new Date(base + Math.max(0, Date.now() - c.ts));
  const hour = local.getUTCHours();
  return {
    resolvedTime: hourToTimeOfDay(hour),
    resolvedWeather: mapWeatherCode(c.code, c.temperature),
    temperatureC: c.temperature,
    localTimeStr: `${pad(hour)}:${pad(local.getUTCMinutes())}`,
    timezone: c.timezone,
    conditionLabel: describeWeatherCode(c.code),
    isLive,
  };
}

/* ------------------------------------------------------------------ */
/* Public API                                                          */
/* ------------------------------------------------------------------ */

export async function searchCityLocation(query: string): Promise<CityLocation[]> {
  const q = query.trim();
  if (q.length < 2) return [];
  const lower = q.toLowerCase();
  const presetMatches: CityLocation[] = PRESET_CITIES.filter((c) => c.name.toLowerCase().includes(lower)).map(
    (c) => ({ name: c.name, country: c.country, latitude: c.latitude, longitude: c.longitude }),
  );
  try {
    const url = `https://geocoding-api.open-meteo.com/v1/search?name=${encodeURIComponent(q)}&count=5&language=en&format=json`;
    const data = (await fetchJson(url)) as {
      results?: Array<{ name?: string; country?: string; latitude?: number; longitude?: number }>;
    };
    const remote: CityLocation[] = (data.results ?? [])
      .filter((r) => typeof r.latitude === "number" && typeof r.longitude === "number" && r.name)
      .map((r) => ({
        name: r.name as string,
        country: r.country ?? "",
        latitude: r.latitude as number,
        longitude: r.longitude as number,
      }));
    return remote.length > 0 ? remote : presetMatches;
  } catch {
    // Offline / timeout: fall back to matching preset cities.
    return presetMatches;
  }
}

export async function fetchLiveWeatherAndTime(lat: number, lon: number): Promise<LiveWeatherState> {
  const cached = readCache(lat, lon);
  if (cached && Date.now() - cached.ts < CACHE_TTL_MS) {
    const s = stateFromCache(cached, true);
    if (s) return s;
  }

  try {
    const url =
      `https://api.open-meteo.com/v1/forecast?latitude=${encodeURIComponent(String(lat))}` +
      `&longitude=${encodeURIComponent(String(lon))}` +
      `&current=temperature_2m,weather_code,is_day,cloud_cover&timezone=auto`;
    const data = (await fetchJson(url)) as {
      timezone?: string;
      current?: { time?: string; temperature_2m?: number; weather_code?: number };
    };
    const cur = data.current;
    if (!cur || typeof cur.time !== "string") throw new Error("Malformed weather response");
    const entry: CachedWeather = {
      ts: Date.now(),
      time: cur.time,
      timezone: data.timezone ?? systemTimezone(),
      temperature: typeof cur.temperature_2m === "number" ? cur.temperature_2m : null,
      code: typeof cur.weather_code === "number" ? cur.weather_code : null,
    };
    writeCache(lat, lon, entry);
    const s = stateFromCache(entry, true);
    if (s) return s;
    throw new Error("Unparseable time");
  } catch {
    if (cached && Date.now() - cached.ts < STALE_MAX_MS) {
      const s = stateFromCache(cached, false);
      if (s) return s;
    }
    return offlineState();
  }
}
