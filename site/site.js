const calm = window.matchMedia("(prefers-reduced-motion: reduce)");
const MEGABYTES_PER_BLOCK = 32;
const BLOCK_STEP_MS = 16;
const CHUNKS_PER_SIDE = 32;
const CHUNK_PIXELS = 16;
const PLAYBACK_SPEED = 4;
const ANSWER_MS = 280;
const ANSWER_EASING = "cubic-bezier(0.2, 0, 0, 1)";
const COUNT_MS = 700;
const HIDDEN_SIDES_KEY = "bench-hidden-sides";
const THEME_BLOCK_PIXELS = 64;
const THEME_BLOCK_MS = 200;
const THEME_WAVE_MS = 320;
const THEME_JITTER_MS = 60;

function whenSeen(element, start) {
  const watcher = new IntersectionObserver((entries) => {
    if (entries.some((entry) => entry.isIntersecting)) {
      watcher.disconnect();
      start();
    }
  }, { threshold: 0.4 });
  watcher.observe(element);
}

function animate(duration, step) {
  const token = {};
  const start = performance.now();
  function frame(now) {
    if (token.stopped) return;
    const progress = calm.matches ? 1 : Math.min(1, (now - start) / duration);
    step(progress);
    if (progress < 1) requestAnimationFrame(frame);
  }
  requestAnimationFrame(frame);
  return token;
}

function setUpWalls(walls) {
  const switcher = walls.closest(".media-stack").querySelector(".switch");
  const buttons = [...switcher.querySelectorAll("button")];
  let scene = "mobs";
  let runs = [];
  function build() {
    runs.forEach((run) => { run.stopped = true; });
    runs = [...walls.querySelectorAll(".wall")].map((wall) => {
      const target = Number(wall.dataset[scene]);
      const count = Math.ceil(target / MEGABYTES_PER_BLOCK);
      wall.querySelector(".wall-blocks").replaceChildren(...Array.from({ length: count }, (_, i) => {
        const block = document.createElement("span");
        block.style.setProperty("--i", i);
        return block;
      }));
      const label = wall.querySelector("[data-amount]");
      return animate(count * BLOCK_STEP_MS + 220, (progress) => {
        label.textContent = `${Math.round(target * progress).toLocaleString("en-US")} MB`;
      });
    });
    walls.classList.remove("is-building");
    void walls.offsetWidth;
    walls.classList.add("is-building");
  }
  buttons.forEach((button) => {
    button.addEventListener("click", () => {
      scene = button.dataset.scene;
      buttons.forEach((other) => other.setAttribute("aria-pressed", String(other === button)));
      build();
    });
  });
  switcher.hidden = false;
  whenSeen(walls, build);
}

function chunkOrder() {
  const centre = (CHUNKS_PER_SIDE - 1) / 2;
  const cells = [];
  for (let z = 0; z < CHUNKS_PER_SIDE; z++) {
    for (let x = 0; x < CHUNKS_PER_SIDE; x++) {
      const wobble = Math.abs(Math.sin(x * 12.9898 + z * 78.233) * 43758.5453) % 1;
      cells.push({ x, z, key: Math.hypot(x - centre, z - centre) + wobble * 3 });
    }
  }
  return cells.sort((a, b) => a.key - b.key);
}

function setUpChunks(stack) {
  const image = new Image();
  image.src = "./images/world-map.png";
  const order = chunkOrder();
  const maps = [...stack.querySelectorAll(".map")].map((map) => {
    const canvas = map.querySelector("canvas");
    const clock = map.querySelector("[data-clock]");
    return { context: canvas.getContext("2d"), clock, seconds: Number(clock.dataset.seconds), drawn: 0 };
  });
  const again = stack.querySelector("[data-chunks-again]");
  let runs = [];
  function race() {
    runs.forEach((run) => { run.stopped = true; });
    runs = maps.map((map) => {
      map.context.clearRect(0, 0, map.context.canvas.width, map.context.canvas.height);
      map.drawn = 0;
      return animate((map.seconds * 1000) / PLAYBACK_SPEED, (progress) => {
        const target = Math.round(order.length * progress);
        for (; map.drawn < target; map.drawn++) {
          const { x, z } = order[map.drawn];
          const px = x * CHUNK_PIXELS;
          const pz = z * CHUNK_PIXELS;
          map.context.drawImage(image, px, pz, CHUNK_PIXELS, CHUNK_PIXELS, px, pz, CHUNK_PIXELS, CHUNK_PIXELS);
        }
        map.clock.textContent = `${(map.seconds * progress).toFixed(1)} s`;
      });
    });
  }
  maps.forEach((map) => { map.context.imageSmoothingEnabled = false; });
  stack.classList.add("is-live");
  again.hidden = false;
  again.addEventListener("click", race);
  image.decode().then(() => whenSeen(stack, race));
}

function setUpReplay(replay) {
  const again = replay.parentElement.querySelector("[data-replay-again]");
  function play() {
    replay.classList.remove("is-playing");
    void replay.offsetWidth;
    replay.classList.add("is-playing");
  }
  again.hidden = false;
  again.addEventListener("click", play);
  whenSeen(replay, play);
}

function setUpFolder(folder) {
  whenSeen(folder, () => folder.classList.add("is-dropping"));
}

function setUpCopy(button) {
  button.hidden = false;
  button.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(button.dataset.copy);
      button.textContent = "Copied";
    } catch {
      button.textContent = "Select it";
    }
    setTimeout(() => { button.textContent = "Copy"; }, 1600);
  });
}

function setUpThemeToggle(button) {
  const systemDark = window.matchMedia("(prefers-color-scheme: dark)");
  let swapping = false;
  button.addEventListener("click", () => {
    if (swapping) return;
    const current = document.documentElement.dataset.theme ?? (systemDark.matches ? "dark" : "light");
    const next = current === "dark" ? "light" : "dark";
    const apply = () => {
      document.documentElement.dataset.theme = next;
      try {
        localStorage.setItem("theme", next);
      } catch {}
    };
    if (calm.matches) {
      apply();
      return;
    }
    swapping = true;
    swapThroughBlocks(button, next, apply).finally(() => { swapping = false; });
  });
}

function setUpMenu(menu) {
  const opener = document.querySelector("[data-menu-open]");
  const wide = window.matchMedia("(min-width: 60.0625rem)");
  opener.addEventListener("click", () => {
    menu.showModal();
    opener.setAttribute("aria-expanded", "true");
  });
  menu.addEventListener("close", () => opener.setAttribute("aria-expanded", "false"));
  menu.addEventListener("click", (event) => {
    const box = menu.getBoundingClientRect();
    const outside = event.target === menu && (event.clientX < box.left || event.clientX > box.right || event.clientY < box.top || event.clientY > box.bottom);
    if (outside || event.target.closest("[data-menu-close], [data-theme-toggle]")) menu.close();
  });
  wide.addEventListener("change", () => {
    if (wide.matches) menu.close();
  });
}

function swapThroughBlocks(origin, next, apply) {
  const layer = document.createElement("div");
  layer.className = `theme-blocks theme-blocks--${next}`;
  layer.setAttribute("aria-hidden", "true");
  const columns = Math.ceil(window.innerWidth / THEME_BLOCK_PIXELS);
  const rows = Math.ceil(window.innerHeight / THEME_BLOCK_PIXELS);
  layer.style.gridTemplateColumns = `repeat(${columns}, ${THEME_BLOCK_PIXELS}px)`;
  const box = origin.getBoundingClientRect();
  const originX = box.left + box.width / 2;
  const originY = box.top + box.height / 2;
  const farthest = Math.max(...[[0, 0], [window.innerWidth, 0], [0, window.innerHeight], [window.innerWidth, window.innerHeight]].map(([x, y]) => Math.hypot(x - originX, y - originY)));
  const blocks = [];
  for (let row = 0; row < rows; row += 1) {
    for (let column = 0; column < columns; column += 1) {
      const block = document.createElement("span");
      const distance = Math.hypot((column + 0.5) * THEME_BLOCK_PIXELS - originX, (row + 0.5) * THEME_BLOCK_PIXELS - originY);
      const jitter = ((row * 31 + column * 17) % 7) / 6 * THEME_JITTER_MS;
      blocks.push({ block, delay: distance / farthest * THEME_WAVE_MS + jitter });
      layer.append(block);
    }
  }
  document.body.append(layer);
  const play = (from, to, easing) => Promise.all(blocks.map(({ block, delay }) => block.animate([{ transform: `scale(${from})` }, { transform: `scale(${to})` }], { duration: THEME_BLOCK_MS, delay, easing, fill: "both" }).finished));
  return play(0, 1, "cubic-bezier(0.16, 1, 0.3, 1)")
    .then(() => {
      apply();
      return play(1, 0, "cubic-bezier(0.65, 0, 0.35, 1)");
    })
    .catch(apply)
    .finally(() => layer.remove());
}

function setUpBench(panels) {
  const format = (value, decimals) => value.toLocaleString("en-US", { minimumFractionDigits: decimals, maximumFractionDigits: decimals });
  const counters = [...panels.querySelectorAll("[data-count]")].map((element) => ({ element, target: Number(element.dataset.count), decimals: Number(element.dataset.decimals) }));
  counters.forEach(({ element, decimals }) => { element.textContent = format(0, decimals); });
  panels.classList.add("is-live");
  whenSeen(panels, () => {
    panels.classList.add("is-growing");
    counters.forEach(({ element, target, decimals }) => animate(COUNT_MS, (progress) => {
      element.textContent = format(target * (1 - (1 - progress) ** 3), decimals);
    }));
  });
}

function readHiddenSides() {
  try {
    return new Set(JSON.parse(localStorage.getItem(HIDDEN_SIDES_KEY) ?? "[]"));
  } catch {
    return new Set();
  }
}

const TIE_BAND = 0.05;

function times(ratio) {
  return `${(Math.round(ratio * 10) / 10).toFixed(1)}×`;
}

function showVerdict(panel) {
  const verdict = panel.querySelector(".bench-verdict");
  const calcite = Number(panel.querySelector(".bench-bar--calcite").dataset.value);
  const rivals = [...panel.querySelectorAll(".bench-bar[data-value]:not([hidden]):not(.bench-bar--calcite)")];
  verdict.hidden = rivals.length === 0;
  if (verdict.hidden) return;
  const best = rivals.reduce((low, row) => (Number(row.dataset.value) < Number(low.dataset.value) ? row : low));
  const rival = Number(best.dataset.value);
  const name = best.querySelector(".bench-name").textContent;
  const ratio = rival / calcite;
  if (Math.abs(ratio - 1) < TIE_BAND) {
    verdict.className = "bench-verdict bench-verdict--tie";
    verdict.innerHTML = `<b>Same</b> as ${name}`;
  } else if (ratio > 1) {
    verdict.className = "bench-verdict bench-verdict--win";
    verdict.innerHTML = `<b>${times(ratio)}</b> ${panel.dataset.better} ${name}`;
  } else {
    verdict.className = "bench-verdict bench-verdict--loss";
    verdict.innerHTML = `<b>${times(1 / ratio)}</b> ${panel.dataset.worse} ${name}`;
  }
}

function setUpSides(group) {
  const buttons = [...group.querySelectorAll("[data-side]")];
  const rows = [...document.querySelectorAll(".bench-bar[data-side]")];
  const panels = [...document.querySelectorAll(".bench-panel")];
  const show = (hidden) => {
    buttons.forEach((button) => button.setAttribute("aria-pressed", String(!hidden.has(button.dataset.side))));
    rows.forEach((row) => { row.hidden = hidden.has(row.dataset.side); });
    panels.forEach((panel) => {
      const shown = [...panel.querySelectorAll(".bench-bar[data-value]:not([hidden])")];
      const peak = Math.max(...shown.map((row) => Number(row.dataset.value)));
      shown.forEach((row) => row.style.setProperty("--share", (Number(row.dataset.value) / peak).toFixed(4)));
      showVerdict(panel);
    });
  };
  buttons.forEach((button) => button.addEventListener("click", () => {
    const hidden = new Set(buttons.filter((other) => other.getAttribute("aria-pressed") === "false").map((other) => other.dataset.side));
    if (hidden.has(button.dataset.side)) hidden.delete(button.dataset.side); else hidden.add(button.dataset.side);
    show(hidden);
    try { localStorage.setItem(HIDDEN_SIDES_KEY, JSON.stringify([...hidden])); } catch {}
  }));
  show(readHiddenSides());
  group.hidden = false;
}

function setUpTabs(list) {
  const tabs = [...list.querySelectorAll("[role=tab]")];
  const tests = tabs.map((tab) => document.getElementById(tab.getAttribute("aria-controls")));
  const select = (chosen) => {
    tabs.forEach((tab, index) => {
      const on = tab === chosen;
      tab.setAttribute("aria-selected", String(on));
      tab.tabIndex = on ? 0 : -1;
      tests[index].hidden = !on;
    });
  };
  const choose = (tab) => {
    select(tab);
    history.replaceState(null, "", `#${tab.dataset.test}`);
  };
  tabs.forEach((tab, index) => {
    tab.addEventListener("click", () => choose(tab));
    tab.addEventListener("keydown", (event) => {
      const step = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
      if (!step) return;
      const next = tabs[(index + step + tabs.length) % tabs.length];
      choose(next);
      next.focus();
    });
  });
  tests.forEach((test, index) => {
    test.setAttribute("role", "tabpanel");
    test.setAttribute("aria-labelledby", tabs[index].id);
  });
  select(tabs.find((tab) => `#${tab.dataset.test}` === location.hash) ?? tabs[0]);
  document.body.dataset.benchTabbed = "";
  list.hidden = false;
}

function setUpAnswer(details) {
  const summary = details.querySelector("summary");
  let running = null;
  summary.addEventListener("click", (event) => {
    if (calm.matches) return;
    event.preventDefault();
    const from = details.offsetHeight;
    const opening = running ? !running.opening : !details.open;
    running?.animation.cancel();
    details.open = true;
    const to = opening ? details.offsetHeight : summary.offsetHeight;
    details.style.overflow = "clip";
    const animation = details.animate({ height: [`${from}px`, `${to}px`] }, { duration: ANSWER_MS, easing: ANSWER_EASING });
    running = { animation, opening };
    animation.onfinish = () => {
      details.open = opening;
      details.style.overflow = "";
      running = null;
    };
  });
}

document.querySelectorAll("[data-walls]").forEach(setUpWalls);
document.querySelectorAll("[data-chunks]").forEach(setUpChunks);
document.querySelectorAll("[data-replay]").forEach(setUpReplay);
document.querySelectorAll("[data-folder]").forEach(setUpFolder);
document.querySelectorAll("[data-copy]").forEach(setUpCopy);
document.querySelectorAll("[data-theme-toggle]").forEach(setUpThemeToggle);
document.querySelectorAll("[data-menu]").forEach(setUpMenu);
document.querySelectorAll(".faq details").forEach(setUpAnswer);
document.querySelectorAll("[data-bench]").forEach(setUpBench);
document.querySelectorAll("[data-bench-sides]").forEach(setUpSides);
document.querySelectorAll("[data-bench-tabs]").forEach(setUpTabs);
