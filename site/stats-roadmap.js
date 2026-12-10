const editor = document.querySelector("[data-roadmap-editor]");
const dialog = document.querySelector("#milestone-dialog");

if (editor && dialog) {
  const bar = editor.querySelector(".roadmap-bar");
  const track = bar.querySelector(".roadmap-track");
  const number = editor.querySelector(".roadmap-number");
  const knob = bar.querySelector(".roadmap-knob");
  const ghost = bar.querySelector(".roadmap-ghost");
  const form = dialog.querySelector("form");
  const heading = dialog.querySelector("h2");
  const keep = dialog.querySelector("[data-keep]");
  const remove = dialog.querySelector("[data-delete]");
  const REACH = 18;
  const DRAG = 4;

  const percentAt = (clientX, step) => {
    const box = track.getBoundingClientRect();
    const value = ((clientX - box.left) / box.width) * 100;
    return Math.min(100, Math.max(0, Math.round(value / step) * step));
  };
  const text = (value) => `${Math.round(value * 10) / 10}`;

  const send = async (fields) => {
    const data = fields instanceof FormData ? fields : new FormData();
    if (!(fields instanceof FormData)) for (const [key, value] of Object.entries(fields)) data.set(key, value);
    const response = await fetch(form.getAttribute("action"), { method: "POST", body: data });
    if (!response.ok) {
      alert(await response.text());
      return;
    }
    location.reload();
  };

  const open = (mark, percent) => {
    form.reset();
    heading.textContent = mark ? "Edit milestone" : "New milestone";
    form.elements.id.value = mark ? mark.dataset.id : "";
    form.elements.title.value = mark ? mark.dataset.title : "";
    form.elements.description.value = mark ? mark.dataset.description : "";
    form.elements.percent.value = text(mark ? Number(mark.dataset.percent) : percent);
    const uploaded = mark?.dataset.icon === "upload";
    keep.hidden = !uploaded;
    if (uploaded) keep.querySelector("img").src = mark.querySelector(".roadmap-icon img").src;
    const choice = uploaded ? "keep" : (mark?.dataset.icon ?? "");
    for (const radio of form.elements.preset) radio.checked = radio.value === choice;
    remove.hidden = !mark;
    dialog.showModal();
    form.elements.title.focus();
  };

  form.addEventListener("submit", (event) => {
    event.preventDefault();
    const data = new FormData(form);
    if (data.get("id") === "") data.delete("id");
    send(data);
  });
  dialog.querySelector("[data-close]").addEventListener("click", () => dialog.close());
  remove.addEventListener("click", () => {
    if (confirm(`Delete ${form.elements.title.value}? This can't be undone.`)) send({ action: "delete", id: form.elements.id.value });
  });
  document.querySelector("[data-new-milestone]")?.addEventListener("click", (event) => {
    event.preventDefault();
    open(null, 50);
  });

  const setProgress = (value) => {
    bar.style.setProperty("--progress", `${value}%`);
    number.firstChild.textContent = text(value);
    knob.setAttribute("aria-valuenow", value);
    for (const mark of bar.querySelectorAll(".roadmap-mark")) {
      const reached = Number(mark.dataset.percent) <= value;
      mark.classList.toggle("roadmap-mark--reached", reached);
      mark.classList.toggle("roadmap-mark--ahead", !reached);
    }
  };
  const saveProgress = () => send({ action: "progress", progress: knob.getAttribute("aria-valuenow") });

  knob.addEventListener("pointerdown", (event) => {
    event.preventDefault();
    knob.setPointerCapture(event.pointerId);
    const move = (moved) => setProgress(percentAt(moved.clientX, 1));
    knob.addEventListener("pointermove", move);
    knob.addEventListener("pointerup", () => {
      knob.removeEventListener("pointermove", move);
      saveProgress();
    }, { once: true });
  });
  let saving;
  knob.addEventListener("keydown", (event) => {
    const step = event.shiftKey ? 0.1 : 1;
    const change = { ArrowRight: step, ArrowUp: step, ArrowLeft: -step, ArrowDown: -step }[event.key];
    if (change === undefined) return;
    event.preventDefault();
    const value = Math.min(100, Math.max(0, Math.round((Number(knob.getAttribute("aria-valuenow")) + change) * 10) / 10));
    setProgress(value);
    clearTimeout(saving);
    saving = setTimeout(saveProgress, 700);
  });

  for (const mark of bar.querySelectorAll(".roadmap-mark")) {
    const icon = mark.querySelector(".roadmap-icon");
    const label = mark.querySelector(".roadmap-label");
    icon.tabIndex = 0;
    icon.setAttribute("role", "button");
    icon.setAttribute("aria-label", `Edit ${mark.dataset.title}`);
    icon.addEventListener("keydown", (event) => {
      if (event.key === "Enter" || event.key === " ") {
        event.preventDefault();
        open(mark);
      }
    });
    label.addEventListener("click", () => open(mark));
    icon.addEventListener("pointerdown", (event) => {
      event.preventDefault();
      icon.setPointerCapture(event.pointerId);
      const startX = event.clientX;
      let dragging = false;
      let percent = Number(mark.dataset.percent);
      const move = (moved) => {
        if (!dragging && Math.abs(moved.clientX - startX) < DRAG) return;
        dragging = true;
        mark.classList.add("roadmap-mark--dragging");
        percent = percentAt(moved.clientX, 1);
        mark.style.setProperty("--at", `${percent}%`);
        label.querySelector("b").textContent = `${text(percent)}%`;
      };
      icon.addEventListener("pointermove", move);
      icon.addEventListener("pointerup", () => {
        icon.removeEventListener("pointermove", move);
        if (dragging) send({ action: "save", id: mark.dataset.id, title: mark.dataset.title, percent: text(percent) });
        else open(mark);
      }, { once: true });
    });
  }

  const nearTrack = (event) => {
    if (event.target.closest(".roadmap-icon, .roadmap-label, .roadmap-knob")) return false;
    const box = track.getBoundingClientRect();
    return event.clientY > box.top - REACH && event.clientY < box.bottom + REACH && event.clientX >= box.left && event.clientX <= box.right;
  };
  bar.addEventListener("pointermove", (event) => {
    if (!nearTrack(event)) {
      ghost.hidden = true;
      return;
    }
    const percent = percentAt(event.clientX, 1);
    ghost.hidden = false;
    ghost.style.setProperty("--at", `${percent}%`);
    ghost.querySelector("b").textContent = `${text(percent)}%`;
  });
  bar.addEventListener("pointerleave", () => {
    ghost.hidden = true;
  });
  bar.addEventListener("click", (event) => {
    if (nearTrack(event)) open(null, percentAt(event.clientX, 1));
  });
}
