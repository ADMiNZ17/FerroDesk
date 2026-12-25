import { useEffect, useMemo, useRef, useState } from "react";
import type { CSSProperties } from "react";
import type { CurtainColor, OfficeLighting, ThemeMode, WindowSceneryPrefs, WindowTint } from "../types/app";
import {
  fetchLiveWeatherAndTime,
  hourToTimeOfDay,
  type LiveWeatherState,
  type ResolvedTime,
  type ResolvedWeather,
} from "../lib/weatherScene";

export interface CityWindowSceneryProps {
  scenery: WindowSceneryPrefs;
  reducedMotion?: boolean;
  theme: ThemeMode;
}

/* ================================================================== */
/* Canvas engine: clouds, rain, lightning, sunbeams                    */
/* (Unrealistic road car simulation removed per user request.)         */
/* ================================================================== */

interface Engine {
  setTarget(time: ResolvedTime, weather: ResolvedWeather): void;
  setReduced(reduced: boolean): void;
  destroy(): void;
}

const clamp = (v: number, a: number, b: number) => Math.min(b, Math.max(a, v));
const lerp = (a: number, b: number, k: number) => a + (b - a) * k;

function mulberry32(seed: number) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function makeSprite(w: number, h: number, draw: (c: CanvasRenderingContext2D) => void): HTMLCanvasElement {
  const c = document.createElement("canvas");
  c.width = w;
  c.height = h;
  const g = c.getContext("2d");
  if (g) draw(g);
  return c;
}

function makeGlow(size: number, stops: Array<[number, string]>): HTMLCanvasElement {
  return makeSprite(size, size, (g) => {
    const r = size / 2;
    const grad = g.createRadialGradient(r, r, 0, r, r, r);
    stops.forEach(([o, col]) => grad.addColorStop(o, col));
    g.fillStyle = grad;
    g.fillRect(0, 0, size, size);
  });
}

function makeCloud(seed: number, rgb: string): HTMLCanvasElement {
  const rnd = mulberry32(seed);
  return makeSprite(400, 170, (g) => {
    const puffs = 16;
    for (let i = 0; i < puffs; i++) {
      const u = (i + rnd() * 0.8) / puffs; // 0..1 along the cloud
      const edge = Math.sin(u * Math.PI); // taller in the middle
      const r = 22 + edge * 38 * (0.6 + rnd() * 0.6);
      const cx = 40 + u * 320;
      const cy = 112 - edge * 26 * rnd() - r * 0.25;
      const grad = g.createRadialGradient(cx, cy, 0, cx, cy, r);
      grad.addColorStop(0, `rgba(${rgb},0.42)`);
      grad.addColorStop(0.55, `rgba(${rgb},0.2)`);
      grad.addColorStop(1, `rgba(${rgb},0)`);
      g.fillStyle = grad;
      g.fillRect(cx - r, cy - r, r * 2, r * 2);
    }
  });
}

interface CloudP {
  x: number;
  yf: number;
  s: number;
  v: number;
  variant: number;
  a: number;
  th: number;
}
interface Bead {
  x: number;
  y: number;
  r: number;
  th: number;
  a: number;
  sliding: boolean;
  v: number;
  remaining: number;
  wait: number;
  trailY: number;
  trailA: number;
}
interface Drop {
  x: number;
  y: number;
  len: number;
  v: number;
  a: number;
}

function createEngine(canvas: HTMLCanvasElement): Engine {
  const ctx = canvas.getContext("2d");
  if (!ctx) return { setTarget() {}, setReduced() {}, destroy() {} };
  const g: CanvasRenderingContext2D = ctx;

  // --- sprites -------------------------------------------------------
  const sprSun = makeGlow(256, [
    [0, "rgba(255,236,190,0.9)"],
    [0.25, "rgba(255,206,130,0.35)"],
    [1, "rgba(255,190,110,0)"],
  ]);
  const sprBead = makeSprite(48, 48, (c) => {
    const r = 24;
    const body = c.createRadialGradient(r, r + 3, 2, r, r, r - 2);
    body.addColorStop(0, "rgba(210,225,245,0.16)");
    body.addColorStop(0.75, "rgba(30,45,70,0.28)");
    body.addColorStop(1, "rgba(10,20,36,0.5)");
    c.fillStyle = body;
    c.beginPath();
    c.arc(r, r, r - 3, 0, Math.PI * 2);
    c.fill();
    c.strokeStyle = "rgba(235,245,255,0.45)";
    c.lineWidth = 1.5;
    c.beginPath();
    c.arc(r, r, r - 3.5, Math.PI * 0.05, Math.PI * 0.95);
    c.stroke();
    const hl = c.createRadialGradient(r - 7, r - 8, 0, r - 7, r - 8, 9);
    hl.addColorStop(0, "rgba(255,255,255,0.95)");
    hl.addColorStop(1, "rgba(255,255,255,0)");
    c.fillStyle = hl;
    c.fillRect(0, 0, 48, 48);
  });
  const cloudSprites = {
    light: [11, 23, 37].map((s) => makeCloud(s, "255,255,255")),
    warm: [11, 23, 37].map((s) => makeCloud(s, "255,196,150")),
    dark: [11, 23, 37].map((s) => makeCloud(s, "62,72,88")),
  };

  // --- state ---------------------------------------------------------
  let W = 0;
  let H = 0;
  let dpr = 1;
  let t = 0;
  let raf = 0;
  let last = 0;
  let reduced = false;
  let destroyed = false;
  let first = true;
  let tgtTime: ResolvedTime = "day";
  let tgtWeather: ResolvedWeather = "clear";

  // smoothed scene parameters (cur) and their targets (tg)
  const cur = { light: 1, warm: 0, cloudAmt: 0.4, dark: 0, rain: 0, thunder: 0, sun: 0, heat: 0, sunX: 0.75 };
  const tg = { ...cur };

  const clouds: CloudP[] = [];
  const beads: Bead[] = [];
  const drops: Drop[] = [];
  let nextBolt = 6;
  let boltStart = -10;
  let boltX = 0.5;
  let boltPath: Array<[number, number]> = [];

  function computeTargets() {
    const tm = tgtTime;
    const wx = tgtWeather;
    tg.light = tm === "day" ? 1 : tm === "morning" ? 0.62 : tm === "evening" ? 0.4 : 0;
    tg.warm = tm === "evening" ? 1 : tm === "morning" ? 0.55 : 0;
    tg.cloudAmt = wx === "hot" ? 0.22 : wx === "clear" ? 0.42 : 1;
    tg.dark = wx === "thunder" ? 0.95 : wx === "rain" ? 0.75 : wx === "cloudy" ? 0.42 : 0;
    tg.rain = wx === "thunder" ? 1 : wx === "rain" ? 0.8 : 0;
    tg.thunder = wx === "thunder" ? 1 : 0;
    const clearSky = wx === "clear" || wx === "hot";
    tg.sun = !clearSky || tm === "night" ? 0 : wx === "hot" ? (tm === "day" ? 1 : 0.85) : tm === "day" ? 0.4 : 0.85;
    tg.heat = wx === "hot" && tm !== "night" ? 1 : 0;
    tg.sunX = tm === "morning" ? 0.2 : tm === "evening" ? 0.84 : 0.72;
  }

  function buildClouds() {
    clouds.length = 0;
    const rnd = mulberry32(7);
    const layers = [
      { n: 8, y0: 0.0, y1: 0.16, s0: 1.4, s1: 2.2, v0: 3, v1: 6, a: 0.55 },
      { n: 8, y0: 0.05, y1: 0.24, s0: 0.9, s1: 1.5, v0: 6, v1: 11, a: 0.8 },
      { n: 8, y0: 0.1, y1: 0.32, s0: 0.5, s1: 0.9, v0: 10, v1: 18, a: 0.9 },
    ];
    layers.forEach((ly) => {
      for (let i = 0; i < ly.n; i++) {
        const s = (ly.s0 + rnd() * (ly.s1 - ly.s0)) * clamp(W / 1400, 0.6, 1.6);
        clouds.push({
          x: rnd() * (W + 400 * s) - 400 * s,
          yf: ly.y0 + rnd() * (ly.y1 - ly.y0),
          s,
          v: ly.v0 + rnd() * (ly.v1 - ly.v0),
          variant: Math.floor(rnd() * 3),
          a: ly.a,
          th: rnd(),
        });
      }
    });
  }

  function buildRain() {
    drops.length = 0;
    beads.length = 0;
    const rnd = mulberry32(99);
    const nd = clamp(Math.round((W * H) / 5500), 80, 320);
    for (let i = 0; i < nd; i++) {
      drops.push({
        x: rnd() * (W + 200) - 100,
        y: rnd() * H,
        len: 10 + rnd() * 18,
        v: 520 + rnd() * 420,
        a: 0.18 + rnd() * 0.3,
      });
    }
    const nb = clamp(Math.round((W * H) / 14000), 40, 130);
    for (let i = 0; i < nb; i++) {
      const r = 1.6 + Math.pow(rnd(), 2) * 5.2;
      beads.push({
        x: rnd() * W,
        y: rnd() * H,
        r,
        th: rnd(),
        a: 0,
        sliding: false,
        v: 0,
        remaining: 0,
        wait: rnd() * 12,
        trailY: 0,
        trailA: 0,
      });
    }
  }

  function resize() {
    const rect = canvas.getBoundingClientRect();
    const w = Math.max(1, Math.round(rect.width));
    const h = Math.max(1, Math.round(rect.height));
    if (w === W && h === H) return;
    W = w;
    H = h;
    dpr = 1;
    canvas.width = Math.round(W * dpr);
    canvas.height = Math.round(H * dpr);
    buildClouds();
    buildRain();
    if (reduced || !raf) frame(0);
  }

  // --- simulation ----------------------------------------------------
  function updateParams(dt: number, snap: boolean) {
    const k = snap ? 1 : 1 - Math.exp(-dt * 1.1);
    (Object.keys(cur) as Array<keyof typeof cur>).forEach((key) => {
      cur[key] = lerp(cur[key], tg[key], k);
    });
  }

  function updateClouds(dt: number) {
    for (const c of clouds) {
      c.x += c.v * dt * (1 + cur.dark * 0.8);
      const wpx = 400 * c.s;
      if (c.x > W + 20) c.x = -wpx - 20;
    }
  }

  function updateRain(dt: number) {
    const wind = 0.2;
    const active = Math.floor(drops.length * cur.rain);
    for (let i = 0; i < drops.length; i++) {
      const d = drops[i];
      d.y += d.v * dt;
      d.x += d.v * wind * dt;
      if (d.y > H + 20) {
        d.y = -d.len;
        d.x = Math.random() * (W + 200) - 100;
      }
      if (d.x > W + 100) d.x -= W + 200;
    }
    void active;
    for (const b of beads) {
      const want = b.th < cur.rain ? 1 : 0;
      b.a = lerp(b.a, want, 1 - Math.exp(-dt * (want ? 0.7 : 0.5)));
      b.trailA = Math.max(0, b.trailA - dt * 0.05);
      if (b.a < 0.02) continue;
      if (b.sliding) {
        const stutter = 0.55 + 0.45 * Math.sin(t * 2.3 + b.x);
        const dy = b.v * stutter * dt;
        b.y += dy;
        b.remaining -= dy;
        if (b.remaining <= 0) {
          b.sliding = false;
          b.wait = 3 + Math.random() * 14;
        }
        if (b.y > H + 10) {
          b.y = -4;
          b.trailY = -4;
          b.x = Math.random() * W;
          b.sliding = false;
          b.wait = 2 + Math.random() * 8;
        }
      } else {
        b.wait -= dt;
        if (b.wait <= 0 && b.r > 2.4) {
          b.sliding = true;
          b.v = 16 + Math.random() * 38;
          b.remaining = 40 + Math.random() * 170;
          b.trailY = b.y;
          b.trailA = 0.22;
        }
      }
    }
  }

  function updateLightning() {
    if (cur.thunder > 0.5 && t >= nextBolt) {
      boltStart = t;
      nextBolt = t + 6 + Math.random() * 11;
      boltX = 0.12 + Math.random() * 0.76;
      boltPath = [];
      let x = boltX * W;
      for (let y = 0; y <= H * 0.42; y += H * 0.035) {
        boltPath.push([x, y]);
        x += (Math.random() - 0.5) * 34;
      }
    }
  }

  function flashIntensity(): number {
    const dt = t - boltStart;
    if (dt < 0 || dt > 1.6) return 0;
    const pulse = (t0: number, peak: number) => {
      const d = dt - t0;
      if (d < 0) return 0;
      return peak * Math.min(1, d / 0.05) * Math.exp(-d / 0.14);
    };
    return clamp(pulse(0, 0.9) + pulse(0.22, 0.6) + pulse(0.48, 0.3), 0, 1) * cur.thunder;
  }

  // --- drawing -------------------------------------------------------
  function drawClouds() {
    const nightDim = 0.3 + 0.7 * cur.light;
    const darkEff = clamp(cur.dark + (1 - cur.light) * 0.85, 0, 1);
    const warmEff = cur.warm * (1 - darkEff);
    const lightEff = (1 - darkEff) * (1 - cur.warm);
    for (const c of clouds) {
      const vis = clamp((cur.cloudAmt + 0.1 - c.th) * 4, 0, 1);
      if (vis <= 0.01) continue;
      const wpx = 400 * c.s;
      const hpx = 170 * c.s;
      const y = c.yf * H - hpx * 0.4 + Math.sin(t * 0.07 + c.th * 9) * 3;
      if (c.x > W || c.x + wpx < 0) continue;
      const base = c.a * vis * (0.5 + 0.5 * cur.cloudAmt);
      if (lightEff > 0.02) {
        g.globalAlpha = base * lightEff * nightDim;
        g.drawImage(cloudSprites.light[c.variant], c.x, y, wpx, hpx);
      }
      if (warmEff > 0.02) {
        g.globalAlpha = base * warmEff * nightDim;
        g.drawImage(cloudSprites.warm[c.variant], c.x, y, wpx, hpx);
      }
      if (darkEff > 0.02) {
        g.globalAlpha = base * darkEff * (0.55 + 0.45 * cur.dark + 0.25);
        g.drawImage(cloudSprites.dark[c.variant], c.x, y, wpx, hpx);
      }
    }
    g.globalAlpha = 1;
    if (cur.dark > 0.02) {
      const grad = g.createLinearGradient(0, 0, 0, H * 0.5);
      grad.addColorStop(0, `rgba(38,46,60,${0.34 * cur.dark})`);
      grad.addColorStop(1, "rgba(38,46,60,0)");
      g.fillStyle = grad;
      g.fillRect(0, 0, W, H * 0.5);
    }
  }

  function drawSun() {
    if (cur.sun < 0.02) return;
    const sx = cur.sunX * W;
    const sy = H * 0.3;
    const pulse = 1 + 0.06 * Math.sin(t * 0.8);
    g.globalCompositeOperation = "lighter";
    const r = H * 0.62 * pulse;
    g.globalAlpha = 0.34 * cur.sun;
    g.drawImage(sprSun, sx - r, sy - r, r * 2, r * 2);
    // soft god-rays fanning from the sun
    const rays = 5;
    for (let i = 0; i < rays; i++) {
      const ang = Math.PI / 2 + (i - (rays - 1) / 2) * 0.2 + Math.sin(t * 0.15 + i) * 0.02;
      const len = H * 1.1;
      const half = 0.045 + (i % 2) * 0.02;
      const ox = sx;
      const oy = sy - H * 0.2;
      const x1 = ox + Math.cos(ang - half) * len;
      const y1 = oy + Math.sin(ang - half) * len;
      const x2 = ox + Math.cos(ang + half) * len;
      const y2 = oy + Math.sin(ang + half) * len;
      const grad = g.createLinearGradient(ox, oy, (x1 + x2) / 2, (y1 + y2) / 2);
      const a = 0.09 * cur.sun * (0.7 + 0.3 * Math.sin(t * 0.5 + i * 1.7));
      grad.addColorStop(0, `rgba(255,222,160,${a})`);
      grad.addColorStop(1, "rgba(255,222,160,0)");
      g.globalAlpha = 1;
      g.fillStyle = grad;
      g.beginPath();
      g.moveTo(ox, oy);
      g.lineTo(x1, y1);
      g.lineTo(x2, y2);
      g.closePath();
      g.fill();
    }
    g.globalAlpha = 1;
    g.globalCompositeOperation = "source-over";
  }

  function drawLightning() {
    const f = flashIntensity();
    if (f < 0.01) return;
    g.globalCompositeOperation = "lighter";
    g.fillStyle = `rgba(190,206,255,${0.13 * f})`;
    g.fillRect(0, 0, W, H);
    const cx = boltX * W;
    const cy = H * 0.12;
    const r = H * 0.7;
    const grad = g.createRadialGradient(cx, cy, 0, cx, cy, r);
    grad.addColorStop(0, `rgba(205,218,255,${0.3 * f})`);
    grad.addColorStop(1, "rgba(205,218,255,0)");
    g.fillStyle = grad;
    g.fillRect(0, 0, W, H);
    if (boltPath.length > 1) {
      g.strokeStyle = `rgba(225,232,255,${0.22 * f})`;
      g.lineWidth = 1.6;
      g.shadowColor = "rgba(190,206,255,0.8)";
      g.shadowBlur = 14;
      g.beginPath();
      boltPath.forEach(([x, y], i) => (i ? g.lineTo(x, y) : g.moveTo(x, y)));
      g.stroke();
      g.shadowBlur = 0;
    }
    g.globalCompositeOperation = "source-over";
  }

  function drawHeat() {
    if (cur.heat < 0.02) return;
    const top = H * 0.72;
    g.strokeStyle = `rgba(255,238,200,${0.05 * cur.heat})`;
    g.lineWidth = 2;
    for (let i = 0; i < 9; i++) {
      const y = top + (i / 8) * H * 0.07;
      g.beginPath();
      for (let x = 0; x <= W; x += 28) {
        const yy = y + Math.sin(x * 0.02 + t * 1.4 + i * 1.3) * 2.4;
        if (x === 0) g.moveTo(x, yy);
        else g.lineTo(x, yy);
      }
      g.stroke();
    }
  }

  function drawRain() {
    if (cur.rain < 0.02) return;
    // wind-blown falling streaks
    const active = Math.floor(drops.length * cur.rain);
    g.lineWidth = 1;
    g.lineCap = "round";
    for (let bucket = 0; bucket < 3; bucket++) {
      g.strokeStyle = `rgba(205,220,240,${(0.14 + bucket * 0.1) * cur.rain})`;
      g.beginPath();
      for (let i = bucket; i < active; i += 3) {
        const d = drops[i];
        g.moveTo(d.x, d.y);
        g.lineTo(d.x - d.len * 0.2, d.y - d.len);
      }
      g.stroke();
    }
    // light mist on the glass
    g.fillStyle = `rgba(210,225,240,${0.035 * cur.rain})`;
    g.fillRect(0, 0, W, H);
    // water streaks and clinging droplets on the pane
    for (const b of beads) {
      if (b.a < 0.03) continue;
      if (b.trailA > 0.005 && b.trailY < b.y) {
        g.globalAlpha = b.trailA * b.a;
        g.strokeStyle = "rgba(220,235,255,1)";
        g.lineWidth = Math.max(0.8, b.r * 0.55);
        g.beginPath();
        g.moveTo(b.x, b.trailY);
        g.lineTo(b.x, b.y);
        g.stroke();
      }
      g.globalAlpha = b.a;
      const sz = b.r * 2.6;
      g.drawImage(sprBead, b.x - sz / 2, b.y - sz / 2, sz, sz * (b.sliding ? 1.25 : 1));
    }
    g.globalAlpha = 1;
  }

  function frame(dt: number) {
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    g.clearRect(0, 0, W, H);
    g.globalCompositeOperation = "source-over";
    g.globalAlpha = 1;
    drawClouds();
    drawSun();
    drawLightning();
    drawHeat();
    drawRain();
    void dt;
  }

  const FRAME_INTERVAL_MS = 33; // ~30 FPS cap for active rain/thunder/transitions

  function needsContinuousLoop(): boolean {
    return tg.rain > 0.01 || tg.thunder > 0.01;
  }

  function paramsSettled(): boolean {
    return (Object.keys(cur) as Array<keyof typeof cur>).every(
      (k) => Math.abs(cur[k] - tg[k]) < 0.005,
    );
  }

  function tick(now: number) {
    raf = 0;
    if (destroyed || reduced || document.hidden) return;
    if (last && now - last < FRAME_INTERVAL_MS) {
      raf = requestAnimationFrame(tick);
      return;
    }
    const dt = last ? Math.min(0.05, (now - last) / 1000) : 0.016;
    last = now;
    t += dt;
    updateParams(dt, false);
    if (needsContinuousLoop() || !paramsSettled()) {
      updateClouds(dt);
      updateRain(dt);
      updateLightning();
      frame(dt);
    }
    if (!needsContinuousLoop() && paramsSettled()) {
      // Snap final parameters, draw one crisp static frame, and stop rAF completely (0% idle GPU)
      updateParams(0, true);
      frame(0);
      return;
    }
    raf = requestAnimationFrame(tick);
  }

  function start() {
    if (raf || destroyed || reduced || document.hidden) return;
    last = 0;
    raf = requestAnimationFrame(tick);
  }

  function stop() {
    if (raf) cancelAnimationFrame(raf);
    raf = 0;
  }

  const onVisibility = () => {
    if (document.hidden) stop();
    else if (reduced || (!needsContinuousLoop() && paramsSettled())) frame(0);
    else start();
  };
  document.addEventListener("visibilitychange", onVisibility);

  let resizeTimer = 0;
  const ro = new ResizeObserver(() => {
    window.clearTimeout(resizeTimer);
    resizeTimer = window.setTimeout(resize, 120);
  });
  ro.observe(canvas);

  computeTargets();
  resize();
  updateParams(0, true);
  frame(0);
  if (needsContinuousLoop()) start();

  return {
    setTarget(time, weather) {
      tgtTime = time;
      tgtWeather = weather;
      computeTargets();
      if (first) {
        first = false;
        updateParams(0, true);
        frame(0);
        if (!reduced && needsContinuousLoop()) start();
        else stop();
        return;
      }
      if (reduced) {
        stop();
        updateParams(0, true);
        frame(0);
        return;
      }
      // Run smooth transition; tick() will auto-stop once calm weather settles, or stay at 30 FPS for rain/thunder
      start();
    },
    setReduced(r) {
      reduced = r;
      if (r) {
        stop();
        updateParams(0, true);
        frame(0);
      } else if (needsContinuousLoop() || !paramsSettled()) {
        start();
      } else {
        frame(0);
      }
    },
    destroy() {
      destroyed = true;
      stop();
      window.clearTimeout(resizeTimer);
      ro.disconnect();
      document.removeEventListener("visibilitychange", onVisibility);
    },
  };
}

/* ================================================================== */
/* DOM layers                                                          */
/* ================================================================== */

const TIMES: ResolvedTime[] = ["morning", "day", "evening", "night"];

const SKY_GRADIENTS: Record<ResolvedTime, string> = {
  morning: "linear-gradient(180deg,#6fa5dd 0%,#a9c7e2 35%,#f4c796 68%,#f6e0c0 100%)",
  day: "linear-gradient(180deg,#3f86d4 0%,#7db6ea 45%,#c5e0f4 80%,#e4f0f8 100%)",
  evening: "linear-gradient(180deg,#25316b 0%,#7a4a86 32%,#d8605f 58%,#f79a4e 80%,#fdd08a 100%)",
  night: "linear-gradient(180deg,#030814 0%,#0b1634 45%,#1a2750 80%,#2a3560 100%)",
};

const SKYLINE_FILL: Record<ResolvedTime, string> = {
  morning: "#4b5f7d",
  day: "#58708b",
  evening: "#2a2447",
  night: "#080d20",
};

interface CurtainManifest {
  frames: number;
  prefix: string;
  ext: string;
}

interface LayersManifest {
  presets: string[];
  hasGlow?: boolean;
}

const CURTAIN_FILTER: Record<CurtainColor, string> = {
  charcoal: "brightness(0.32) saturate(0.25)",
  ivory: "brightness(0.98) sepia(0.14) saturate(0.65)",
  navy: "brightness(0.36) sepia(0.4) hue-rotate(190deg) saturate(1.8)",
  sage: "brightness(0.68) sepia(0.3) hue-rotate(70deg) saturate(0.9)",
  taupe: "brightness(0.64) sepia(0.38) saturate(0.8)",
};

const GRADE: Record<ResolvedTime, string> = {
  morning: "linear-gradient(180deg,rgba(255,196,140,0.10),rgba(255,214,170,0.14))",
  day: "linear-gradient(180deg,rgba(120,180,255,0.04),rgba(255,255,255,0.02))",
  evening: "linear-gradient(180deg,rgba(80,40,120,0.12),rgba(255,120,60,0.16))",
  night: "linear-gradient(180deg,rgba(4,10,40,0.28),rgba(10,16,48,0.2))",
};

const TINT_BG: Record<WindowTint, string> = {
  clear: "rgba(255,255,255,0)",
  "cool-blue": "rgba(86,148,232,0.20)",
  smoke: "rgba(26,30,36,0.34)",
  emerald: "rgba(28,160,108,0.20)",
  "warm-amber": "rgba(240,168,58,0.22)",
};

const CURTAIN_HEX: Record<CurtainColor, string> = {
  charcoal: "#2d3139",
  ivory: "#e9e1cd",
  navy: "#1d2b4d",
  sage: "#8ba18a",
  taupe: "#9d8b7b",
};

const STUDIO_LAMP_XS = [12, 31, 50, 69, 88] as const;

interface StudioLightingPreset {
  glassGlare: string;
  studioWashAndFloor: string;
  curtainReflection: string;
  boxShadow: string;
}

function buildStudioPreset(opts: {
  beamColor: string;
  glareColor: string;
  curtainColor: string;
  floorColor: string;
  ambientTop: string;
  ambientFloor: string;
  boxShadow: string;
  vignette?: string;
}): StudioLightingPreset {
  const glassSpots = STUDIO_LAMP_XS.map(
    (x) =>
      `radial-gradient(ellipse 9% 11% at ${x}% 9%, ${opts.glareColor} 0%, transparent 72%),` +
      `radial-gradient(ellipse 5% 6% at ${x}% 14%, ${opts.glareColor} 0%, transparent 65%)`,
  ).join(",");

  const angledGlassSheen =
    "linear-gradient(112deg, rgba(255,255,255,0) 18%, rgba(255,255,255,0.06) 28%, rgba(255,255,255,0) 38%, rgba(255,255,255,0.05) 62%, rgba(255,255,255,0) 72%)";

  const downCones = STUDIO_LAMP_XS.map(
    (x) =>
      `radial-gradient(ellipse 14% 72% at ${x}% -6%, ${opts.beamColor} 0%, transparent 74%)`,
  ).join(",");

  const floorPools = STUDIO_LAMP_XS.map(
    (x) =>
      `radial-gradient(ellipse 13% 16% at ${x}% 102%, ${opts.floorColor} 0%, transparent 75%)`,
  ).join(",");

  const curtainScallops = STUDIO_LAMP_XS.map(
    (x) =>
      `radial-gradient(ellipse 12% 38% at ${x}% 4%, ${opts.curtainColor} 0%, transparent 72%)`,
  ).join(",");

  const washLayers = [
    downCones,
    floorPools,
    `linear-gradient(180deg, ${opts.ambientTop} 0%, transparent 32%, transparent 80%, ${opts.ambientFloor} 100%)`,
    ...(opts.vignette ? [opts.vignette] : []),
  ];

  return {
    glassGlare: `${glassSpots},${angledGlassSheen}`,
    studioWashAndFloor: washLayers.join(","),
    curtainReflection: curtainScallops,
    boxShadow: opts.boxShadow,
  };
}

const STUDIO_LIGHTING: Record<Exclude<OfficeLighting, "off">, StudioLightingPreset> = {
  "warm-desk": buildStudioPreset({
    beamColor: "rgba(255,206,138,0.20)",
    glareColor: "rgba(255,224,178,0.16)",
    curtainColor: "rgba(255,214,156,0.18)",
    floorColor: "rgba(255,192,118,0.16)",
    ambientTop: "rgba(255,202,132,0.12)",
    ambientFloor: "rgba(255,186,110,0.10)",
    boxShadow: "inset 0 28px 110px -24px rgba(255,196,122,0.20), inset 0 -22px 90px -28px rgba(255,182,102,0.14)",
  }),
  "cool-daylight": buildStudioPreset({
    beamColor: "rgba(214,234,255,0.18)",
    glareColor: "rgba(232,244,255,0.16)",
    curtainColor: "rgba(220,238,255,0.16)",
    floorColor: "rgba(196,224,255,0.14)",
    ambientTop: "rgba(210,232,255,0.11)",
    ambientFloor: "rgba(188,218,255,0.09)",
    boxShadow: "inset 0 28px 110px -24px rgba(196,226,255,0.18), inset 0 -22px 90px -28px rgba(180,214,255,0.12)",
  }),
  "sunset-ambient": buildStudioPreset({
    beamColor: "rgba(255,152,92,0.21)",
    glareColor: "rgba(255,182,130,0.16)",
    curtainColor: "rgba(255,168,110,0.18)",
    floorColor: "rgba(255,136,78,0.17)",
    ambientTop: "rgba(255,148,88,0.12)",
    ambientFloor: "rgba(255,126,72,0.11)",
    boxShadow: "inset 0 28px 110px -24px rgba(255,142,84,0.20), inset 0 -22px 90px -28px rgba(255,124,68,0.15)",
  }),
  "dim-focus": buildStudioPreset({
    beamColor: "rgba(176,196,255,0.08)",
    glareColor: "rgba(195,210,255,0.07)",
    curtainColor: "rgba(180,198,255,0.08)",
    floorColor: "rgba(162,184,245,0.07)",
    ambientTop: "rgba(168,188,245,0.04)",
    ambientFloor: "rgba(148,170,235,0.04)",
    boxShadow: "inset 0 0 220px 50px rgba(0,0,0,0.48)",
    vignette: "radial-gradient(ellipse 72% 66% at 50% 50%, rgba(0,0,0,0.04) 30%, rgba(2,4,10,0.52) 100%)",
  }),
};

function useSkylineBuildings() {
  return useMemo(() => {
    const rnd = mulberry32(2024);
    const buildings: Array<{ x: number; w: number; h: number; wins: Array<[number, number]> }> = [];
    let x = -10;
    while (x < 1210) {
      const w = 28 + rnd() * 56;
      const h = 60 + Math.pow(rnd(), 1.6) * 210;
      const wins: Array<[number, number]> = [];
      for (let wy = 300 - h + 10; wy < 288; wy += 12) {
        for (let wx = x + 5; wx < x + w - 6; wx += 9) {
          if (rnd() < 0.32) wins.push([wx, wy]);
        }
      }
      buildings.push({ x, w, h, wins });
      x += w + rnd() * 6;
    }
    return buildings;
  }, []);
}

export function CityWindowScenery({ scenery, reducedMotion = false, theme }: CityWindowSceneryProps) {
  const { latitude, longitude, timeMode, weatherMode } = scenery;
  const needsLive = timeMode === "auto" || weatherMode === "auto";

  const [live, setLive] = useState<LiveWeatherState | null>(null);
  const [loaded, setLoaded] = useState<Record<string, boolean>>({});
  const [failed, setFailed] = useState<Record<string, boolean>>({});
  const [clockHour, setClockHour] = useState(() => new Date().getHours());
  const [curtainManifest, setCurtainManifest] = useState<CurtainManifest | null>(null);
  const [layersManifest, setLayersManifest] = useState<LayersManifest | null>(null);

  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const engineRef = useRef<Engine | null>(null);
  const curtainCanvasRef = useRef<HTMLCanvasElement | null>(null);
  const clothImagesRef = useRef<HTMLImageElement[]>([]);
  const clothCurrentFrameRef = useRef<number>(-1);
  const clothTargetFrameRef = useRef<number>(0);
  const [clothReadyCount, setClothReadyCount] = useState(0);
  const buildings = useSkylineBuildings();

  // Probe optional LAN Render PC exports (Blender Cloth Physics curtains + Cycles KLCC layers)
  useEffect(() => {
    let cancelled = false;
    fetch("/scenes/curtains/manifest.json")
      .then((r) => (r.ok ? r.json() : null))
      .then((m: CurtainManifest | null) => {
        if (!cancelled && m && typeof m.frames === "number" && m.frames >= 2) {
          setCurtainManifest(m);
          const imgs: HTMLImageElement[] = [];
          let loadedCount = 0;
          for (let i = 0; i < m.frames; i++) {
            const img = new Image();
            img.onload = () => {
              loadedCount += 1;
              if (!cancelled) setClothReadyCount(loadedCount);
            };
            img.src = `/scenes/curtains/${m.prefix}${String(i).padStart(2, "0")}${m.ext || ".png"}?v=${m.frames}`;
            imgs.push(img);
          }
          clothImagesRef.current = imgs;
        }
      })
      .catch(() => {});

    fetch("/scenes/layers/manifest.json")
      .then((r) => (r.ok ? r.json() : null))
      .then((m: LayersManifest | null) => {
        if (!cancelled && m && Array.isArray(m.presets) && m.presets.length > 0) {
          setLayersManifest(m);
        }
      })
      .catch(() => {});

    return () => {
      cancelled = true;
    };
  }, []);

  // live weather + local time (cached for 15 minutes inside fetchLiveWeatherAndTime)
  useEffect(() => {
    if (!needsLive || !Number.isFinite(latitude) || !Number.isFinite(longitude)) return;
    let cancelled = false;
    const run = () => {
      fetchLiveWeatherAndTime(latitude, longitude)
        .then((state) => {
          if (!cancelled) setLive(state);
        })
        .catch(() => {
          /* fetchLiveWeatherAndTime already falls back; ignore */
        });
    };
    run();
    const id = window.setInterval(run, 5 * 60 * 1000);
    return () => {
      cancelled = true;
      window.clearInterval(id);
    };
  }, [needsLive, latitude, longitude]);

  // keep the system-clock fallback fresh
  useEffect(() => {
    const id = window.setInterval(() => setClockHour(new Date().getHours()), 60 * 1000);
    return () => window.clearInterval(id);
  }, []);

  const time: ResolvedTime =
    timeMode !== "auto" ? timeMode : live ? live.resolvedTime : hourToTimeOfDay(clockHour);
  const weather: ResolvedWeather = weatherMode !== "auto" ? weatherMode : live ? live.resolvedWeather : "clear";

  // canvas engine lifecycle
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const engine = createEngine(canvas);
    engineRef.current = engine;
    return () => {
      engine.destroy();
      engineRef.current = null;
    };
  }, []);

  useEffect(() => {
    engineRef.current?.setReduced(reducedMotion);
  }, [reducedMotion]);

  useEffect(() => {
    engineRef.current?.setTarget(time, weather);
  }, [time, weather]);

  // ---- derived styling ------------------------------------------------
  const overcast = weather === "cloudy" || weather === "rain" || weather === "thunder";
  const overcastOpacity = !overcast ? 0 : time === "night" ? 0.45 : time === "day" ? 0.9 : 0.78;
  const overcastFilter = time === "night" ? "brightness(0.42) saturate(0.8)" : "none";
  const pct = clamp(Number.isFinite(scenery.curtainClosedPct) ? scenery.curtainClosedPct : 0, 0, 100);
  const curtainHex = CURTAIN_HEX[scenery.curtainColor] ?? CURTAIN_HEX.charcoal;
  const activeLoaded = !!loaded[time] && !failed[time];

  const markLoaded = (key: string) => setLoaded((p) => (p[key] ? p : { ...p, [key]: true }));
  const markFailed = (key: string) => setFailed((p) => (p[key] ? p : { ...p, [key]: true }));

  const plateClass =
    "absolute inset-0 h-full w-full object-cover transition-opacity duration-1000 ease-in-out";

  // Real-time zero-flicker smooth scrubbing across Blender Cloth Physics curtain frames
  useEffect(() => {
    if (!curtainManifest || clothReadyCount === 0) return;
    const maxIdx = curtainManifest.frames - 1;
    const target = clamp((pct / 100) * maxIdx, 0, maxIdx);
    clothTargetFrameRef.current = target;
    if (clothCurrentFrameRef.current < 0 || reducedMotion) {
      clothCurrentFrameRef.current = target;
    }

    const drawFrame = (frameIdx: number) => {
      const cvs = curtainCanvasRef.current;
      if (!cvs) return;
      const imgs = clothImagesRef.current;
      const idx = clamp(Math.round(frameIdx), 0, imgs.length - 1);
      const img = imgs[idx];
      if (!img || !img.complete || img.naturalWidth === 0) return;
      if (cvs.width !== img.naturalWidth || cvs.height !== img.naturalHeight) {
        cvs.width = img.naturalWidth;
        cvs.height = img.naturalHeight;
      }
      const c = cvs.getContext("2d");
      if (!c) return;
      c.clearRect(0, 0, cvs.width, cvs.height);
      c.drawImage(img, 0, 0, cvs.width, cvs.height);
    };

    if (reducedMotion) {
      drawFrame(target);
      return;
    }

    let rafId = 0;
    let lastTs = 0;
    const step = (ts: number) => {
      const dt = lastTs ? Math.min(0.05, (ts - lastTs) / 1000) : 0.016;
      lastTs = ts;
      const cur = clothCurrentFrameRef.current;
      const tgt = clothTargetFrameRef.current;
      const diff = tgt - cur;
      if (Math.abs(diff) <= 0.08) {
        clothCurrentFrameRef.current = tgt;
        drawFrame(tgt);
        return;
      }
      // Smooth glide at ~38 frames/sec max so slider dragging & Open/Half/Closed feel silky & real-time
      const maxDelta = 42 * dt;
      const next = cur + clamp(diff * Math.min(1, dt * 14), -maxDelta, maxDelta);
      clothCurrentFrameRef.current = next;
      drawFrame(next);
      rafId = requestAnimationFrame(step);
    };

    drawFrame(clothCurrentFrameRef.current);
    rafId = requestAnimationFrame(step);
    return () => {
      if (rafId) cancelAnimationFrame(rafId);
    };
  }, [curtainManifest, clothReadyCount, pct, reducedMotion]);

  const hasLayeredCycles = !!(layersManifest && layersManifest.presets.includes(time));

  const drapeStyle = (side: "left" | "right"): CSSProperties => ({
    width: `${pct === 0 ? 4.5 : Math.min(50.5, 4.5 + (pct / 100) * 46)}%`,
    [side]: 0,
    backgroundColor: curtainHex,
    backgroundImage:
      "repeating-linear-gradient(90deg,rgba(0,0,0,0.34) 0px,rgba(255,255,255,0.12) 11px,rgba(0,0,0,0.22) 24px,rgba(255,255,255,0.06) 36px,rgba(0,0,0,0.34) 48px)," +
      "linear-gradient(180deg,rgba(255,255,255,0.10) 0%,rgba(0,0,0,0.02) 40%,rgba(0,0,0,0.24) 100%)",
    boxShadow:
      side === "left"
        ? "10px 0 28px rgba(0,0,0,0.44), inset -2px 0 0 rgba(255,255,255,0.09)"
        : "-10px 0 28px rgba(0,0,0,0.44), inset 2px 0 0 rgba(255,255,255,0.09)",
    opacity: pct === 0 ? 0.88 : 0.96,
  });

  return (
    <div
      aria-hidden="true"
      data-scene-time={time}
      data-scene-weather={weather}
      className="fixed inset-0 z-0 pointer-events-none overflow-hidden select-none"
    >
      {/* Fallback sky + skyline (visible while a plate loads, or if it fails) */}
      {TIMES.map((tm) => (
        <div
          key={`sky-${tm}`}
          className="absolute inset-0 transition-opacity duration-1000 ease-in-out"
          style={{ background: SKY_GRADIENTS[tm], opacity: tm === time ? 1 : 0 }}
        />
      ))}
      <svg
        className="absolute inset-x-0 transition-opacity duration-1000"
        style={{ top: "26%", height: "50%", width: "100%", opacity: activeLoaded ? 0 : 1 }}
        viewBox="0 0 1200 300"
        preserveAspectRatio="none"
      >
        <g className="transition-[fill] duration-1000" style={{ fill: SKYLINE_FILL[time] }}>
          {buildings.map((b, i) => (
            <rect key={i} x={b.x} y={300 - b.h} width={b.w} height={b.h} />
          ))}
        </g>
        <g
          className="transition-opacity duration-1000"
          style={{ fill: "#ffd98a", opacity: time === "night" ? 0.85 : time === "evening" ? 0.35 : 0 }}
        >
          {buildings.flatMap((b, i) => b.wins.map(([wx, wy], j) => <rect key={`${i}-${j}`} x={wx} y={wy} width={4} height={6} />))}
        </g>
      </svg>
      {/* Pre-rendered skyline: Cycles Multi-Layer (when rendered on LAN PC) OR flat photographic plates */}
      {hasLayeredCycles ? (
        <>
          {TIMES.filter((tm) => layersManifest?.presets.includes(tm)).map((tm) => (
            <img
              key={`sky-layer-${tm}`}
              src={`/scenes/layers/sky_${tm}.png`}
              alt=""
              draggable={false}
              className={plateClass}
              style={{ opacity: tm === time ? 1 : 0 }}
            />
          ))}
          {layersManifest?.presets.includes("overcast") && (
            <img
              src="/scenes/layers/sky_overcast.png"
              alt=""
              draggable={false}
              className={plateClass}
              style={{ opacity: overcastOpacity, filter: overcastFilter }}
            />
          )}
          {/* Animated atmospheric canvas (clouds, rain, lightning, sunbeams) */}
          <canvas ref={canvasRef} className="absolute inset-0 h-full w-full" />
          {TIMES.filter((tm) => layersManifest?.presets.includes(tm)).map((tm) => (
            <img
              key={`bld-layer-${tm}`}
              src={`/scenes/layers/buildings_${tm}.png`}
              alt=""
              draggable={false}
              className={plateClass}
              style={{ opacity: tm === time ? 1 : 0 }}
            />
          ))}
          {layersManifest?.hasGlow &&
            TIMES.filter((tm) => layersManifest?.presets.includes(tm)).map((tm) => (
              <img
                key={`glow-layer-${tm}`}
                src={`/scenes/layers/buildings_glow_${tm}.png`}
                alt=""
                draggable={false}
                className={plateClass}
                style={{
                  opacity: tm === time ? (tm === "night" ? 1 : tm === "evening" ? 0.85 : 0.35) : 0,
                  mixBlendMode: "screen",
                }}
              />
            ))}
          {TIMES.filter((tm) => layersManifest?.presets.includes(tm)).map((tm) => (
            <img
              key={`tree-layer-${tm}`}
              src={`/scenes/layers/trees_${tm}.png`}
              alt=""
              draggable={false}
              className={plateClass}
              style={{ opacity: tm === time ? 1 : 0 }}
            />
          ))}
        </>
      ) : (
        <>
          {TIMES.map((tm) => {
            const src = `/scenes/city_${tm}.png`;
            return (
              <img
                key={tm}
                src={src}
                alt=""
                draggable={false}
                onLoad={() => markLoaded(tm)}
                onError={() => markFailed(tm)}
                className={plateClass}
                style={{
                  opacity: tm === time && loaded[tm] && !failed[tm] ? 1 : 0,
                  display: failed[tm] ? "none" : undefined,
                }}
              />
            );
          })}
          <img
            src="/scenes/city_overcast.png"
            alt=""
            draggable={false}
            onLoad={() => markLoaded("overcast")}
            onError={() => markFailed("overcast")}
            className={plateClass}
            style={{
              opacity: loaded.overcast && !failed.overcast ? overcastOpacity : 0,
              filter: overcastFilter,
              display: failed.overcast ? "none" : undefined,
            }}
          />
          {/* Atmospheric grading (also stands in for the overcast plate if it is missing) */}
          {TIMES.map((tm) => (
            <div
              key={`grade-${tm}`}
              className="absolute inset-0 transition-opacity duration-1000 ease-in-out"
              style={{ background: GRADE[tm], opacity: tm === time ? 1 : 0 }}
            />
          ))}
          <div
            className="absolute inset-0 transition-opacity duration-1000 ease-in-out"
            style={{
              background: "linear-gradient(180deg,rgba(70,80,96,0.55),rgba(52,60,74,0.38))",
              opacity: overcast ? (failed.overcast || !loaded.overcast ? 0.8 : 0.18) * (weather === "thunder" ? 1.2 : 1) : 0,
              mixBlendMode: time === "night" ? "multiply" : "normal",
            }}
          />
          <div
            className="absolute inset-0 transition-opacity duration-1000 ease-in-out"
            style={{
              background: "radial-gradient(ellipse 70% 50% at 75% 20%,rgba(255,226,170,0.30),transparent 70%)",
              opacity: weather === "hot" ? 1 : 0,
            }}
          />
          {/* Animated canvas: clouds, rain, lightning, sunbeams */}
          <canvas ref={canvasRef} className="absolute inset-0 h-full w-full" />
        </>
      )}

      {/* Glass tint + glossy specular sheen */}
      <div
        className="absolute inset-0 transition-colors duration-700 ease-out"
        style={{ backgroundColor: TINT_BG[scenery.windowTint] ?? TINT_BG.clear }}
      />
      <div
        className="absolute inset-0"
        style={{
          background:
            "linear-gradient(115deg,rgba(255,255,255,0) 14%,rgba(255,255,255,0.11) 24%,rgba(255,255,255,0.02) 31%,rgba(255,255,255,0) 42%,rgba(255,255,255,0.07) 56%,rgba(255,255,255,0) 64%)",
          mixBlendMode: "screen",
        }}
      />

      {/* Studio light glass glare & specular reflections from the 5 hidden ceiling downlights */}
      {(Object.keys(STUDIO_LIGHTING) as Array<keyof typeof STUDIO_LIGHTING>).map((key) => (
        <div
          key={`glare-${key}`}
          className="absolute inset-0 transition-opacity duration-700 ease-out"
          style={{
            background: STUDIO_LIGHTING[key].glassGlare,
            mixBlendMode: "screen",
            opacity: scenery.officeLighting === key ? 1 : 0,
          }}
        />
      ))}

      {/* Slim architectural top curtain rail (NO top blind curtain) */}
      <div
        className="absolute inset-x-0 top-0 h-[5px]"
        style={{
          background:
            "linear-gradient(180deg,rgba(20,24,32,0.88),rgba(80,90,108,0.45),rgba(10,12,18,0.75))",
          boxShadow: "0 2px 10px rgba(0,0,0,0.45)",
        }}
      />

      {/* Left & Right Slider Curtains: Blender Cloth Physics smooth real-time canvas when available,
          otherwise realistic pleated fabric side drapes */}
      {curtainManifest && clothReadyCount > 0 ? (
        <canvas
          ref={curtainCanvasRef}
          aria-hidden="true"
          className="absolute inset-0 h-full w-full object-cover"
          style={{
            filter: CURTAIN_FILTER[scenery.curtainColor] ?? CURTAIN_FILTER.charcoal,
            opacity: 0.98,
          }}
        />
      ) : (
        <>
          <div
            className="absolute inset-y-0 transition-all duration-700 ease-out"
            style={drapeStyle("left")}
          />
          <div
            className="absolute inset-y-0 transition-all duration-700 ease-out"
            style={drapeStyle("right")}
          />
        </>
      )}

      {/* 5× Symmetrical Ceiling Studio Downlights (mounted in upward blind spot) + Floor Bounce */}
      {(Object.keys(STUDIO_LIGHTING) as Array<keyof typeof STUDIO_LIGHTING>).map((key) => (
        <div
          key={`wash-${key}`}
          className="absolute inset-0 transition-opacity duration-700 ease-out"
          style={{
            background: STUDIO_LIGHTING[key].studioWashAndFloor,
            boxShadow: STUDIO_LIGHTING[key].boxShadow,
            opacity: scenery.officeLighting === key ? 1 : 0,
          }}
        />
      ))}

      {/* Top-down grazing studio light reflection across heavy hotel curtains */}
      {(Object.keys(STUDIO_LIGHTING) as Array<keyof typeof STUDIO_LIGHTING>).map((key) => (
        <div
          key={`curtain-light-${key}`}
          className="absolute inset-0 transition-opacity duration-700 ease-out"
          style={{
            background: STUDIO_LIGHTING[key].curtainReflection,
            mixBlendMode: "screen",
            opacity: scenery.officeLighting === key ? (pct > 0 ? 0.95 : 0.45) : 0,
          }}
        />
      ))}

      {/* Readability veil for the app UI above */}
      <div
        className="absolute inset-0"
        style={{ backgroundColor: theme === "dark" ? "rgba(2,6,14,0.26)" : "rgba(255,255,255,0.10)" }}
      />
    </div>
  );
}

export default CityWindowScenery;
