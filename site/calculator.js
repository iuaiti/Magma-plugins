const data = JSON.parse(document.getElementById("calculator-data").textContent);
const panel = document.querySelector("[data-calc]");
const memoryInput = panel.querySelector('[data-input="memory"]');
const coresInput = panel.querySelector('[data-input="cores"]');
const playersSwitch = panel.querySelector("[data-players]");
const sides = ["calcite", "vanilla"].map((key) => ({ key, root: panel.querySelector(`[data-side="${key}"]`) }));
const win = panel.querySelector("[data-win]");
let players = data.players.start;

function setUpRange(input, range, start) {
  input.min = range.min;
  input.max = range.max;
  input.step = 1;
  input.value = start;
}

function trimmed(value) {
  return value >= 10 ? String(Math.round(value)) : String(Math.round(value * 10) / 10);
}

function plural(count, one, many) {
  return `${count.toLocaleString("en-US")} ${count === 1 ? one : many}`;
}

function fit(load, key, memoryGb, cores) {
  const memoryMb = load[`${key}_mb`];
  const cpu = load[`${key}_cpu`];
  const byMemory = Math.max(0, Math.floor((memoryGb * 1024 - data.reserve_mb) / memoryMb));
  const byCpu = Math.floor((cores * 100 * data.cpu_fill) / cpu);
  const servers = Math.min(byMemory, byCpu);
  return { servers, byMemory, byCpu, usedGb: (servers * memoryMb) / 1024, usedCores: (servers * cpu) / 100 };
}

function limitText(result) {
  if (result.servers === 0) return result.byMemory === 0 ? "Not enough memory for one server." : "Not enough CPU for one server.";
  if (result.byMemory === result.byCpu) return "Memory and CPU run out together.";
  return result.byMemory < result.byCpu ? "Memory runs out first." : "CPU runs out first.";
}

function fillBlocks(field, count) {
  const blocks = field.children;
  while (blocks.length > count) blocks[blocks.length - 1].remove();
  const added = [];
  for (let i = blocks.length; i < count; i += 1) {
    const block = document.createElement("span");
    block.style.setProperty("--i", added.length);
    added.push(block);
  }
  field.append(...added);
}

function showSide(side, result, memoryGb, cores) {
  const root = side.root;
  root.querySelector("[data-count]").textContent = result.servers.toLocaleString("en-US");
  root.querySelector("[data-unit]").textContent = result.servers === 1 ? "server" : "servers";
  root.querySelector("[data-players-total]").textContent = result.servers === 0 ? "No players" : plural(result.servers * players, "player", "players");
  fillBlocks(root.querySelector("[data-blocks]"), result.servers);
  root.querySelector('[data-meter-text="memory"]').textContent = `${trimmed(result.usedGb)} of ${memoryGb} GB`;
  root.querySelector('[data-meter-text="cpu"]').textContent = `${trimmed(result.usedCores)} of ${plural(cores, "core", "cores")}`;
  root.querySelector('[data-meter="memory"]').style.setProperty("--share", result.usedGb / memoryGb);
  root.querySelector('[data-meter="cpu"]').style.setProperty("--share", result.usedCores / cores);
  root.querySelector('[data-cap="memory"]').style.setProperty("--share", 1 - data.reserve_mb / 1024 / memoryGb);
  root.querySelector('[data-cap="cpu"]').style.setProperty("--share", data.cpu_fill);
  root.querySelector("[data-limit]").textContent = limitText(result);
}

function showWin(calcite, vanilla) {
  if (calcite.servers === vanilla.servers) {
    win.hidden = true;
    return;
  }
  win.hidden = false;
  if (vanilla.servers === 0) {
    win.innerHTML = "<b>Only Calcite</b> fits";
    return;
  }
  win.innerHTML = `<b>${trimmed(calcite.servers / vanilla.servers)}×</b> more servers`;
}

function showRange(input, text) {
  const share = (input.value - input.min) / (input.max - input.min);
  input.style.setProperty("--fill", share);
  panel.querySelector(`[data-show="${input.dataset.input}"]`).textContent = text;
}

function update() {
  const memoryGb = Number(memoryInput.value);
  const cores = Number(coresInput.value);
  showRange(memoryInput, `${memoryGb} GB`);
  showRange(coresInput, plural(cores, "core", "cores"));
  const load = data.loads.find((entry) => entry.players === players);
  const results = sides.map((side) => fit(load, side.key, memoryGb, cores));
  sides.forEach((side, i) => showSide(side, results[i], memoryGb, cores));
  showWin(results[0], results[1]);
}

function setUpPlayers() {
  playersSwitch.replaceChildren(...data.loads.map((load) => {
    const button = document.createElement("button");
    button.type = "button";
    button.textContent = load.players;
    button.setAttribute("aria-pressed", String(load.players === players));
    button.addEventListener("click", () => {
      players = load.players;
      playersSwitch.querySelectorAll("button").forEach((other) => other.setAttribute("aria-pressed", String(other === button)));
      update();
    });
    return button;
  }));
}

setUpRange(memoryInput, { min: data.memory.min_gb, max: data.memory.max_gb }, data.memory.start_gb);
setUpRange(coresInput, data.cores, data.cores.start);
setUpPlayers();
memoryInput.addEventListener("input", update);
coresInput.addEventListener("input", update);
update();
panel.classList.add("is-live");
