/* Lockdot site. Small, dependency-free. Respects reduced motion. */
(function () {
  "use strict";
  var root = document.documentElement;
  var calm = window.matchMedia && matchMedia("(prefers-reduced-motion: reduce)").matches;
  var $ = function (s, el) { return (el || document).querySelector(s); };
  var $$ = function (s, el) { return Array.prototype.slice.call((el || document).querySelectorAll(s)); };
  var sleep = function (ms) { return new Promise(function (r) { setTimeout(r, ms); }); };

  /* ---------- theme ---------- */
  var themeBtns = $$(".themes button");
  function setTheme(t, save) {
    root.dataset.theme = t;
    themeBtns.forEach(function (b) { b.setAttribute("aria-pressed", String(b.dataset.t === t)); });
    if (save) { try { localStorage.setItem("lockdot-theme", t); } catch (e) {} }
    rain(t === "linux");
    var ttl = $("#wttl");
    if (ttl) ttl.textContent = t === "linux" ? "~/firefox  [frozen]" : "Firefox";
  }
  themeBtns.forEach(function (b) { b.addEventListener("click", function () { setTheme(b.dataset.t, true); }); });

  /* ---------- download button follows the visitor's OS ---------- */
  var ua = navigator.userAgent;
  var os = /Win/.test(ua) ? "Windows" : /Mac|iPhone|iPad/.test(ua) ? "macOS" : "Linux";
  var dl = $("#dlbtn span");
  if (dl) dl.textContent = "Download for " + os;
  var others = ["Linux", "Windows", "macOS"].filter(function (o) { return o !== os; });
  var oa = $('[data-o="a"]'), ob = $('[data-o="b"]');
  if (oa && ob) { oa.textContent = others[0]; ob.textContent = others[1]; }

  /* ---------- reveal on scroll ---------- */
  if ("IntersectionObserver" in window && !calm) {
    var io = new IntersectionObserver(function (es) {
      es.forEach(function (e) { if (e.isIntersecting) { e.target.classList.add("in"); io.unobserve(e.target); } });
    }, { rootMargin: "0px 0px -6% 0px" });
    $$(".rv").forEach(function (el) { io.observe(el); });
  } else {
    $$(".rv").forEach(function (el) { el.classList.add("in"); });
  }

  /* ---------- unlock demo ---------- */
  var win = $("#win");
  if (win) {
    var st = $("#mst"), dots = $$(".dots i", win), keys = {}, pwd = $("#pwd");
    $$(".keys b", win).forEach(function (k) { if (k.textContent) keys[k.textContent] = k; });
    var ways = $$("#ways button"), order = ["pin", "pattern", "password", "finger"];
    var mode = "pin", gen = 0, picked = false;
    var prompt = { pin: "Enter your PIN", pattern: "Draw your pattern", password: "Enter your password", finger: "Use your fingerprint" };

    function status(t, c) { st.textContent = t; st.className = "st" + (c ? " " + c : ""); }
    function reset() {
      win.classList.remove("ok", "no");
      dots.forEach(function (d) { d.classList.remove("f"); });
      if (pwd) pwd.textContent = "";
      status(prompt[mode]);
    }
    function show(m) {
      mode = m; gen++;
      ways.forEach(function (b) { b.setAttribute("aria-pressed", String(b.dataset.m === m)); });
      $$(".mth", win).forEach(function (el) {
        el.classList.remove("on");
        if (el.dataset.m === m) { void el.offsetWidth; el.classList.add("on"); }
      });
      reset();
      if (!calm) play(gen);
    }
    async function granted(g) {
      win.classList.add("ok"); status("Unlocked", "ok");
      await sleep(1600);
      if (g !== gen) return;
      if (!picked) show(order[(order.indexOf(mode) + 1) % order.length]);
      else show(mode);
    }
    async function play(g) {
      await sleep(700);
      if (g !== gen) return;
      if (mode === "pin") {
        var tries = [["7", "3", "1", "9"], ["2", "4", "6", "8"]];
        for (var t = 0; t < 2; t++) {
          for (var i = 0; i < 4; i++) {
            await sleep(330 + Math.random() * 200);
            if (g !== gen) return;
            var k = keys[tries[t][i]];
            k.classList.add("hit");
            setTimeout(function (k) { k.classList.remove("hit"); }.bind(null, k), 170);
            dots[i].classList.add("f");
          }
          await sleep(320);
          if (g !== gen) return;
          if (t === 0) {
            win.classList.add("no"); status("Wrong PIN. Try again", "no");
            await sleep(900);
            if (g !== gen) return;
            win.classList.remove("no");
            dots.forEach(function (d) { d.classList.remove("f"); });
            status(prompt.pin);
          }
        }
        return granted(g);
      }
      if (mode === "pattern") { await sleep(2300); if (g === gen) granted(g); return; }
      if (mode === "password") {
        for (var j = 0; j < 9; j++) {
          await sleep(140 + Math.random() * 120);
          if (g !== gen) return;
          pwd.textContent += "\u2022";
        }
        await sleep(400);
        if (g === gen) granted(g);
        return;
      }
      if (mode === "finger") { await sleep(1900); if (g === gen) granted(g); }
    }
    ways.forEach(function (b) { b.addEventListener("click", function () { picked = true; show(b.dataset.m); }); });

    // Only animate while the demo is on screen.
    var visible = true;
    if ("IntersectionObserver" in window) {
      new IntersectionObserver(function (es) {
        var v = es[0].isIntersecting;
        if (v && !visible) show(mode); else if (!v) gen++;
        visible = v;
      }).observe(win);
    }
    show("pin");
  }

  /* ---------- Linux theme: faint falling cipher, ~12 fps ---------- */
  var cv = $("#fx"), ctx = cv && cv.getContext && cv.getContext("2d"), running = false, cols = [], W = 0, H = 0, last = 0;
  var GLYPHS = "0123456789ABCDEF<>/{}[]=+*#";
  function size() {
    if (!cv) return;
    W = cv.width = innerWidth; H = cv.height = innerHeight;
    cols = [];
    for (var i = 0; i < Math.ceil(W / 30); i++) cols.push({ y: Math.random() * H, v: .5 + Math.random(), on: Math.random() < .3 });
  }
  function frame(t) {
    if (!running) return;
    requestAnimationFrame(frame);
    if (document.hidden || t - last < 80) return;
    last = t;
    ctx.fillStyle = "rgba(5,6,5,.2)"; ctx.fillRect(0, 0, W, H);
    ctx.font = "14px ui-monospace,monospace"; ctx.fillStyle = "rgba(200,245,66,.5)";
    for (var i = 0; i < cols.length; i++) {
      var c = cols[i]; if (!c.on) continue;
      ctx.fillText(GLYPHS[(Math.random() * GLYPHS.length) | 0], i * 30, c.y);
      c.y += 14 * c.v;
      if (c.y > H + 20) { c.y = -20; c.on = Math.random() < .3; }
    }
  }
  function rain(on) {
    if (!ctx || calm) return;
    if (on && !running) { running = true; size(); requestAnimationFrame(frame); }
    else if (!on && running) { running = false; ctx.clearRect(0, 0, W, H); }
  }
  addEventListener("resize", function () { if (running) size(); });

  setTheme(root.dataset.theme || "mac", false);

  /* ---------- signature ---------- */
  if (!window.console) return;
  var name = ["  ___      _ _         _   ", " / __| __ _(_) |____ _| |_ ", " \\__ \\/ _` | | / / _` |  _|", " |___/\\__,_|_|_\\_\\__,_|\\__|"].join("\n");
  var sloth = ["      .-\"\"\"\"\"-.", "     / .===. \\", "     \\/ 6 6 \\/", "     ( \\___/ )", " ___ooo__V__ooo___", "   zzz...  guarding your apps, slowly"].join("\n");
  var f = "font-family:monospace;";
  console.log("%c" + name, f + "color:#c8f542;font-weight:bold");
  console.log("%c" + sloth, f + "color:#7ee0a5");
  console.log("%cLockdot: lock any app, like your phone. Built by Saikat Roy.", f + "color:#888");
  console.log("%cStar      https://github.com/saikatnjm/Lockdot\nCoffee    https://buymeacoffee.com/njmsaikat\nPortfolio https://saikatroy.netlify.app/", f + "color:#888");
})();
