// The dotted land mask uses the country polygons in windows/web/atlas.json.
// Each row stores runs of land [start,end) at one latitude, starting at -70°.
(() => {
  "use strict";
  const globe = document.querySelector(".earth");
  if (!globe || !window.ResizeObserver) return;
  const base = globe.querySelector("canvas");
  const overlay = base.nextElementSibling;
  const g = base.getContext("2d");
  const lights = overlay.getContext("2d");
  if (!g || !lights) return;
  const rad = Math.PI / 180, tau = Math.PI * 2;
  const motion = matchMedia("(prefers-reduced-motion: reduce)");
  const initial = 41;
  const tilt = 24;
  let longitude = initial, offset, north, scale;
  let visible = false, frame = 0, dirty = true, drag, prior = 0;
  const routes = [];

  const rows = [
    [],
    [],
    [],
    [],
    [],
    [],
    [],
    [],
    [],
    [],
    [],
    [],
    [],
    [],
    [],
    [64,65],
    [64,67,84,85],
    [64,67],
    [65,69],
    [66,70],
    [68,72],
    [69,74,163,164],
    [70,76],
    [72,78],
    [73,78,241,243],
    [75,80,246,249],
    [77,82,250,253],
    [77,84,238,239,256,258],
    [80,87,242,244,262,264],
    [80,87,245,248,266,269],
    [82,90,272,274],
    [83,92,275,278],
    [84,97,253,258,280,283],
    [85,99,256,264,284,285],
    [86,99,258,267],
    [88,101,261,271,289,290],
    [89,105,165,167,244,248,261,262,263,274],
    [91,107,166,174,248,255,264,266,267,278],
    [92,108,168,177,250,261,266,282],
    [93,110,170,181,254,286],
    [94,113,171,183,256,289],
    [95,114,172,185,258,292],
    [96,116,173,188,260,295],
    [97,117,174,190,262,297],
    [99,118,175,192,264,300],
    [99,120,177,193,203,205,266,301],
    [100,122,178,197,204,208,268,303],
    [101,125,179,198,205,209,270,304],
    [102,128,180,200,207,212,273,306,321,322],
    [103,130,181,201,209,213,276,307],
    [103,131,181,202,211,215,281,309],
    [103,133,182,204,212,216,285,309],
    [104,133,182,206,213,218,287,310],
    [103,135,183,208,214,219,289,305,307,312],
    [102,136,185,211,216,221,293,305,309,313,334,335],
    [101,136,186,213,219,223,295,305,311,315],
    [101,137,187,214,221,223,297,298,300,306,312,314],
    [101,137,188,215,223,224,302,308,313,315],
    [101,139,189,216,219,220,304,310,315,316],
    [101,140,190,216,316,317],
    [101,142,191,217,299,300,324,326],
    [100,143,191,217,301,302,323,326,337,338],
    [100,143,191,217,288,292,294,295,300,302,314,315,316,320,322,324,333,334],
    [99,144,191,218,284,290,316,324],
    [98,144,191,218,284,286,317,326,328,329,333,334],
    [99,144,191,218,283,285,299,300,317,325,330,331],
    [99,142,191,219,282,285,299,300,301,302,314,324],
    [100,141,190,220,281,286,292,296,299,300,301,302,306,307,308,310,312,323,331,332],
    [99,130,131,135,189,221,279,280,281,285,290,296,299,302,312,313,316,320],
    [99,134,189,222,278,279,280,284,290,297,299,300,301,302,310,314,354,355],
    [88,89,99,128,129,131,189,222,279,283,284,285,289,297,299,300,307,308,310,311],
    [100,129,189,223,277,278,279,282,289,298,300,304,307,308],
    [101,130,189,225,278,281,283,284,289,290,291,298,307,308],
    [102,129,190,226,275,276,277,280,281,284,291,298],
    [103,129,189,227,276,278,280,283,287,288,293,297],
    [102,128,171,173,185,227,275,277,280,283,294,297],
    [102,125,169,179,184,228,279,281,294,297,303,304],
    [102,121,167,227,258,260,271,272,277,279,294,295,301,303],
    [97,99,100,120,165,227,257,259,276,277,299,303],
    [95,99,100,101,102,118,165,228,254,255,257,258,275,277,294,295,302,303],
    [93,96,103,106,107,117,164,228,252,257,281,283,294,295,298,299],
    [93,95,103,109,116,117,162,220,221,227,251,255,273,274,278,282,296,298],
    [91,94,105,106,107,108,161,218,225,226,250,254,266,267,272,274,276,283,295,296,298,299],
    [90,94,159,217,218,219,249,254,272,273,274,282,293,294],
    [87,94,159,215,216,221,247,252,270,280,293,295],
    [85,93,157,213,216,222,246,251,269,279],
    [80,81,83,92,157,211,214,223,244,250,267,277,288,290],
    [76,87,156,209,213,223,242,251,262,275,287,289],
    [74,87,97,98,109,110,156,208,211,224,240,250,261,272,285,287],
    [72,79,83,87,102,105,155,205,209,224,239,250,259,270,272,274],
    [70,78,84,87,100,101,102,103,154,204,207,223,237,250,257,269,272,273],
    [70,77,84,87,95,97,153,203,205,223,234,235,236,249,254,268],
    [69,76,93,95,151,201,203,222,231,250,252,271],
    [68,75,89,92,150,199,201,220,230,271,276,277],
    [63,64,67,75,93,94,150,197,200,218,227,272,274,276],
    [62,63,65,75,92,93,149,195,197,210,212,214,224,270],
    [61,62,63,75,89,90,149,193,195,207,212,213,214,270],
    [60,61,62,74,87,89,148,191,193,205,208,210,211,267],
    [57,60,61,73,86,88,148,189,190,202,205,266],
    [57,74,85,87,148,200,202,264],
    [56,57,58,78,84,86,147,198,199,262],
    [55,56,58,85,146,170,172,259],
    [54,84,144,166,169,174,182,256,262,264],
    [52,84,143,163,168,170,180,253,260,262],
    [51,84,143,157,178,249,256,257,259,260,261,262],
    [49,85,142,157,174,175,177,245,251,252,256,259,260,261],
    [47,84,145,154,175,242,248,250,255,259],
    [46,83,139,141,146,153,161,162,166,168,169,172,173,185,187,241,245,248,253,257],
    [45,81,135,141,152,154,158,160,164,181,185,236,242,244,252,253],
    [44,80,81,82,133,140,152,153,156,158,161,178,182,231,237,240,248,250],
    [43,81,131,138,140,141,150,151,153,156,158,176,179,230,231,236,245,247],
    [42,81,130,137,142,143,147,149,151,154,156,157,159,173,177,227,228,234,242,243],
    [42,82,127,136,140,141,143,146,149,155,158,160,165,170,174,231,238,239],
    [41,80,125,134,140,142,145,152,161,166,170,228,234,237],
    [40,79,82,83,128,135,137,139,141,150,158,164,166,227,231,234],
    [40,80,81,83,127,136,138,148,151,152,154,161,164,224,228,229],
    [39,81,82,83,124,146,148,149,151,159,162,220],
    [38,79,81,82,86,87,122,148,149,158,159,218,220,221],
    [37,76,81,84,118,214],
    [36,37,38,73,74,76,80,83,117,210,211,212],
    [34,35,36,73,74,75,78,80,116,206,207,208],
    [32,33,34,76,111,113,114,202,203,204],
    [32,61,62,76,105,106,108,112,113,199],
    [30,59,61,75,103,105,106,109,111,195,203,204],
    [29,58,59,72,100,102,104,106,111,114,115,187,188,189,198,200],
    [9,10,29,56,58,70,98,100,101,102,108,110,113,180,192,196],
    [10,11,26,52,58,67,98,99,105,106,112,177,187,191],
    [11,12,24,25,26,50,56,65,95,97,103,104,105,107,109,173,183,187],
    [12,13,14,15,23,24,25,46,55,63,102,104,105,106,108,170,179,182],
    [9,10,11,14,23,45,52,57,58,60,95,97,98,101,105,165,174,176],
    [9,13,14,15,19,42,51,55,57,58,92,99,104,167,170,172],
    [7,15,16,42,50,54,65,67,90,96,98,163,165,166,167,171],
    [7,41,48,51,61,65,87,93,95,158,160,166],
    [7,40,49,51,59,63,85,90,91,163],
    [8,38,41,42,43,44,47,51,56,61,70,72,83,88,89,157],
    [2,3,6,39,40,41,43,44,45,48,54,59,66,70,81,85,86,92,93,152],
    [1,4,5,36,37,39,43,45,46,48,52,58,63,64,65,67,78,82,83,87,89,146],
    [0,3,7,38,42,46,50,57,76,83,84,87,88,141],
    [0,1,5,25,27,29,30,31,32,34,35,37,40,43,47,55,73,83,84,85,86,95,97,135],
    [5,23,24,25,26,27,29,30,31,33,34,35,38,40,46,55,71,78,85,129],
    [6,13,16,18,19,20,22,26,29,30,32,33,35,39,43,54,68,73,82,83,84,86,87,116,120,122],
    [7,9,20,25,27,28,30,35,42,49,51,52,66,68,76,77,80,85,86,110],
    [17,18,19,23,25,27,28,33,38,49,71,73,77,95,96,97,99,100],
    [16,22,23,24,25,27,28,29,37,46,68,69,73,75,76,90,93,94],
    [15,18,20,21,22,26,34,44,64,65,74,79,88,89],
    [17,18,23,26,32,41,61,62,69,75,82,83],
    [15,18,19,20,21,22,23,24,29,39,58,59,66,71],
    [13,14,19,23,25,35,55,56,63,65],
    [14,15,19,21,23,33,42,43],
    [17,20,21,31,37,39,54,55],
    [15,19,20,28,33,36,48,49],
    [13,17,18,26,35,38],
    [12,16,17,22],
    [12,14,16,19],
    []
  ];

  function point(lon, lat) {
    const c = Math.cos(lat * rad);
    return [Math.sin(lon * rad) * c, Math.sin(lat * rad), Math.cos(lon * rad) * c];
  }
  const dots = [];
  rows.forEach((row, i) => {
    const latitude = i - 70, count = Math.round(360 * Math.cos(latitude * rad));
    for (let j = 0; j < row.length; j += 2) {
      for (let k = row[j]; k < row[j+1]; k++) {
        dots.push(point((k + .5) * 360 / count - 180, latitude));
      }
    }
  });

  // Orthographic projection with a small axial roll. Positive depth faces the viewer.
  function project([x, y, z]) {
    const a = x * offset.c - z * offset.s;
    const b = z * offset.c + x * offset.s;
    const v = b * north.s - y * north.c;
    return [a * .978 + v * .208, v * .978 - a * .208, b * north.c + y * north.s];
  }
  function circle(ctx, x, y, r, fill) {
    ctx.beginPath();
    ctx.arc(x, y, r, 0, tau);
    ctx.fillStyle = fill;
    ctx.fill();
  }
  function fade(ctx, x, y, r, colors) {
    const gradient = ctx.createRadialGradient(x, y, 0, x, y, r);
    for (const [p, color] of colors) gradient.addColorStop(p, color);
    return gradient;
  }
  function gridLine(curve) {
    let last = false;
    g.beginPath();
    for (let i = 0; i <= 180; i++) {
      const [x, y, z] = project(curve(i));
      if (z > 0) g[last ? "lineTo" : "moveTo"](x, y);
      last = z > 0;
    }
    g.stroke();
  }
  function surface() {
    offset = { c: Math.cos(longitude * rad), s: Math.sin(longitude * rad) };
    north = { c: Math.cos(tilt * rad), s: Math.sin(tilt * rad) };
    g.clearRect(-1.5, -1.5, 3, 3);
    circle(g, 0, 0, 1.32, fade(g, 0, 0, 1.32, [
      [0, "#8653ff00"], [.72, "#764aff88"], [.8, "#8b6aff37"], [1, "#9a66ff00"]
    ]));
    g.save();
    circle(g, 0, 0, 1, fade(g, -.49, -.8, 1.85, [
      [0, "#aa90ff"], [.2, "#805be9"], [.44, "#4d2aa0"],
      [.73, "#1e1155"], [.94, "#0e0a32"], [1, "#150935"]
    ]));
    g.clip();
    g.strokeStyle = "#d3c6ff32";
    g.lineWidth = .0024;
    for (let i = -75; i <= 75; i += 15) gridLine(k => point(k*2-180, i));
    for (let i = -180; i < 180; i += 15) gridLine(k => point(i, k-90));

    const ink = fade(g, -.52, -.73, 1.86, [
      [0, "#ffffff"], [.34, "#e3ddff"], [.51, "#c7baff"], [.78, "#9679f3"], [1, "#5840a7"]
    ]);
    g.fillStyle = ink;
    g.beginPath();
    for (const dot of dots) {
      const [x, y, z] = project(dot);
      if (z < .018) continue;
      const size = .00645 * (.6 + .4 * z);
      g.moveTo(x + size, y);
      g.arc(x, y, size, 0, tau);
    }
    g.fill();
    circle(g, 0, 0, 1, fade(g, 0, 0, 1, [
      [0, "#9868ff00"], [.78, "#9766ff00"], [.93, "#7148ff3f"],
      [.978, "#9c86fa80"], [1, "#eee7ffd6"]
    ]));
    circle(g, -.57, -.75, .91, fade(g, -.57, -.75, .91, [
      [0, "#edeaffaf"], [.32, "#ccaaff27"], [1, "#c4acff00"]
    ]));
    g.restore();
    g.lineWidth = .0045;
    g.strokeStyle = "#f5edffb3";
    g.beginPath();
    g.arc(0, 0, 1, 0, tau);
    g.stroke();
    routes.length = 0;
    const amsterdam = [4.9, 52.37], tehran = [51.39, 35.69], singapore = [103.82, 1.35];
    const capeTown = [18.42, -33.92], tokyo = [139.7, 35.68], chicago = [-87.62, 41.88];
    const cities = [amsterdam, tehran, singapore, capeTown, tokyo, chicago, [-46.63, -23.55], [-122.41, 37.77], [151, -34], [-.2, 5.56]];
    for (const [a,b,lift] of [[0,1,.24],[1,2,.31],[0,3,.37],[3,2,.34],[1,4,.23],[0,5,.29],
                             [6,3,.27],[6,5,.39],[5,7,.22],[7,4,.28],[2,8,.38],[4,8,.22],[9,6,.29],[9,1,.25]]) {
      route(point(...cities[a]), point(...cities[b]), lift);
    }
    for (const [i, city] of cities.entries()) {
      const [x, y, z] = project(point(...city));
      if (z < 0) continue;
      const color = i === 1 ? "#63ffda" : "#ffffff";
      circle(g, x, y, .105, fade(g, x, y, .105, [[0, color], [.29, "#b388ff88"], [1, "#8254ff00"]]));
      circle(g, x, y, .033, "#3d1d97");
      g.strokeStyle = color;
      g.lineWidth = .004;
      g.stroke();
      circle(g, x, y, .018, color);
    }
  }

  // Raise each path above the sphere, hiding the parts behind the globe.
  function route(start, end, lift) {
    if (project(start)[2] < 0 && project(end)[2] < 0) return;
    const path = [];
    let last = false;
    g.beginPath();
    for (let i=0; i<=100; i++) {
      const t = i/100;
      const p = start.map((v,j) => (1-t) * v + t * end[j]);
      const f = (1 + lift * Math.sin(t * Math.PI)) / Math.hypot(...p);
      const [x,y,z] = project(p.map(v => f*v));
      const front = z > 0 || x*x+y*y > 1;
      if (front) g[last ? "lineTo" : "moveTo"](x, y);
      path.push(front ? [x,y] : null);
      last = front;
    }
    if (!path.some(Boolean)) return;
    g.strokeStyle = "#7445f77a";
    g.lineWidth = .012;
    g.stroke();
    g.strokeStyle = "#f4eeffd9";
    g.lineWidth = .005;
    g.stroke();
    routes.push(path);
  }
  function animate(time) {
    frame = 0;
    if (dirty) {
      surface();
      dirty = false;
    } else if (time - prior < 30) {
      schedule();
      return;
    }
    prior = time;
    lights.clearRect(-1.5,-1.5,3,3);
    routes.forEach((path, i) => {
      const progress = (time / (3600 + (i % 4) * 670) + i * .372 + .37) % 1 * 100;
      const j = Math.floor(progress), a = path[j], b = path[j + 1];
      if (!a || !b) return;
      const x = a[0] + (b[0] - a[0]) * (progress-j), y = a[1] + (b[1] - a[1]) * (progress-j);
      circle(lights,x,y,.075,fade(lights,x,y,.075,[[0,"#ffffff"],[.28,"#dcc8ffa1"],[1,"#9a86ff00"]]));
      circle(lights,x,y,.011,"#fff");
    });
    schedule();
  }
  function schedule() {
    if (!frame && scale && visible && !document.hidden && (dirty || !motion.matches)) {
      frame = requestAnimationFrame(animate);
    }
  }
  function redraw() { dirty = true; schedule(); }
  new ResizeObserver(([entry]) => {
    const size = Math.min(1728, Math.ceil(entry.contentRect.width * Math.max(1.5, devicePixelRatio)));
    if (!size || base.width === size && scale) return;
    scale = size / 2.88;
    for (const ctx of [g, lights]) {
      ctx.canvas.width = ctx.canvas.height = size;
      ctx.setTransform(scale,0,0,scale,size/2,size/2);
    }
    redraw();
  }).observe(base);
  new IntersectionObserver(([entry]) => {
    visible = entry.isIntersecting;
    schedule();
  }).observe(globe);
  document.addEventListener("visibilitychange", schedule);
  motion.addEventListener("change", redraw);
  globe.addEventListener("pointerdown", e => {
    if (e.button !== 0 || !e.isPrimary) return;
    globe.setPointerCapture(e.pointerId);
    drag = { left: e.clientX, lon: longitude, id: e.pointerId };
  });
  globe.addEventListener("pointermove", e => {
    if (drag?.id !== e.pointerId) return;
    longitude = drag.lon - (e.clientX - drag.left) * 160 / globe.clientWidth;
    redraw();
  });
  globe.addEventListener("lostpointercapture", () => { drag = null; });
  globe.addEventListener("keydown", e => {
    if (e.key === "ArrowLeft") longitude -= 15;
    else if (e.key === "ArrowRight") longitude += 15;
    else if (e.key === "Home") longitude = initial;
    else return;
    e.preventDefault();
    redraw();
  });
})();
