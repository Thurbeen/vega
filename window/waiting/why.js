function show() {
  const why = decodeURIComponent(location.hash.slice(1));
  if (why) document.getElementById("why").textContent = why;
}
addEventListener("hashchange", show);
show();
