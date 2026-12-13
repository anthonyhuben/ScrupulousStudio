"use strict";
const PLAYER_DATA = __DATA__;
const CUES = PLAYER_DATA.cues;
const RULES = { ...PLAYER_DATA.rules, base_pause: PLAYER_DATA.base_pause };

function clampHold(seconds, rules = RULES) {
  return Math.min(rules.hold_max, Math.max(rules.hold_min, seconds));
}

function durationFor(cue, wpm, rules = RULES) {
  let duration;
  if (Number.isFinite(cue.hold_override)) {
    duration = clampHold(cue.hold_override, rules);
  } else {
    const scale = rules.reference_wpm / wpm;
    const formula = rules.base_pause * scale + (cue.words / wpm) * 60;
    switch (cue.kind) {
      case "scene": duration = Math.max(rules.scene_hold * scale, rules.scene_min); break;
      case "parenthetical": duration = Math.max(formula, rules.parenthetical_min); break;
      case "action": duration = formula * rules.action_multiplier; break;
      case "transition": duration = rules.transition_hold * scale; break;
      default: duration = formula;
    }
  }
  return Math.max(rules.cue_min_duration, duration);
}

function buildTimeline(cues, wpm, rules = RULES) {
  let offset = 0;
  return cues.map((cue, index) => {
    const duration = durationFor(cue, wpm, rules);
    const pause = cue.kind === "scene" ? rules.scene_pause
      : cue.kind === "transition" ? rules.transition_pause
      : 0;
    const gap = index < cues.length - 1 ? rules.cue_gap : 0;
    const item = { offset, duration, pause, gap, span: duration + pause + gap };
    offset += item.span;
    return item;
  });
}

if (typeof module !== "undefined" && module.exports) {
  module.exports = { clampHold, durationFor, buildTimeline };
}

if (typeof document !== "undefined") initPlayer();

function initPlayer() {
  const cues = PLAYER_DATA.cues;
  const stage = document.getElementById("stage");
  const screen = document.getElementById("screen");
  const playButton = document.getElementById("playPause");
  const previousButton = document.getElementById("previous");
  const nextButton = document.getElementById("next");
  const clickAdvanceButton = document.getElementById("clickAdvance");
  const advanceSurface = document.getElementById("advanceSurface");
  const fullscreenButton = document.getElementById("fullscreen");
  const progress = document.getElementById("progress");
  const position = document.getElementById("position");
  const speed = document.getElementById("speed");
  const customWpm = document.getElementById("customWpm");
  const fontSize = document.getElementById("fontSize");
  const fontSizeValue = document.getElementById("fontSizeValue");
  const themeSelect = document.getElementById("theme");
  const sceneJump = document.getElementById("sceneJump");
  let currentWpm = PLAYER_DATA.wpm;
  let timeline = [];
  let totalSeconds = 0;
  let currentIndex = 0;
  let elapsedInCue = 0;
  let playing = false;
  let ended = false;
  let clickAdvance = false;
  let lastFrameTime = null;
  let rafId = 0;
  let lastVisualContent = null;
  let dissolveOnNext = false;
  let hardCutOnNext = false;
  const characterIndexes = new Map();
  const overrideColors = new Map(Object.entries(PLAYER_DATA.colors || {}).map(([name, color]) => [speakerKey(name), color]));

  for (const cue of cues) {
    const key = cue.speaker_key || speakerKey(cue.speaker || "");
    if (key && !characterIndexes.has(key)) characterIndexes.set(key, characterIndexes.size);
  }

  function readPreferences() {
    try {
      const value = JSON.parse(localStorage.getItem("scriptcraft-animated-preferences") || "{}");
      return value && typeof value === "object" ? value : {};
    } catch (_) {
      return {};
    }
  }
  function savePreferences() {
    try {
      localStorage.setItem("scriptcraft-animated-preferences", JSON.stringify({
        wpm: currentWpm,
        fontSize: Number(fontSize.value),
        theme: themeSelect.value
      }));
    } catch (_) {
      // Local storage may be unavailable for file:// pages.
    }
  }
  function speakerKey(name) {
    return name.split("(", 1)[0].trim().replace(/\^+$/, "").trim().toUpperCase();
  }
  function rgb(value) {
    const hex = value.match(/^#([0-9a-f]{3}|[0-9a-f]{6})$/i);
    if (hex) {
      const raw = hex[1].length === 3 ? [...hex[1]].map((digit) => digit + digit).join("") : hex[1];
      return [0, 2, 4].map((index) => parseInt(raw.slice(index, index + 2), 16));
    }
    const values = value.match(/rgba?\((\d+)\D+(\d+)\D+(\d+)/i);
    return values ? [Number(values[1]), Number(values[2]), Number(values[3])] : null;
  }
  function luminance(color) {
    const channels = rgb(color);
    if (!channels) return null;
    const linear = (component) => {
      const value = component / 255;
      return value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
    };
    return 0.2126 * linear(channels[0]) + 0.7152 * linear(channels[1]) + 0.0722 * linear(channels[2]);
  }
  function isAccessibleColor(color) {
    const foreground = luminance(color);
    const background = luminance(getComputedStyle(stage).backgroundColor);
    if (foreground === null || background === null) return false;
    return (Math.max(foreground, background) + 0.05) / (Math.min(foreground, background) + 0.05) >= 4.5;
  }
  function characterColor(cue) {
    const speaker = (cue.speaker || "").trim();
    if (!speaker) return "";
    const key = cue.speaker_key || speakerKey(speaker);
    const index = characterIndexes.get(key) || 0;
    const fallback = `var(--speaker-${index % 8})`;
    const requested = cue.color_override || overrideColors.get(key);
    return requested && isAccessibleColor(requested) ? requested : fallback;
  }
  function safeTextColor(candidate) {
    return candidate && isAccessibleColor(candidate) ? candidate : "";
  }
  function addText(parent, className, text) {
    const element = document.createElement("p");
    element.className = className;
    element.textContent = text;
    parent.appendChild(element);
    return element;
  }
  function formatClock(seconds) {
    const whole = Math.max(0, Math.floor(seconds));
    return `${Math.floor(whole / 60)}:${String(whole % 60).padStart(2, "0")}`;
  }
  function globalTime() {
    return (timeline[currentIndex]?.offset || 0) + elapsedInCue;
  }
  function updateProgress() {
    const now = Math.min(totalSeconds, globalTime());
    progress.max = String(Math.max(0, cues.length - 1));
    progress.step = "1";
    progress.value = String(currentIndex);
    progress.setAttribute("aria-valuetext", cues.length ? `Cue ${currentIndex + 1} of ${cues.length}` : "No cues");
    position.textContent = `${formatClock(now)} / ${formatClock(totalSeconds)}`;
  }
  function renderCue() {
    screen.replaceChildren();
    stage.classList.remove("transition-fade-out", "transition-dissolve");
    const cue = cues[currentIndex];
    if (!cue) {
      addText(screen, "welcome", "No screenplay cues to play.");
      updateProgress();
      return;
    }
    const content = document.createElement("div");
    content.className = "cue-content";
    let isDissolveTransition = false;
    if (cue.kind === "transition") hardCutOnNext = false;
    if (cue.kind === "title_page") {
      const title = addText(content, "title-page", cue.text);
      const color = safeTextColor(cue.color_override);
      if (color) title.style.color = color;
    } else if (cue.kind === "scene") {
      const heading = addText(content, "scene-card", cue.text);
      const color = safeTextColor(cue.color_override);
      if (color) heading.style.color = color;
    } else if (cue.kind === "act_break") {
      const act = addText(content, "act-break", cue.text);
      const color = safeTextColor(cue.color_override);
      if (color) act.style.color = color;
    } else if (cue.kind === "action") {
      const action = addText(content, "action-line", cue.text);
      const color = safeTextColor(cue.color_override);
      if (color) action.style.color = color;
    } else if (cue.kind === "centered") {
      const centered = addText(content, "centered-line", cue.text);
      const color = safeTextColor(cue.color_override);
      if (color) centered.style.color = color;
    } else if (cue.kind === "transition") {
      const transitionLine = addText(content, "transition-line", cue.text);
      const color = safeTextColor(cue.color_override);
      if (color) transitionLine.style.color = color;
      const transition = cue.text.trim().toUpperCase();
      if (transition.startsWith("FADE OUT.")) {
        stage.classList.add("transition-fade-out");
        stage.style.setProperty("--fade-out-duration", `${timeline[currentIndex]?.duration || RULES.transition_hold}s`);
      }
      else if (transition.startsWith("CUT TO:")) hardCutOnNext = true;
      else if (transition.startsWith("DISSOLVE TO:")) {
        stage.classList.add("transition-dissolve");
        isDissolveTransition = true;
      }
    } else {
      const color = characterColor(cue);
      if (cue.speaker) {
        const displayName = cue.continued && !cue.speaker.replaceAll("’", "'").toUpperCase().includes("(CONT'D)")
          ? `${cue.speaker} (CONT'D)`
          : cue.speaker;
        const speaker = addText(content, "speaker", displayName);
        if (color) speaker.style.color = color;
      }
      for (const parenthetical of cue.parentheticals || []) addText(content, "parenthetical", parenthetical);
      if (cue.kind === "character") {
        if (!cue.speaker) addText(content, "speaker", cue.text);
      } else {
        const lineClass = cue.kind === "parenthetical" ? "parenthetical"
          : cue.kind === "lyrics" ? "lyrics-line"
          : cue.kind === "pause" ? "beat-line"
          : "dialogue-line";
        const line = addText(content, lineClass, cue.text);
        if (!cue.speaker) {
          const safeColor = safeTextColor(cue.color_override);
          if (safeColor) line.style.color = safeColor;
        }
      }
    }
    if (cue.kind !== "transition" && hardCutOnNext) {
      content.classList.add("hard-cut");
      hardCutOnNext = false;
    }
    if (dissolveOnNext && lastVisualContent && cue.kind !== "transition") {
      const oldContent = document.createElement("div");
      oldContent.className = "dissolve-old";
      oldContent.setAttribute("aria-hidden", "true");
      oldContent.appendChild(lastVisualContent.cloneNode(true));
      content.classList.add("dissolve-in");
      screen.appendChild(oldContent);
    }
    screen.appendChild(content);
    if (cue.kind !== "transition") lastVisualContent = content.cloneNode(true);
    dissolveOnNext = isDissolveTransition;
    updateProgress();
  }
  function setPlaying(next) {
    cancelAnimationFrame(rafId);
    rafId = 0;
    if (next && clickAdvance) next = false;
    if (next && ended) {
      currentIndex = 0;
      elapsedInCue = 0;
      ended = false;
      dissolveOnNext = false;
      renderCue();
    }
    playing = next && cues.length > 0;
    lastFrameTime = null;
    playButton.textContent = playing ? "Pause" : ended ? "Replay" : "Play";
    rafId = playing ? requestAnimationFrame(frame) : 0;
  }
  function frame(timestamp) {
    if (!playing) return;
    if (lastFrameTime !== null) elapsedInCue += Math.min(0.25, Math.max(0, timestamp - lastFrameTime) / 1000);
    lastFrameTime = timestamp;
    let changed = false;
    while (currentIndex < timeline.length && elapsedInCue >= timeline[currentIndex].span) {
      elapsedInCue -= timeline[currentIndex].span;
      currentIndex += 1;
      changed = true;
      if (currentIndex >= cues.length) {
        currentIndex = Math.max(0, cues.length - 1);
        elapsedInCue = timeline[currentIndex]?.span || 0;
        ended = true;
        setPlaying(false);
        break;
      }
    }
    if (changed) renderCue();
    updateProgress();
    if (playing) rafId = requestAnimationFrame(frame);
  }
  function step(delta) {
    if (!cues.length) return;
    const wasPlaying = playing;
    currentIndex = Math.max(0, Math.min(cues.length - 1, currentIndex + delta));
    elapsedInCue = 0;
    ended = false;
    dissolveOnNext = false;
    hardCutOnNext = false;
    lastFrameTime = null;
    renderCue();
    if (wasPlaying) playButton.textContent = "Pause";
  }
  function seekCue(index) {
    if (!cues.length) return;
    currentIndex = Math.max(0, Math.min(cues.length - 1, Math.round(index)));
    elapsedInCue = 0;
    ended = false;
    dissolveOnNext = false;
    hardCutOnNext = false;
    lastFrameTime = null;
    renderCue();
  }
  function rebuildTimeline(preserveFraction = true) {
    const oldSpan = timeline[currentIndex]?.span || 0;
    const fraction = oldSpan > 0 ? Math.min(1, elapsedInCue / oldSpan) : 0;
    timeline = buildTimeline(cues, currentWpm, RULES);
    totalSeconds = timeline.reduce((sum, item) => sum + item.span, 0);
    elapsedInCue = preserveFraction ? fraction * (timeline[currentIndex]?.span || 0) : 0;
    if (cues[currentIndex]?.kind === "transition" && cues[currentIndex].text.trim().toUpperCase().startsWith("FADE OUT.")) {
      stage.style.setProperty("--fade-out-duration", `${timeline[currentIndex]?.duration || RULES.transition_hold}s`);
    }
    updateProgress();
  }
  function changeSpeed(value) {
    currentWpm = Math.max(1, Math.min(1000, Math.round(Number(value) || PLAYER_DATA.wpm)));
    customWpm.value = String(currentWpm);
    speed.value = [100, 150, 220].includes(currentWpm) ? String(currentWpm) : "custom";
    rebuildTimeline(true);
    savePreferences();
  }
  function applyTheme(value) {
    themeSelect.value = ["auto", "light", "dark"].includes(value) ? value : "auto";
    document.documentElement.dataset.theme = themeSelect.value;
    renderCue();
    savePreferences();
  }

  const preferences = readPreferences();
  currentWpm = Number.isInteger(preferences.wpm) && preferences.wpm >= 1 && preferences.wpm <= 1000
    ? preferences.wpm
    : PLAYER_DATA.wpm;
  customWpm.value = String(currentWpm);
  speed.value = [100, 150, 220].includes(currentWpm) ? String(currentWpm) : "custom";
  fontSize.value = Number.isFinite(preferences.fontSize) && preferences.fontSize >= 1.5 && preferences.fontSize <= 3.5
    ? String(preferences.fontSize)
    : "2";
  screen.style.setProperty("--cue-font-size", `${fontSize.value}rem`);
  fontSizeValue.textContent = `${Number(fontSize.value)} rem`;
  themeSelect.value = ["auto", "light", "dark"].includes(preferences.theme)
    ? preferences.theme
    : document.documentElement.dataset.theme;
  document.documentElement.dataset.theme = themeSelect.value;

  for (const cue of cues) {
    if (cue.kind === "scene") {
      const option = document.createElement("option");
      option.value = String(cues.indexOf(cue));
      option.textContent = cue.text;
      sceneJump.appendChild(option);
    }
  }
  timeline = buildTimeline(cues, currentWpm, RULES);
  totalSeconds = timeline.reduce((sum, item) => sum + item.span, 0);

  playButton.addEventListener("click", () => setPlaying(!playing));
  previousButton.addEventListener("click", () => step(-1));
  nextButton.addEventListener("click", () => step(1));
  clickAdvanceButton.addEventListener("click", () => {
    clickAdvance = !clickAdvance;
    clickAdvanceButton.setAttribute("aria-pressed", String(clickAdvance));
    playButton.disabled = clickAdvance;
    advanceSurface.disabled = !clickAdvance;
    if (clickAdvance) setPlaying(false);
  });
  advanceSurface.addEventListener("click", () => { if (clickAdvance) step(1); });
  progress.addEventListener("input", () => {
    setPlaying(false);
    screen.setAttribute("aria-live", "off");
    seekCue(Number(progress.value));
  });
  progress.addEventListener("change", () => screen.setAttribute("aria-live", "polite"));
  sceneJump.addEventListener("change", () => {
    if (sceneJump.value !== "") seekCue(Number(sceneJump.value));
  });
  speed.addEventListener("change", () => {
    if (speed.value !== "custom") changeSpeed(Number(speed.value));
    else customWpm.focus();
  });
  customWpm.addEventListener("change", () => changeSpeed(customWpm.value));
  fontSize.addEventListener("input", () => {
    screen.style.setProperty("--cue-font-size", `${fontSize.value}rem`);
    fontSizeValue.textContent = `${Number(fontSize.value)} rem`;
    savePreferences();
  });
  themeSelect.addEventListener("change", () => applyTheme(themeSelect.value));
  fullscreenButton.addEventListener("click", async () => {
    try {
      if (document.fullscreenElement) await document.exitFullscreen();
      else await document.documentElement.requestFullscreen();
    } catch (_) {
      fullscreenButton.textContent = "Fullscreen unavailable";
      fullscreenButton.setAttribute("aria-label", "Fullscreen unavailable");
    }
  });
  function syncFullscreenButton() {
    const active = Boolean(document.fullscreenElement);
    fullscreenButton.textContent = active ? "Exit fullscreen" : "Fullscreen";
    fullscreenButton.setAttribute("aria-label", active ? "Exit fullscreen" : "Enter fullscreen");
  }
  if (!document.fullscreenEnabled) fullscreenButton.hidden = true;
  document.addEventListener("fullscreenchange", syncFullscreenButton);
  document.addEventListener("visibilitychange", () => {
    if (document.hidden) setPlaying(false);
  });
  document.addEventListener("keydown", (event) => {
    const target = event.target;
    const editing = target instanceof HTMLElement && (target.isContentEditable || ["INPUT", "SELECT", "TEXTAREA"].includes(target.tagName));
    if (editing || event.altKey || event.ctrlKey || event.metaKey) return;
    if (event.code === "Space") {
      if (target instanceof HTMLElement && target.tagName === "BUTTON") return;
      event.preventDefault();
      if (clickAdvance) step(1);
      else setPlaying(!playing);
    } else if (event.key === "ArrowLeft") {
      event.preventDefault();
      step(-1);
    } else if (event.key === "ArrowRight") {
      event.preventDefault();
      step(1);
    } else if (event.key === "Home") {
      event.preventDefault();
      seekCue(0);
    } else if (event.key === "End") {
      event.preventDefault();
      seekCue(cues.length - 1);
    }
  });
  const colorScheme = window.matchMedia("(prefers-color-scheme: dark)");
  colorScheme.addEventListener?.("change", () => {
    if (themeSelect.value === "auto") renderCue();
  });
  renderCue();
}
