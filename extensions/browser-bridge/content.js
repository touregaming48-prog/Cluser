// Content script NoNameProject v2 — lecture DOM (< 5 ms), extraction structurée (~80 tok) & garde-fous sécurité.
(() => {
  if (window.__nonameBridgeLoaded) return;
  window.__nonameBridgeLoaded = true;

  // Garde-fou sécurité : bloque tout achat / paiement / commande / suppression définitive
  const DANGEROUS_PATTERNS = [
    /passer la commande/i,
    /acheter maintenant/i,
    /acheter cet article/i,
    /acheter en 1[- ]?clic/i,
    /valider la commande/i,
    /buy now/i,
    /place your order/i,
    /place order/i,
    /proceed to checkout/i,
    /complete purchase/i,
    /pay now/i,
    /valider.*paiement/i,
    /confirmer.*achat/i,
    /\bpayer\b/i,
    /supprimer.*compte/i,
    /delete.*account/i,
    /close.*account/i,
  ];

  const SENSITIVE_INPUT_PATTERN = /(password|passwd|mot de passe|cc-number|cc-csc|cvv|cvc|cardnumber|iban|one-time-code|otp|2fa|totp)/i;

  let nodeMap = new Map();

  function isDangerous(text) {
    return DANGEROUS_PATTERNS.some((rx) => rx.test(text || ""));
  }

  function isSensitiveInput(el) {
    if (!el) return false;
    if (el.type === "password") return true;
    const meta = [
      el.getAttribute("autocomplete") || "",
      el.getAttribute("name") || "",
      el.getAttribute("id") || "",
      el.getAttribute("aria-label") || "",
      el.getAttribute("placeholder") || "",
    ].join(" ");
    return SENSITIVE_INPUT_PATTERN.test(meta);
  }

  function isVisible(el) {
    if (!el || el.closest("[aria-hidden='true']")) return false;
    const rect = el.getBoundingClientRect();
    if (rect.width < 4 || rect.height < 4) return false;
    const style = window.getComputedStyle(el);
    if (style.display === "none" || style.visibility === "hidden" || style.opacity === "0") {
      return false;
    }
    return true;
  }

  function cleanText(str, maxLen = 75) {
    return String(str || "")
      .replace(/\s+/g, " ")
      .trim()
      .slice(0, maxLen);
  }

  function getLabel(el) {
    const imgAlt =
      el.tagName === "IMG"
        ? el.getAttribute("alt") || el.getAttribute("title") || ""
        : el.querySelector?.("img[alt]")?.getAttribute("alt") || "";
    const raw =
      el.getAttribute("aria-label") ||
      el.getAttribute("placeholder") ||
      el.getAttribute("title") ||
      el.innerText ||
      imgAlt ||
      el.value ||
      "";
    return cleanText(raw, 75);
  }

  function isInteractiveImage(el) {
    if (el.tagName !== "IMG") return true;
    const alt = cleanText(el.getAttribute("alt") || el.getAttribute("title") || "", 60);
    if (alt.length < 2) return false;
    const clickableParent = el.closest(
      "a, button, [role='button'], [role='radio'], [role='option'], li[data-defaultasin], [onclick]"
    );
    if (clickableParent) return true;
    return window.getComputedStyle(el).cursor === "pointer";
  }

  function shortRole(el) {
    const tag = el.tagName.toLowerCase();
    const role = (el.getAttribute("role") || "").toLowerCase();
    if (tag === "select" || role === "combobox") return "select";
    if (tag === "img") return "img";
    if (tag === "input" && el.type === "checkbox") return "chk";
    if (role === "checkbox") return "chk";
    if ((tag === "input" && el.type === "radio") || role === "radio" || role === "option") {
      return "radio";
    }
    if (tag === "input" || tag === "textarea" || role === "searchbox" || role === "textbox") {
      return "input";
    }
    if (tag === "button" || role === "button" || (tag === "input" && el.type === "submit")) {
      return "btn";
    }
    if (tag === "a") return "link";
    return "el";
  }

  function toScreenBounds(rect) {
    const topChrome = Math.max(0, window.outerHeight - window.innerHeight);
    const leftChrome = Math.max(0, window.outerWidth - window.innerWidth) / 2;
    return {
      x: Math.round(window.screenX + leftChrome + rect.left),
      y: Math.round(window.screenY + topChrome + rect.top),
      w: Math.round(rect.width),
      h: Math.round(rect.height),
    };
  }

  function detectCookieBanner() {
    const selectors = [
      "#sp-cc-accept",
      "#onetrust-accept-btn-handler",
      "button[aria-label*='Accepter']",
      "button[aria-label*='Accept all']",
      "[id*='cookie'] button",
      "[class*='consent'] button",
    ];
    for (const sel of selectors) {
      const btn = document.querySelector(sel);
      if (btn && isVisible(btn)) return true;
    }
    return false;
  }

  function takeSnapshot(filterRaw) {
    const filter = (filterRaw || "").trim().toLowerCase();
    const selector = [
      "input:not([type='hidden'])",
      "textarea",
      "select",
      "button",
      "[role='button']",
      "[role='combobox']",
      "[role='radio']",
      "[role='option']",
      "[role='checkbox']",
      "main a[href], article a[href], h1 a, h2 a, h3 a, a[href]",
      "img[alt], img[title]",
    ].join(",");

    const mainEl = document.querySelector("main, [role='main'], #search, #content");
    const rawCandidates = Array.from(document.querySelectorAll(selector));
    // Prioriser les éléments dans la zone principale + champs de recherche + variantes
    const candidates = rawCandidates.sort((a, b) => {
      const aPri = (mainEl && mainEl.contains(a)) || a.tagName === "INPUT" || a.tagName === "SELECT" ? 0 : 1;
      const bPri = (mainEl && mainEl.contains(b)) || b.tagName === "INPUT" || b.tagName === "SELECT" ? 0 : 1;
      return aPri - bPri;
    });

    nodeMap = new Map();
    const nodes = [];
    const seenKeys = new Set();
    const maxNodes = filter ? 28 : 48;
    const vh = window.innerHeight;
    const vw = window.innerWidth;

    for (const el of candidates) {
      if (nodes.length >= maxNodes) break;
      if (!isVisible(el)) continue;
      if (!isInteractiveImage(el)) continue;

      const label = getLabel(el);
      const role = shortRole(el);
      if (!label && role !== "input" && role !== "select") continue;

      const dedupeKey = `${role}|${label.toLowerCase()}`;
      if (label && seenKeys.has(dedupeKey)) continue;

      const rect = el.getBoundingClientRect();
      const inView = rect.bottom > 0 && rect.top < vh && rect.right > 0 && rect.left < vw;

      if (filter) {
        if (!label.toLowerCase().includes(filter)) continue;
      } else if (!inView) {
        continue;
      }

      seenKeys.add(dedupeKey);
      const id = nodes.length + 1;
      nodeMap.set(id, el);

      const entry = {
        id,
        role,
        name: label + (inView ? "" : " (offscreen)"),
        bounds: toScreenBounds(rect),
      };
      if (role === "input" && typeof el.value === "string" && !isSensitiveInput(el)) {
        entry.value = el.value.slice(0, 80);
      } else if (role === "select" && el.tagName === "SELECT") {
        const selected = el.options?.[el.selectedIndex]?.text || el.value || "";
        if (selected) entry.value = cleanText(selected, 40);
      }
      nodes.push(entry);
    }

    return {
      url: location.href,
      title: cleanText(document.title, 80),
      cookie_banner: detectCookieBanner(),
      nodes,
    };
  }

  /// Extraction structurée ultra-compacte (~60-100 tokens) adaptée aux sites majeurs.
  /// Peuple aussi `nodeMap` pour que l'IA puisse appeler `click_element(id)` juste après !
  function extractStructured() {
    const host = location.hostname.toLowerCase();
    nodeMap = new Map();
    const items = [];
    let summary = "";
    let kind = "generic";

    const pushClickable = (el, title, meta = "") => {
      if (!el || !title) return;
      const id = items.length + 1;
      nodeMap.set(id, el);
      const rect = el.getBoundingClientRect();
      items.push({
        id,
        title: cleanText(title, 85),
        meta: cleanText(meta, 55),
        bounds: toScreenBounds(rect),
      });
    };

    if (host.includes("wikipedia.org")) {
      kind = "wikipedia";
      const searchLinks = Array.from(document.querySelectorAll(".mw-search-result-heading a"));
      if (searchLinks.length > 0) {
        for (const a of searchLinks.slice(0, 8)) {
          const snippet = a.closest("li")?.querySelector(".searchresult")?.innerText || "";
          pushClickable(a, a.innerText, snippet);
        }
      } else {
        const heading = document.querySelector("#firstHeading")?.innerText || document.title;
        const paras = Array.from(document.querySelectorAll("#mw-content-text .mw-parser-output > p"))
          .map((p) => cleanText(p.innerText, 240))
          .filter((t) => t.length > 40)
          .slice(0, 2);
        summary = `${cleanText(heading, 70)} — ${paras.join(" ")}`.slice(0, 480);
        const tocLinks = Array.from(document.querySelectorAll("#mw-content-text a[href^='/wiki/']"))
          .filter((a) => isVisible(a) && cleanText(a.innerText, 40).length > 2)
          .slice(0, 8);
        for (const a of tocLinks) pushClickable(a, a.innerText, "lien wiki");
      }
    } else if (host.includes("amazon.")) {
      kind = "amazon";
      const cards = Array.from(document.querySelectorAll("[data-component-type='s-search-result']"));
      if (cards.length > 0) {
        for (const card of cards.slice(0, 8)) {
          const link = card.querySelector("h2 a, a.a-link-normal.s-line-clamp-2, a.a-link-normal[href*='/dp/']");
          const title = card.querySelector("h2")?.innerText || link?.innerText || "";
          const price = card.querySelector(".a-price .a-offscreen")?.innerText || "";
          const rating = card.querySelector(".a-icon-alt")?.innerText || "";
          if (link && title) {
            pushClickable(link, title, [price, rating].filter(Boolean).join(" · "));
          }
        }
      } else {
        const title = document.querySelector("#productTitle")?.innerText || document.title;
        const price =
          document.querySelector(".a-price .a-offscreen")?.innerText ||
          document.querySelector("#priceblock_ourprice")?.innerText ||
          "";
        const selectedColor =
          document.querySelector(
            "#variation_color_name .selection, #inline-twister-expanded-dimension-text-color_name"
          )?.innerText || "";
        const cartConfirm =
          document.querySelector(
            "#NATC_SMART_WAGON_CONF_MSG_SUCCESS, .sw-atc-text, #sw-atc-details-single-container"
          )?.innerText || "";
        const parts = [cleanText(title, 110)];
        if (selectedColor) parts.push(`Couleur sélectionnée : ${cleanText(selectedColor, 40)}`);
        if (price) parts.push(`Prix : ${cleanText(price, 25)}`);
        if (cartConfirm) parts.push(`Statut : ${cleanText(cartConfirm, 120)}`);
        summary = parts.join(" — ");
        const addBtn = document.querySelector("#add-to-cart-button, input[name='submit.add-to-cart']");
        if (addBtn && isVisible(addBtn)) {
          pushClickable(addBtn, "Ajouter au panier", "bouton panier");
        }
        const swatches = Array.from(
          document.querySelectorAll(
            "#variation_color_name img[alt], #inline-twister-row-color_name img[alt], .swatchAvailable img[alt]"
          )
        ).filter((img) => isVisible(img));
        const seenSwatches = new Set();
        for (const img of swatches) {
          if (seenSwatches.size >= 6) break;
          const colorName = cleanText(img.getAttribute("alt") || "", 45);
          if (!colorName || seenSwatches.has(colorName.toLowerCase())) continue;
          seenSwatches.add(colorName.toLowerCase());
          pushClickable(img, colorName, "couleur/variante");
        }
        const cartLink = document.querySelector("#nav-cart, a[href*='/gp/cart/view.html']");
        if (cartLink && isVisible(cartLink)) {
          pushClickable(cartLink, "Voir le panier", "navigation panier");
        }
      }
    } else if (host.includes("youtube.com")) {
      kind = "youtube";
      const videos = Array.from(
        document.querySelectorAll("ytd-video-renderer a#video-title, ytd-rich-item-renderer a#video-title-link")
      );
      for (const a of videos.slice(0, 8)) {
        const container = a.closest("ytd-video-renderer, ytd-rich-item-renderer");
        const channel = container?.querySelector("#channel-name, ytd-channel-name")?.innerText || "";
        pushClickable(a, a.innerText || a.getAttribute("title"), channel);
      }
      if (items.length === 0) {
        const vidTitle = document.querySelector("h1.ytd-watch-metadata, h1.title")?.innerText || document.title;
        const vid = document.querySelector("video");
        let mediaInfo = "";
        if (vid && Number.isFinite(vid.duration) && vid.duration > 0) {
          mediaInfo = ` — Lecture : ${formatTimestamp(vid.currentTime)} / ${formatTimestamp(vid.duration)} (${vid.paused ? "en pause" : "en lecture"}, x${vid.playbackRate})`;
        }
        summary = `${cleanText(vidTitle, 140)}${mediaInfo}`;
      }
    } else if (host.includes("github.com")) {
      kind = "github";
      const repos = Array.from(
        document.querySelectorAll("[data-testid='results-list'] a[href^='/'], article h2 a, .repo-list a.v-align-middle")
      ).filter((a) => isVisible(a) && cleanText(a.innerText, 60).length > 1);
      for (const a of repos.slice(0, 8)) {
        pushClickable(a, a.innerText, a.getAttribute("href") || "");
      }
      if (items.length === 0) {
        const readme = document.querySelector("article.markdown-body")?.innerText || "";
        summary = cleanText(readme, 380);
      }
    } else {
      const headings = Array.from(document.querySelectorAll("main a h3, h2 a, h3 a, article a[href]"))
        .filter((el) => isVisible(el))
        .slice(0, 8);
      for (const el of headings) {
        const link = el.closest("a") || el;
        pushClickable(link, el.innerText, "");
      }
      const mainText = (document.querySelector("main, article") || document.body)?.innerText || "";
      summary = cleanText(mainText, 320);
    }

    return {
      kind,
      url: location.href,
      title: cleanText(document.title, 80),
      cookie_banner: detectCookieBanner(),
      summary,
      items,
    };
  }

  function clickNode(id) {
    const el = nodeMap.get(Number(id));
    if (!el || !document.contains(el)) {
      throw new Error(`Élément [${id}] introuvable (rappelle get_ui_tree ou browser_extract d'abord).`);
    }
    const label = getLabel(el);
    if (isDangerous(label)) {
      throw new Error(`Action bloquée par sécurité (paiement/achat/suppression) : "${label}".`);
    }
    el.scrollIntoView({ behavior: "instant", block: "center" });
    const rect = el.getBoundingClientRect();
    const bounds = toScreenBounds(rect);
    el.focus?.();
    el.click();
    return { clicked: label || el.tagName, bounds };
  }

  function typeIntoNode(id, text, submit) {
    const el = nodeMap.get(Number(id));
    if (!el || !document.contains(el)) {
      throw new Error(`Champ [${id}] introuvable.`);
    }
    if (isSensitiveInput(el)) {
      throw new Error("Saisie bloquée sur un champ sensible (mot de passe ou carte bancaire).");
    }
    el.scrollIntoView({ behavior: "instant", block: "center" });
    const bounds = toScreenBounds(el.getBoundingClientRect());
    el.focus();
    const proto = el.tagName === "TEXTAREA" ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
    const setter = Object.getOwnPropertyDescriptor(proto, "value")?.set;
    if (setter) setter.call(el, text);
    else el.value = text;
    el.dispatchEvent(new Event("input", { bubbles: true }));
    el.dispatchEvent(new Event("change", { bubbles: true }));

    if (submit) {
      const form = el.closest("form");
      if (form) {
        form.requestSubmit ? form.requestSubmit() : form.submit();
      } else {
        el.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", code: "Enter", keyCode: 13, bubbles: true }));
      }
    }
    return { typed: text, submit: Boolean(submit), bounds };
  }

  function formatTimestamp(sec) {
    const s = Math.max(0, Math.floor(sec || 0));
    const h = Math.floor(s / 3600);
    const m = Math.floor((s % 3600) / 60);
    const r = s % 60;
    const pad = (n) => String(n).padStart(2, "0");
    return h > 0 ? `${h}:${pad(m)}:${pad(r)}` : `${m}:${pad(r)}`;
  }

  function controlMedia(args) {
    const video = document.querySelector("video");
    if (!video) {
      throw new Error("Aucun lecteur vidéo actif sur cette page.");
    }
    const action = String(args.action || "status").toLowerCase();
    const duration = Number.isFinite(video.duration) ? video.duration : 0;

    if (action === "seek") {
      let target = typeof args.seconds === "number" ? args.seconds : null;
      if (target === null && typeof args.delta_seconds === "number") {
        target = (video.currentTime || 0) + args.delta_seconds;
      }
      if (target === null) {
        throw new Error("Paramètre 'seconds' ou 'delta_seconds' requis pour seek.");
      }
      if (duration > 0) target = Math.max(0, Math.min(duration - 0.5, target));
      else target = Math.max(0, target);
      video.currentTime = target;
      if (video.paused && args.autoplay !== false) {
        video.play?.().catch?.(() => {});
      }
    } else if (action === "play") {
      video.play?.().catch?.(() => {});
    } else if (action === "pause") {
      video.pause?.();
    } else if (action === "toggle") {
      if (video.paused) video.play?.().catch?.(() => {});
      else video.pause?.();
    } else if (action === "speed") {
      const rate = Math.max(0.25, Math.min(4.0, Number(args.rate || 1)));
      video.playbackRate = rate;
    } else if (action === "mute") {
      video.muted = true;
    } else if (action === "unmute") {
      video.muted = false;
    } else if (action === "volume") {
      video.muted = false;
      video.volume = Math.max(0, Math.min(1, Number(args.volume ?? 0.8)));
    }

    // Calcule la position écran sur la barre de progression pour y glisser le curseur IA
    let bounds = toScreenBounds(video.getBoundingClientRect());
    const bar = document.querySelector(".ytp-progress-bar, [role='slider'][aria-label*='Curseur'], [role='slider']");
    if (bar && isVisible(bar) && duration > 0) {
      const br = bar.getBoundingClientRect();
      const ratio = Math.max(0, Math.min(1, (video.currentTime || 0) / duration));
      const px = br.left + br.width * ratio;
      bounds = toScreenBounds({ left: px - 8, top: br.top - 4, width: 16, height: Math.max(12, br.height + 8) });
    }

    const currStr = formatTimestamp(video.currentTime);
    const durStr = duration > 0 ? formatTimestamp(duration) : "?";
    return {
      action,
      current_seconds: Math.round(video.currentTime || 0),
      duration_seconds: Math.round(duration),
      paused: Boolean(video.paused),
      rate: video.playbackRate,
      muted: Boolean(video.muted),
      message: `Vidéo à ${currStr} / ${durStr} (${video.paused ? "en pause" : "en lecture"}, x${video.playbackRate})`,
      bounds,
    };
  }

  chrome.runtime.onMessage.addListener((msg, _sender, sendResponse) => {
    try {
      const { action, args = {} } = msg;
      if (action === "snapshot") {
        sendResponse({ ok: true, result: takeSnapshot(args.filter) });
      } else if (action === "extract") {
        sendResponse({ ok: true, result: extractStructured() });
      } else if (action === "media") {
        sendResponse({ ok: true, result: controlMedia(args) });
      } else if (action === "click") {
        sendResponse({ ok: true, result: clickNode(args.id) });
      } else if (action === "type") {
        sendResponse({ ok: true, result: typeIntoNode(args.id, args.text || "", args.submit) });
      } else if (action === "scroll") {
        const delta = (args.direction === "up" ? -1 : 1) * Math.round(window.innerHeight * 0.72);
        window.scrollBy({ top: delta, behavior: "smooth" });
        sendResponse({ ok: true, result: { scrolled: delta } });
      } else {
        sendResponse({ ok: false, error: `Action inconnue: ${action}` });
      }
    } catch (err) {
      sendResponse({ ok: false, error: String(err?.message || err) });
    }
    return true;
  });
})();
