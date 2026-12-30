function show() {
  const why = decodeURIComponent(location.hash.slice(1));
  if (!why) return;
  document.getElementById("state").textContent = "VEGA cannot start";
  document.getElementById("why").textContent = why;
}
addEventListener("hashchange", show);
show();
