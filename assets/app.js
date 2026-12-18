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
    fade = FADE[t] || FADE.mac;
    rain(true);
    var ttl = $("#wttl");
    if (ttl) ttl.textContent = t === "linux" ? "~/firefox  [frozen]" : "Firefox";
  }
  themeBtns.forEach(function (b) { b.addEventListener("click", function () { setTheme(b.dataset.t, true); }); });

  /* ---------- download buttons start the visitor's file directly ---------- */
  var ua = navigator.userAgent;
  var os = /Win/.test(ua) ? "Windows" : /Mac|iPhone|iPad/.test(ua) ? "macOS" : "Linux";
  var dl = $("#dlbtn span");
  if (dl) dl.textContent = "Download for " + os;
  var others = ["Linux", "Windows", "macOS"].filter(function (o) { return o !== os; });
  var oa = $('[data-o="a"]'), ob = $('[data-o="b"]');
  if (oa && ob) { oa.textContent = others[0]; ob.textContent = others[1]; }
  var pick = {
    Windows: /windows.*\.zip$/, macOS: /macos.*\.zip$/,
    Linux: /\.deb$/, LinuxTar: /linux.*\.tar\.gz$/
  };
  function wire(files) {
    function url(k) { var a = files.filter(function (f) { return pick[k].test(f.name); })[0]; return a && a.url; }
    var mine = url(os);
    if (mine) $$('a.btn[href$="/releases/latest"]').forEach(function (a) { a.href = mine; a.setAttribute("download", ""); });
    [[oa, others[0]], [ob, others[1]]].forEach(function (p) { var u = p[0] && url(p[1]); if (u) p[0].href = u; });
    var tar = url("LinuxTar"), other = $("p.other");
    if (os === "Linux" && tar && other && !$("#dltar")) {
      other.insertAdjacentHTML("beforeend", ' &middot; <a id="dltar" href="' + tar + '">Other Linux (.tar.gz)</a>');
    }
  }
  try {
    var cached = JSON.parse(sessionStorage.getItem("lockdot-dl") || "null");
    if (cached) wire(cached);
    else fetch("https://api.github.com/repos/saikatnjm/Lockdot/releases/latest")
      .then(function (r) { return r.ok ? r.json() : Promise.reject(); })
      .then(function (j) {
        var files = (j.assets || []).map(function (a) { return { name: a.name, url: a.browser_download_url }; });
        sessionStorage.setItem("lockdot-dl", JSON.stringify(files));
        wire(files);
      })["catch"](function () {});
  } catch (e) {}

  /* ---------- reveal on scroll ---------- */
  if ("IntersectionObserver" in window && !calm) {
    var io = new IntersectionObserver(function (es) {
      es.forEach(function (e) { if (e.isIntersecting) { e.target.classList.add("in"); io.unobserve(e.target); } });
    }, { rootMargin: "0px 0px -6% 0px" });
    $$(".rv").forEach(function (el) { io.observe(el); });
  } else {
    $$(".rv").forEach(function (el) { el.classList.add("in"); });
  }

  /* ---------- unlock demo: plays itself until you try it ---------- */
  var win = $("#win");
  if (win) {
    var st = $("#mst"), dots = $$(".dots i", win), keys = {}, pwd = $("#pwd"), pwin = $("#pwin");
    var tryEl = $("#try"), boot = $("#boot"), gsub = $("#gsub"), up = $(".pat .up", win), patSvg = $(".pat", win);
    $$(".keys b", win).forEach(function (k) { if (k.textContent) keys[k.textContent] = k; });
    var ways = $$("#ways button"), order = ["pin", "pattern", "password", "finger"];
    var mode = "pin", gen = 0, user = false, open = false, entry = "", wrong = 0;
    var prompt = { pin: "Enter your PIN", pattern: "Draw your pattern", password: "Enter your password", finger: "Use your fingerprint" };
    var hints = { pin: "PIN <b>2468</b>", pattern: "draw a <b>Z</b>", password: "password <b>lockdot</b>", finger: "<b>press and hold</b> the fingerprint" };
    var PIN = "2468", PASS = "lockdot", Z = "0124678";

    function status(t, c) { st.textContent = t; st.className = "st" + (c ? " " + c : ""); }
    function reset() {
      win.classList.remove("ok", "no", "open", "scan");
      dots.forEach(function (d) { d.classList.remove("f"); });
      entry = ""; if (pwd) pwd.textContent = ""; if (pwin) pwin.value = "";
      if (up) up.setAttribute("points", "");
      $$(".pat circle", win).forEach(function (c) { c.classList.remove("on"); });
      status(prompt[mode]);
    }
    function show(m) {
      mode = m; gen++; open = false;
      ways.forEach(function (b) { b.setAttribute("aria-pressed", String(b.dataset.m === m)); });
      $$(".mth", win).forEach(function (el) {
        el.classList.remove("on");
        if (el.dataset.m === m) { void el.offsetWidth; el.classList.add("on"); }
      });
      win.classList.toggle("live", user);
      tryEl.innerHTML = "Try it yourself: " + hints[m];
      reset();
      if (!calm && !user) play(gen);
    }
    // First touch hands the lock to the visitor: the self-playing demo stops.
    function take() { if (!user) { user = true; show(mode); } }

    /* "Access granted": scan line, glitch title, then the app decrypts into view. */
    function scramble(el, text, g) {
      var G = "01<>/{}#$%&*+=ABCDEF", i = 0;
      (function step() {
        if (g !== gen) return;
        var out = "";
        for (var k = 0; k < text.length; k++) out += k < i ? text[k] : (text[k] === " " ? " " : G[(Math.random() * G.length) | 0]);
        el.textContent = out;
        if (i++ < text.length) setTimeout(step, calm ? 0 : 28);
      })();
    }
    async function granted(g) {
      win.classList.add("ok"); status("Unlocked", "ok"); wrong = 0;
      if (!user) {
        await sleep(1600);
        if (g === gen) show(order[(order.indexOf(mode) + 1) % order.length]);
        return;
      }
      open = true;
      await sleep(calm ? 0 : 260);
      if (g !== gen) return;
      win.classList.add("scan");
      scramble(gsub, "session decrypted · apps resumed", g);
      await sleep(calm ? 0 : 900);
      if (g !== gen) return;
      win.classList.add("open");
      scramble(boot, "~/firefox: unlocked, running again", g);
    }
    function denied(msg) {
      wrong++;
      win.classList.add("no");
      status(wrong >= 3 ? "Intruder photo taken (demo)" : msg, "no");
      var g = gen;
      setTimeout(function () {
        if (g !== gen) return;
        win.classList.remove("no");
        dots.forEach(function (d) { d.classList.remove("f"); });
        entry = "";
        if (pwd) pwd.textContent = ""; if (pwin) pwin.value = "";
        if (up) up.setAttribute("points", "");
        $$(".pat circle", win).forEach(function (c) { c.classList.remove("on"); });
        status(prompt[mode]);
      }, 900);
    }

    /* PIN: tap the keys or type digits */
    function digit(d) {
      if (open || mode !== "pin" || entry.length >= 4 || win.classList.contains("no")) return;
      var k = keys[d];
      if (k) { k.classList.add("hit"); setTimeout(function () { k.classList.remove("hit"); }, 150); }
      dots[entry.length].classList.add("f");
      entry += d;
      if (entry.length === 4) {
        var g = gen;
        setTimeout(function () { if (g !== gen) return; entry === PIN ? granted(g) : denied("Wrong PIN. It's 2468 here"); }, 160);
      }
    }
    Object.keys(keys).forEach(function (d) {
      keys[d].addEventListener("click", function () { take(); digit(d); });
    });
    var near = false;
    if ("IntersectionObserver" in window) new IntersectionObserver(function (es) { near = es[0].isIntersecting; }, { threshold: .4 }).observe(win);
    document.addEventListener("keydown", function (e) {
      if (!near || mode !== "pin" || e.ctrlKey || e.metaKey || e.altKey) return;
      var t = e.target.tagName; if (t === "INPUT" || t === "TEXTAREA") return;
      if (/^[0-9]$/.test(e.key)) { take(); digit(e.key); }
      else if (e.key === "Backspace" && entry && !open) { entry = entry.slice(0, -1); dots[entry.length].classList.remove("f"); }
    });

    /* Password */
    if (pwin) {
      pwin.addEventListener("focus", take);
      pwin.addEventListener("input", function () { if (open) { pwin.value = ""; return; } pwd.textContent = pwin.value.replace(/./g, "•"); });
      pwin.addEventListener("keydown", function (e) {
        if (e.key !== "Enter" || open) return;
        e.preventDefault();
        pwin.value.trim().toLowerCase() === PASS ? granted(gen) : denied("Wrong password. Try lockdot");
      });
    }

    /* Pattern: drag across the dots */
    if (patSvg) {
      var cs = $$(".pat circle", win), path = [], drawing = false;
      var pt = function (e) {
        var r = patSvg.getBoundingClientRect();
        return [(e.clientX - r.left) * 170 / r.width, (e.clientY - r.top) * 170 / r.height];
      };
      var hit = function (p) {
        for (var i = 0; i < 9; i++) {
          var cx = 25 + (i % 3) * 60, cy = 25 + ((i / 3) | 0) * 60;
          if (Math.abs(p[0] - cx) < 22 && Math.abs(p[1] - cy) < 22) return i;
        }
        return -1;
      };
      var drawPts = function (extra) {
        var a = path.map(function (i) { return (25 + (i % 3) * 60) + "," + (25 + ((i / 3) | 0) * 60); });
        if (extra) a.push(extra[0] + "," + extra[1]);
        up.setAttribute("points", a.join(" "));
      };
      patSvg.addEventListener("pointerdown", function (e) {
        if (open || win.classList.contains("no")) return;
        take(); drawing = true; path = []; e.preventDefault();
        try { patSvg.setPointerCapture(e.pointerId); } catch (_) {}
        var i = hit(pt(e)); if (i >= 0) { path.push(i); cs[i].classList.add("on"); }
        drawPts();
      });
      patSvg.addEventListener("pointermove", function (e) {
        if (!drawing) return;
        var p = pt(e), i = hit(p);
        if (i >= 0 && path.indexOf(i) < 0) { path.push(i); cs[i].classList.add("on"); }
        drawPts(p);
      });
      var end = function () {
        if (!drawing) return;
        drawing = false; drawPts();
        if (path.length < 4) { denied("Connect at least 4 dots"); return; }
        path.join("") === Z ? granted(gen) : denied("Not that one. Draw a Z");
      };
      patSvg.addEventListener("pointerup", end);
      patSvg.addEventListener("pointercancel", end);
    }

    /* Fingerprint: press and hold */
    var fp = $(".fp", win), hold;
    if (fp) {
      fp.addEventListener("pointerdown", function (e) {
        if (open) return;
        take(); e.preventDefault(); fp.classList.add("hold"); status("Scanning...");
        var g = gen;
        hold = setTimeout(function () { fp.classList.remove("hold"); if (g === gen) granted(g); }, 900);
      });
      var stop = function () {
        if (!fp.classList.contains("hold")) return;
        clearTimeout(hold); fp.classList.remove("hold");
        if (!open) status("Hold a little longer");
      };
      fp.addEventListener("pointerup", stop); fp.addEventListener("pointerleave", stop);
    }

    $("#relock").addEventListener("click", function () { wrong = 0; show(mode); });
    ways.forEach(function (b) { b.addEventListener("click", function () { user = true; show(b.dataset.m); }); });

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
        for (var j = 0; j < 7; j++) {
          await sleep(140 + Math.random() * 120);
          if (g !== gen) return;
          pwd.textContent += "•";
        }
        await sleep(400);
        if (g === gen) granted(g);
        return;
      }
      if (mode === "finger") { await sleep(1900); if (g === gen) granted(g); }
    }

    // Only self-play while the demo is on screen.
    var visible = true;
    if ("IntersectionObserver" in window) {
      new IntersectionObserver(function (es) {
        var v = es[0].isIntersecting;
        if (!user) { if (v && !visible) show(mode); else if (!v) gen++; }
        visible = v;
      }).observe(win);
    }
    show("pin");
  }

  /* ---------- falling cipher behind every theme, ~12 fps ---------- */
  var FADE = { mac: "rgba(0,0,0,.2)", linux: "rgba(5,6,5,.2)", win: "rgba(26,27,30,.2)" }, fade = FADE.mac;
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
    ctx.fillStyle = fade; ctx.fillRect(0, 0, W, H);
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
  console.log("%cLockdot: lock any app, like your phone. Built in Rust.", f + "color:#888");
  console.log("%cStar      https://github.com/saikatnjm/Lockdot\nCoffee    https://buymeacoffee.com/njmsaikat\nPortfolio https://saikatroy.netlify.app/", f + "color:#888");
})();
