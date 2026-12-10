const picker = document.querySelector("[data-picker]");

function choose(select, value) {
  if ([...select.options].some((option) => option.value === value)) select.value = value;
}

if (picker) {
  const version = picker.querySelector("[data-version]");
  const platform = picker.querySelector("[data-platform]");
  const list = picker.querySelector("[data-builds]");
  const rows = [...list.querySelectorAll(".build-row")];
  const empty = picker.querySelector("[data-builds-empty]");
  const asked = new URLSearchParams(location.search);
  choose(version, asked.get("version"));
  choose(platform, document.documentElement.dataset.platform);

  function show() {
    const shown = rows.filter((row) => row.dataset.version === version.value && row.dataset.platform === platform.value);
    for (const row of rows) {
      row.hidden = !shown.includes(row);
      row.classList.toggle("is-latest", row === shown[0]);
    }
    empty.hidden = shown.length > 0;
    document.documentElement.dataset.platform = platform.value;
    picker.querySelectorAll("[data-runs-on]").forEach((item) => { item.hidden = item.dataset.runsOn !== platform.value; });
    picker.querySelectorAll("[data-platform-only]").forEach((item) => { item.hidden = item.dataset.platformOnly !== platform.value; });
    if (version.value) {
      const url = new URL(location.href);
      url.searchParams.set("version", version.value);
      url.searchParams.set("platform", platform.value);
      history.replaceState(null, "", url);
    }
  }

  version.addEventListener("change", show);
  platform.addEventListener("change", show);
  list.classList.add("is-ready");
  show();
}
