/* Lockdot site: tiny effects, no libraries. Respects reduced motion. */
(function () {
  var calm = matchMedia("(prefers-reduced-motion: reduce)").matches;
  var GLYPHS = "!<>-_\\/[]{}=+*^?#0123456789ABCDEF";

  /* --- decrypt text effect --- */
  function decrypt(el) {
    if (el.dataset.done) return;
    el.dataset.done = 1;
    var final = el.textContent, n = final.length, frame = 0, total = 26;
    if (calm) return;
    (function tick() {
      var out = "";
      for (var i = 0; i < n; i++) {
        var c = final[i];
        if (c === " " || frame / total > i / n + 0.15) out += c;
        else out += GLYPHS[(Math.random() * GLYPHS.length) | 0];
      }
      el.textContent = out;
      if (++frame <= total + 6) requestAnimationFrame(tick);
      else el.textContent = final;
    })();
  }

  /* --- reveal on scroll --- */
  var io = new IntersectionObserver(function (es) {
    es.forEach(function (e) {
      if (!e.isIntersecting) return;
      e.target.classList.add("in");
      if (e.target.hasAttribute("data-scr")) decrypt(e.target);
      e.target.querySelectorAll && e.target.querySelectorAll("[data-scr]").forEach(decrypt);
      io.unobserve(e.target);
    });
  }, { rootMargin: "0px 0px -8% 0px" });
  document.querySelectorAll(".rv,[data-scr]").forEach(function (el) { io.observe(el); });

  /* --- card glow follows the pointer --- */
  document.querySelectorAll(".b").forEach(function (b) {
    b.addEventListener("pointermove", function (e) {
      var r = b.getBoundingClientRect();
      b.style.setProperty("--mx", (e.clientX - r.left) + "px");
      b.style.setProperty("--my", (e.clientY - r.top) + "px");
    });
  });

  /* --- highlight the visitor's OS --- */
  var ua = navigator.userAgent, os = /Win/.test(ua) ? "windows" : /Mac/.test(ua) ? "mac" : /Linux|X11/.test(ua) ? "linux" : "";
  var dl = document.getElementById("dl");
  if (dl && os) {
    dl.querySelectorAll(".btn").forEach(function (b) {
      if (b.dataset.os === os) dl.prepend(b); else b.classList.add("o");
    });
  }

  /* --- animated lock screen --- */
  var mock = document.getElementById("mock");
  if (mock && !calm) {
    var dots = mock.querySelectorAll(".dots i"), keys = mock.querySelectorAll(".keys b"), st = document.getElementById("mst");
    var key = {}; keys.forEach(function (k) { key[k.textContent] = k; });
    var seq = [["7", "3", "1", "9", false], ["2", "4", "6", "8", true]], si = 0;
    function wait(ms) { return new Promise(function (r) { setTimeout(r, ms); }); }
    function setSt(t, c) { st.textContent = t; st.className = "st" + (c ? " " + c : ""); }
    async function run() {
      for (;;) {
        var s = seq[si++ % seq.length];
        setSt("encrypted \u00b7 enter pin");
        for (var i = 0; i < 4; i++) {
          await wait(380 + Math.random() * 220);
          var k = key[s[i]]; k.classList.add("hit"); setTimeout(function (k) { k.classList.remove("hit"); }.bind(null, k), 180);
          dots[i].classList.add("f");
        }
        await wait(350);
        if (s[4]) {
          mock.classList.add("ok"); setSt("access granted", "ok");
          await wait(1800); mock.classList.remove("ok");
        } else {
          mock.classList.add("no"); setSt("access denied \u00b7 2 tries left", "no");
          await wait(400); mock.classList.remove("no"); await wait(900);
        }
        dots.forEach(function (d) { d.classList.remove("f"); });
        await wait(700);
      }
    }
    run();
  }

  /* --- faint falling cipher in the background (about 12 fps) --- */
  var cv = document.getElementById("fx");
  if (cv && !calm) {
    var ctx = cv.getContext("2d"), cols = [], fs = 14, W, H, last = 0;
    function size() {
      W = cv.width = innerWidth; H = cv.height = innerHeight;
      var n = Math.ceil(W / (fs * 2.2)); cols = [];
      for (var i = 0; i < n; i++) cols.push({ y: Math.random() * H, v: 0.4 + Math.random() * 1.1, on: Math.random() < 0.35 });
    }
    size(); addEventListener("resize", size);
    function draw(t) {
      requestAnimationFrame(draw);
      if (document.hidden || t - last < 80) return;
      last = t;
      ctx.fillStyle = "rgba(4,6,12,0.18)"; ctx.fillRect(0, 0, W, H);
      ctx.font = fs + "px ui-monospace,monospace";
      for (var i = 0; i < cols.length; i++) {
        var c = cols[i]; if (!c.on) continue;
        ctx.fillStyle = i % 3 ? "rgba(34,211,238,0.55)" : "rgba(139,92,246,0.55)";
        ctx.fillText(GLYPHS[(Math.random() * 22 + 10) | 0], i * fs * 2.2, c.y);
        c.y += fs * c.v;
        if (c.y > H + 20) { c.y = -20; c.on = Math.random() < 0.35; }
      }
    }
    requestAnimationFrame(draw);
  }

  /* --- signature in the console --- */
  if (!window.console) return;
  var name = [
    "  ___      _ _         _   ",
    " / __| __ _(_) |____ _| |_ ",
    " \\__ \\/ _` | | / / _` |  _|",
    " |___/\\__,_|_|_\\_\\__,_|\\__|"].join("\n");
  var sloth = [
    "      .-\"\"\"\"\"-.",
    "     / .===. \\",
    "     \\/ 6 6 \\/",
    "     ( \\___/ )",
    " ___ooo__V__ooo___",
    "   zzz...  guarding your apps, slowly"].join("\n");
  var a = "color:#22d3ee;font-family:monospace;font-weight:bold",
      b = "color:#8b5cf6;font-family:monospace",
      c = "color:#8a96b8;font-family:monospace;font-size:12px";
  console.log("%c" + name, a);
  console.log("%c" + sloth, b);
  console.log("%cLockdot: lock any app, like your phone. Built by Saikat Roy.", c);
  console.log("%cStar      https://github.com/saikatnjm/Lockdot\nCoffee    https://buymeacoffee.com/njmsaikat\nPortfolio https://saikatroy.netlify.app/", c);
})();
