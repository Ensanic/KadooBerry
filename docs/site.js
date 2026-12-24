"use strict";

const $ = selector => document.querySelector(selector);
const all = selector => [...document.querySelectorAll(selector)];

const persian = document.documentElement.lang === "fa";
const text = persian ? {
  light: "حالت روشن",
  dark: "حالت تیره",
  released: "تاریخ انتشار: ",
  unavailable: "موجود نیست",
  others: "نسخه‌های دیگر",
  missing: "بعضی از فایل‌های نصب در این نسخه نیستند. فایل دستگاهتان را از نسخه‌های قبلی بگیرید.",
  latest: "دیدن آخرین نسخه"
} : {
  light: "Switch to light mode",
  dark: "Switch to dark mode",
  released: "Released ",
  unavailable: "Unavailable",
  others: "See other releases",
  missing: "Some installers are missing from this release. Check earlier releases for your device.",
  latest: "View latest release"
};

if (location.protocol === "file:") {
  $("[data-language]").href = persian ? "../index.html" : "fa/index.html";
}
$("[data-language]").addEventListener("click", event => {
  const link = event.currentTarget;
  try { localStorage.setItem("language", link.dataset.language); } catch {}
  link.hash = location.hash;
});

const themeButton = $(".theme");
const systemTheme = matchMedia("(prefers-color-scheme: dark)");

function setTheme(theme) {
  document.documentElement.dataset.theme = theme;
  const label = theme === "dark" ? text.light : text.dark;
  themeButton.setAttribute("aria-label", label);
  themeButton.title = label;
}

const preferredTheme = () => systemTheme.matches ? "dark" : "light";
let followSystem = true;
try { followSystem = !["light", "dark"].includes(localStorage.getItem("theme")); } catch {}
setTheme(document.documentElement.dataset.theme || preferredTheme());
systemTheme.addEventListener("change", () => {
  if (followSystem) setTheme(preferredTheme());
});
themeButton.addEventListener("click", () => {
  const next = document.documentElement.dataset.theme === "dark" ? "light" : "dark";
  followSystem = false;
  setTheme(next);
  try { localStorage.setItem("theme", next); } catch {}
});

const nav = $("#navigation");
const menu = $(".menu");
const packages = all(".packages");

function showMenu(open) {
  menu.setAttribute("aria-expanded", String(open));
  nav.classList.toggle("visible", open);
}

menu.addEventListener("click", () => {
  const open = !nav.classList.contains("visible");
  showMenu(open);
  if (open) nav.querySelector("a").focus({ preventScroll: true });
});

document.addEventListener("click", event => {
  if (!menu.contains(event.target)) showMenu(false);
  for (const group of packages) {
    if (!group.contains(event.target) || event.target.closest(".package-list a")) group.open = false;
  }
});

document.addEventListener("focusin", event => {
  if (!nav.contains(event.target) && !menu.contains(event.target)) showMenu(false);
  for (const group of packages) if (!group.contains(event.target)) group.open = false;
});

document.addEventListener("keydown", event => {
  if (event.key !== "Escape") return;
  const group = packages.find(el => el.open);
  if (group) {
    group.open = false;
    group.querySelector("summary").focus();
  }
  if (nav.classList.contains("visible")) {
    showMenu(false);
    menu.focus();
  }
});

// Keep the screenshot and the feature explanation in sync.
const mobileLayout = matchMedia("(max-width: 800px)");
const featureList = $(".feature-list");
const features = all(".feature button");
const detail = document.createElement("p");
detail.className = "mobile-detail";
detail.setAttribute("aria-live", "polite");
featureList.after(detail);
const previews = all(".show-screen .screen");
function showFeature(button) {
  for (const item of features) {
    const active = item === button;
    item.setAttribute("aria-expanded", String(active));
    item.closest(".feature").classList.toggle("expanded", active);
    document.getElementById(item.getAttribute("aria-controls")).inert = !active;
  }

  detail.textContent = document.getElementById(button.getAttribute("aria-controls")).textContent;
  detail.hidden = !mobileLayout.matches;
  if (mobileLayout.matches) {
    const item = button.getBoundingClientRect();
    const list = featureList.getBoundingClientRect();
    featureList.scrollLeft += (item.left + item.right - list.left - list.right) / 2;
  }
  for (const screen of previews) {
    const active = screen.id === button.dataset.screen;
    screen.classList.toggle("active", active);
    screen.setAttribute("aria-hidden", String(!active));
  }
  $(".phone").inert = button.dataset.screen !== "desktop";
  $(".preview").classList.toggle("with-phone", button.dataset.screen === "desktop");
}
showFeature(features[0]);
mobileLayout.addEventListener("change", () => showFeature($(".expanded button")));
features.forEach(item => item.addEventListener("click", () => {
  showFeature(item);
}));

const zoom = $("#zoom");
all(".preview button").forEach(button => button.addEventListener("click", () => {
  const source = button.querySelector("img.active") || button.querySelector("img");
  const image = zoom.querySelector("img");
  image.src = source.src;
  image.alt = source.alt;
  zoom.showModal();
}));
zoom.querySelector("button").addEventListener("click", () => zoom.close());
zoom.addEventListener("click", event => {
  if (event.target === zoom) zoom.close();
});

// Installation instructions are all visible when scripting is unavailable.
const tabs = all(".switcher button");
function choosePlatform(selected) {
  tabs.forEach(tab => {
    const active = tab === selected;
    tab.tabIndex = active ? 0 : -1;
    tab.setAttribute("aria-selected", String(active));
    document.getElementById(tab.getAttribute("aria-controls")).hidden = !active;
  });
}
tabs.forEach((tab, index) => {
  tab.setAttribute("role", "tab");
  const panel = document.getElementById(tab.getAttribute("aria-controls"));
  panel.setAttribute("role", "tabpanel");
  panel.setAttribute("aria-labelledby", tab.id);
  panel.tabIndex = 0;
  tab.addEventListener("click", () => choosePlatform(tab));
  tab.addEventListener("keydown", event => {
    const next = {
      [persian ? "ArrowLeft" : "ArrowRight"]: (index + 1) % tabs.length,
      [persian ? "ArrowRight" : "ArrowLeft"]: (index + tabs.length - 1) % tabs.length,
      Home: 0,
      End: tabs.length - 1
    }[event.key];
    if (next === undefined) return;
    event.preventDefault();
    choosePlatform(tabs[next]);
    tabs[next].focus();
  });
});
const device = navigator.userAgent;
const appleMobile = /iPad|iPhone|iPod/i.test(device) ||
  (/Macintosh/i.test(device) && navigator.maxTouchPoints > 1);
const platform = appleMobile || /CrOS/i.test(device) ? null :
  /Android/i.test(device) ? "apk" : /Windows/i.test(device) ? "exe" :
  /Macintosh|Mac OS X/i.test(device) ? "dmg" : /Linux/i.test(device) ? "appimage" : null;
const systems = ["apk", "exe", "dmg", "appimage"];
choosePlatform(tabs[systems.indexOf(platform)] || tabs[0]);

document.documentElement.classList.add("js");

const repository = "Ensanic/KadooBerry";
const releases = "https://github.com/" + repository + "/releases";
const formats = {
  apk: /-Android(?:-Universal)?\.apk$/i,
  arm64: /-Android-arm64-v8a\.apk$/i,
  arm32: /-Android-armeabi-v7a\.apk$/i,
  x86: /-Android-x86_64\.apk$/i,
  wear: /-WearOS\.apk$/i,
  portable: /-Portable\.zip$/i,
  exe: /-Setup\.exe$/i,
  offline: /-Offline\.exe$/i,
  dmg: /\.dmg$/i,
  appimage: /\.AppImage$/i,
  deb: /\.deb$/i,
  rpm: /\.rpm$/i,
  tar: /\.tar\.gz$/i,
  sums: /^SHA256SUMS\.txt$/i
};

async function updateDownloads() {
  const response = await fetch("https://api.github.com/repos/" + repository + "/releases/latest", {
    credentials: "omit"
  });
  if (!response.ok) throw new Error("Release unavailable");
  const { tag_name: tag, assets, published_at: published } = await response.json();
  if (!tag || !Array.isArray(assets)) throw new Error("Missing release metadata");
  const tagPath = encodeURIComponent(tag);
  const files = assets.filter(file => file.browser_download_url?.startsWith(releases + "/download/" + tagPath + "/"));
  if (!files.some(file => formats.apk.test(file.name) || formats.exe.test(file.name) || formats.dmg.test(file.name) || formats.appimage.test(file.name))) {
    throw new Error("No install packages in this release");
  }

  $("#version").textContent = tag;
  $("#version").hidden = false;
  const date = new Date(published);
  if (!Number.isNaN(date.getTime())) {
    $(".release").title = text.released + date.toLocaleDateString(persian ? "fa-IR" : "en", { dateStyle: "long" });
  }

  // If a platform is missing, never silently mix binaries from different versions.
  let missing = false;
  for (const [key, pattern] of Object.entries(formats)) {
    const file = files.find(asset => pattern.test(asset.name));
    const link = $('[data-asset="' + key + '"]');
    const size = $('[data-size="' + key + '"]');
    if (!file && !size) {
      link.hidden = true;
    } else if (!file) {
      size.textContent = text.unavailable;
      link.textContent = text.others;
      link.removeAttribute("aria-label");
      link.classList.add("unavailable");
      link.href = releases;
      missing = true;
    } else {
      link.href = file.browser_download_url;
      if (size) size.textContent = (file.size / 1048576).toFixed(1) + "\u00a0MB";
    }
  }
  const preferred = platform && $('[data-asset="' + platform + '"]');
  if (preferred && !preferred.classList.contains("unavailable")) {
    const card = preferred.closest(".platform");
    const name = card.querySelector("h2").textContent;
    $("#primary").href = preferred.href;
    $("#primary span").textContent = (persian ? "دانلود برای " : "Download for ") + name;
  }
  for (const group of packages) group.hidden = !group.querySelector(".package-list a:not([hidden])");
  if (missing) $("#release-status").textContent = text.missing;
}

updateDownloads().catch(() => {
  // Static links still lead to the latest release if GitHub rate-limits the API.
  $("#releaseLabel").textContent = text.latest;
});
