// Content script NoNameProject — lecture DOM ultra-rapide (< 5 ms), clics sûrs et coordonnées écran.
(() => {
  if (window.__nonameBridgeLoaded) return;
  window.__nonameBridgeLoaded = true;

  // Garde-fou sécurité : bloque tout achat / paiement / suppression définitive
  const DANGEROUS_PATTERNS = [
    /passer la commande/i,
    /acheter maintenant/i,
    /buy now/i,
    /place your order/i,
    /proceed to checkout/i,
    /valider.*paiement/i,
    /\bpayer\b/i,
    /supprimer.*compte/i,
    /delete.*account/i,
  ];

  let nodeMap = new Map();

  function isDangerous(text) {
    return DANGEROUS_PATTERNS.some((rx) => rx.test(text || ""));
  }

  function isVisible(el) {
    const rect = el.getBoundingClientRect();
    if (rect.width < 4 || rect.height < 4) return false;
    const style = window.getComputedStyle(el);
    if (style.display === "none" || style.visibility === "hidden" || style.opacity === "0") {
      return false;
    }
    return true;
  }

  function getLabel(el) {
    const raw =
      el.getAttribute("aria-label") ||
      el.getAttribute("placeholder") ||
      el.getAttribute("title") ||
      el.innerText ||
      el.value ||
      "";
    return String(raw).replace(/\s+/g, " ").trim().slice(0, 75);
  }

  function shortRole(el) {
    const tag = el.tagName.toLowerCase();
    const role = (el.getAttribute("role") || "").toLowerCase();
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

  function takeSnapshot(filterRaw) {
    const filter = (filterRaw || "").trim().toLowerCase();
    const selector = [
      "input:not([type='hidden'])",
      "textarea",
      "button",
      "[role='button']",
      "a[href]",
      "h1 a, h2 a, h3 a",
    ].join(",");

    const candidates = Array.from(document.querySelectorAll(selector));
    nodeMap = new Map();
    const nodes = [];
    const maxNodes = filter ? 25 : 42;
    const vh = window.innerHeight;
    const vw = window.innerWidth;

    for (const el of candidates) {
      if (nodes.length >= maxNodes) break;
      if (!isVisible(el)) continue;

      const label = getLabel(el);
      const role = shortRole(el);
      if (!label && role !== "input") continue;

      const rect = el.getBoundingClientRect();
      const inView = rect.bottom > 0 && rect.top < vh && rect.right > 0 && rect.left < vw;

      if (filter) {
        if (!label.toLowerCase().includes(filter)) continue;
      } else if (!inView) {
        continue;
      }

      const id = nodes.length + 1;
      nodeMap.set(id, el);

      const entry = {
        id,
        role,
        name: label + (inView ? "" : " (offscreen)"),
        bounds: toScreenBounds(rect),
      };
      if (role === "input" && typeof el.value === "string" && el.type !== "password") {
        entry.value = el.value.slice(0, 80);
      }
      nodes.push(entry);
    }

    return {
      url: location.href,
      title: document.title.slice(0, 80),
      nodes,
    };
  }

  function clickNode(id) {
    const el = nodeMap.get(Number(id));
    if (!el || !document.contains(el)) {
      throw new Error(`Élément [${id}] introuvable (rappelle browser_snapshot d'abord).`);
    }
    const label = getLabel(el);
    if (isDangerous(label)) {
      throw new Error(`Action bloquée par sécurité (paiement/suppression) : "${label}".`);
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
    if (el.type === "password") {
      throw new Error("Saisie bloquée sur un champ mot de passe.");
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

  chrome.runtime.onMessage.addListener((msg, _sender, sendResponse) => {
    try {
      const { action, args = {} } = msg;
      if (action === "snapshot") {
        sendResponse({ ok: true, result: takeSnapshot(args.filter) });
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
