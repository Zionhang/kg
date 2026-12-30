/* 行测训练（真题训练）作答页：导出 PDF 题目卷 / 解析卷
 * 前端打包产物没有源码，这里通过外部脚本注入按钮，不修改 React 内部状态。
 * 流程：读取当前训练会话 -> 生成打印版 HTML（A4 宋体五号）-> 原生另存为对话框
 *      -> 后端 WebView2 PrintToPdf 直接落盘；失败时降级为系统打印对话框。
 */
(function () {
  "use strict";

  var internals = window.__TAURI_INTERNALS__;
  if (!internals || typeof internals.invoke !== "function") return;
  // 移动端打印卷不在本次范围（Android WebView 不支持这套导出链路）
  if (/Android/i.test(navigator.userAgent || "")) return;
  var invoke = function (cmd, payload) {
    return internals.invoke(cmd, payload || {});
  };

  var BAR_ID = "practice-export-bar";
  var ROOT_ID = "practice-print-root";
  var STYLE_ID = "practice-print-style";
  var UI_STYLE_ID = "practice-export-ui-style";
  var TOAST_ID = "practice-export-toast";

  var busyKind = null;
  var toastTimer = null;
  var assetCache = new Map();
  var materialCache = new Map();
  var kpCache = new Map();

  // ─── 基础工具 ──────────────────────────────────────────────────────

  function escapeHtml(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function uniq(list) {
    var out = [];
    list.forEach(function (item) {
      if (out.indexOf(item) === -1) out.push(item);
    });
    return out;
  }

  function toList(value) {
    if (Array.isArray(value)) return value;
    if (typeof value === "string" && value.trim()) return [value.trim()];
    return [];
  }

  function pad2(n) {
    return String(n).padStart(2, "0");
  }

  function hashText(text) {
    var h = 5381;
    var s = String(text || "");
    for (var i = 0; i < s.length; i++) {
      h = ((h << 5) + h + s.charCodeAt(i)) | 0;
    }
    return "m" + (h >>> 0).toString(36);
  }

  function mapLimit(items, limit, worker) {
    var index = 0;
    var runners = [];
    var count = Math.min(limit, items.length);
    for (var i = 0; i < count; i++) {
      runners.push(
        (function run() {
          if (index >= items.length) return Promise.resolve();
          var current = items[index++];
          return Promise.resolve()
            .then(function () {
              return worker(current);
            })
            .catch(function () {})
            .then(run);
        })()
      );
    }
    return Promise.all(runners);
  }

  // ─── 文本与图片清洗 ────────────────────────────────────────────────

  var MAT_LINK_RE = /!?\[\[[^\]]*\bMAT-[A-Z0-9-]+(?:\.md)?(?:\|[^\]]*)?\]\]\s*/gi;
  var LEADING_MAT_RE = /^\s*MAT-[A-Z0-9-]+(?:\s+|$)/i;
  var STEM_JUNK_RE =
    /(?:原始Word中未(?:提取到|包含可识别的本题)题干[^\n]*|待补充来源后复核。?|题目正在全力以赴征集[^\n]*)/g;
  var PLACEHOLDER_OPTION_RE = /^(?:原始Word未提取到该选项，?待复核。?|待复核。?|缺失)$/;

  function stripMatLinks(text) {
    var s = String(text == null ? "" : text);
    s = s.replace(MAT_LINK_RE, "");
    s = s.replace(LEADING_MAT_RE, "");
    return s.trim();
  }

  function cleanStem(text) {
    var s = String(text == null ? "" : text).replace(STEM_JUNK_RE, "");
    return stripMatLinks(s).replace(/\n{3,}/g, "\n\n").trim();
  }

  function cleanOptionText(text) {
    var s = String(text == null ? "" : text).trim();
    if (!s || PLACEHOLDER_OPTION_RE.test(s)) return "";
    return stripMatLinks(s);
  }

  var MATERIAL_DROP_SECTIONS = new Set(["关联题目", "来源"]);
  var MATERIAL_DROP_HEADINGS = new Set(["材料原文", "材料正文"]);
  var MATERIAL_NOISE_RE = /^(?:材料(?:正文|原文)由原始\s*Word|本则资料的相应正文由原)/;

  function plainHeadingTitle(line) {
    var trimmed = String(line || "").trim();
    var m = trimmed.match(/^(#{1,6})\s+(.+?)\s*#*\s*$/);
    if (m) {
      return { level: m[1].length, title: m[2].replace(/[*_`]/g, "").replace(/[:：]\s*$/, "").trim() };
    }
    // 兼容「**关联题目**」「来源」这类不加 # 的单独标题行，避免误伤正文里的“来源：xxx”
    var bold = trimmed.match(/^(?:\*\*|__)(.+?)(?:\*\*|__)$/);
    if (bold) {
      var boldTitle = bold[1].trim();
      if (MATERIAL_DROP_SECTIONS.has(boldTitle)) return { level: 2, title: boldTitle };
    } else if (MATERIAL_DROP_SECTIONS.has(trimmed)) {
      return { level: 2, title: trimmed };
    }
    return null;
  }

  function stripMarkdownSections(text, dropSections, dropHeadings) {
    var lines = String(text || "").split("\n");
    var out = [];
    var skipLevel = 0;
    var inFence = null;
    for (var i = 0; i < lines.length; i++) {
      var line = lines[i];
      var trimmed = line.trim();
      var fence = trimmed.startsWith("```") ? "`" : trimmed.startsWith("~~~") ? "~" : null;
      if (fence) {
        if (inFence) {
          if (inFence === fence) inFence = null;
        } else {
          inFence = fence;
        }
      }
      if (!inFence) {
        var info = plainHeadingTitle(trimmed);
        if (info) {
          if (skipLevel > 0 && info.level > skipLevel) {
            continue;
          }
          skipLevel = 0;
          if (dropSections && dropSections.has(info.title)) {
            skipLevel = info.level;
            continue;
          }
          if (dropHeadings && dropHeadings.has(info.title)) {
            continue;
          }
        }
      }
      if (skipLevel > 0) continue;
      if (MATERIAL_NOISE_RE.test(trimmed)) continue;
      out.push(line);
    }
    return out.join("\n").replace(/\n{3,}/g, "\n\n").trim();
  }

  function cleanMaterialText(text) {
    var s = stripMatLinks(String(text == null ? "" : text));
    return stripMarkdownSections(s, MATERIAL_DROP_SECTIONS, MATERIAL_DROP_HEADINGS);
  }

  function cleanExplanation(text) {
    return String(text == null ? "" : text).replace(/\r\n/g, "\n").trim();
  }

  function normalizeAssetKey(raw) {
    var s = String(raw == null ? "" : raw).trim();
    s = s.replace(/^!?\[\[/, "").replace(/\]\]$/, "");
    s = s.split("|")[0].trim();
    s = s.replace(/^\.\//, "").replace(/^\/+/, "");
    return s;
  }

  function isMaterialLink(name) {
    return /\.md$/i.test(name) || /\bMAT-[A-Z0-9-]+/i.test(name);
  }

  function lookupAsset(raw, assets) {
    var key = normalizeAssetKey(raw);
    if (!key) return "";
    if (assets.byKey.has(key)) return assets.byKey.get(key);
    var base = key.split("/").pop();
    if (base && assets.byBase.has(base)) return assets.byBase.get(base);
    return "";
  }

  function collectImageLinks(text, target) {
    if (!text) return;
    var s = String(text);
    var m;
    var reBracket = /!\[\[([^\]]+)\]\]/g;
    while ((m = reBracket.exec(s))) {
      var name = normalizeAssetKey(m[1]);
      if (name && !isMaterialLink(name)) target.add(name);
    }
    var reParen = /!\[[^\]]*\]\(([^)]+)\)/g;
    while ((m = reParen.exec(s))) {
      var raw = m[1].trim().split(/\s+/)[0].replace(/^<|>$/g, "");
      var n2 = normalizeAssetKey(raw);
      if (n2 && !isMaterialLink(n2) && !/^https?:/i.test(n2)) target.add(n2);
    }
  }

  // ─── Markdown 渲染（面向打印的精简版） ───────────────────────────

  function inlineHtml(text, assets) {
    if (text == null || text === "") return "";
    var tokens = [];
    var protectImage = function (link, alt) {
      var key = normalizeAssetKey(link);
      if (!key || isMaterialLink(key)) return "";
      if (/^https?:/i.test(key)) return '<span class="pwe-img-missing">[图片]</span>';
      var url = lookupAsset(key, assets);
      var altText = escapeHtml(alt || "");
      tokens.push(
        url
          ? '<img class="pwe-img" src="' + url + '" alt="' + altText + '">'
          : '<span class="pwe-img-missing">[图片未收录]</span>'
      );
      return "\u0000IMG" + (tokens.length - 1) + "\u0000";
    };
    var s = String(text);
    s = s.replace(/!\[\[([^\]]+)\]\]/g, function (_m, inner) {
      var parts = inner.split("|");
      return protectImage(parts[0], parts[1] || "");
    });
    s = s.replace(/!\[([^\]]*)\]\(([^)]+)\)/g, function (_m, alt, target) {
      var t = target.trim().split(/\s+/)[0].replace(/^<|>$/g, "");
      return protectImage(t, alt);
    });
    s = escapeHtml(s);
    s = s.replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>");
    s = s.replace(/__([^_]+)__/g, "<strong>$1</strong>");
    s = s.replace(/`([^`]+)`/g, "<code>$1</code>");
    s = s.replace(/\u0000IMG(\d+)\u0000/g, function (_m, idx) {
      return tokens[Number(idx)] || "";
    });
    return s;
  }

  function splitTableRow(line) {
    var s = line.trim();
    if (s.charAt(0) === "|") s = s.slice(1);
    if (s.charAt(s.length - 1) === "|") s = s.slice(0, -1);
    return s.split(/(?<!\\)\|/).map(function (cell) {
      return cell.replace(/\\\|/g, "|").trim();
    });
  }

  function isTableDelimiter(line) {
    var t = String(line || "").trim();
    return t.indexOf("|") >= 0 && /^[\s|:\-]+$/.test(t) && t.indexOf("-") >= 0;
  }

  function renderTable(header, rows, assets) {
    var colCount = header.length;
    rows.forEach(function (row) {
      if (row.length > colCount) colCount = row.length;
    });
    var html = '<table class="pwe-table">';
    html += "<thead><tr>";
    for (var c = 0; c < colCount; c++) {
      html += "<th>" + inlineHtml(header[c] || "", assets) + "</th>";
    }
    html += "</tr></thead><tbody>";
    rows.forEach(function (row) {
      html += "<tr>";
      for (var i = 0; i < colCount; i++) {
        html += "<td>" + inlineHtml(row[i] || "", assets) + "</td>";
      }
      html += "</tr>";
    });
    html += "</tbody></table>";
    return html;
  }

  function renderMarkdown(text, assets) {
    var raw = String(text == null ? "" : text).replace(/\r\n/g, "\n");
    var lines = raw.split("\n");
    var out = [];
    var i = 0;
    while (i < lines.length) {
      var line = lines[i];
      var trimmed = line.trim();
      if (!trimmed) {
        i++;
        continue;
      }
      if (/^<!--.*-->$/.test(trimmed)) {
        i++;
        continue;
      }
      if (trimmed.charAt(0) === "|" && i + 1 < lines.length && isTableDelimiter(lines[i + 1])) {
        var header = splitTableRow(trimmed);
        var rows = [];
        i += 2;
        while (i < lines.length && lines[i].trim().charAt(0) === "|") {
          rows.push(splitTableRow(lines[i].trim()));
          i++;
        }
        out.push(renderTable(header, rows, assets));
        continue;
      }
      var heading = trimmed.match(/^(#{1,6})\s+(.+?)\s*#*$/);
      if (heading) {
        out.push('<div class="pwe-md-heading">' + inlineHtml(heading[2], assets) + "</div>");
        i++;
        continue;
      }
      if (/^(-{3,}|\*{3,}|_{3,})$/.test(trimmed)) {
        i++;
        continue;
      }
      var list = trimmed.match(/^(?:([-*+])|(\d+)[.)、])\s+(.*)$/);
      if (list) {
        var marker = list[1] ? "•" : list[2] + ".";
        out.push(
          '<div class="pwe-md-li"><span class="pwe-md-li-marker">' +
            escapeHtml(marker) +
            "</span><span>" +
            inlineHtml(list[3], assets) +
            "</span></div>"
        );
        i++;
        continue;
      }
      var quote = trimmed.match(/^>\s?(.*)$/);
      if (quote) {
        out.push('<div class="pwe-md-quote">' + inlineHtml(quote[1], assets) + "</div>");
        i++;
        continue;
      }
      if (/^!\[\[[^\]]+\]\]$/.test(trimmed) || /^!\[[^\]]*\]\([^)]+\)$/.test(trimmed)) {
        out.push('<div class="pwe-figure">' + inlineHtml(trimmed, assets) + "</div>");
        i++;
        continue;
      }
      out.push('<div class="pwe-md-line">' + inlineHtml(trimmed, assets) + "</div>");
      i++;
    }
    return out.join("");
  }

  // ─── 数据加载 ──────────────────────────────────────────────────────

  function fetchMaterial(materialId) {
    if (!materialCache.has(materialId)) {
      var p = invoke("vault_get_material", { materialId: materialId }).catch(function () {
        return null;
      });
      materialCache.set(materialId, p);
    }
    return materialCache.get(materialId);
  }

  function fetchKpTitle(kpId) {
    if (!kpCache.has(kpId)) {
      var p = invoke("vault_get_knowledge_point", { knowledgePointId: kpId })
        .then(function (kp) {
          if (!kp || typeof kp.title !== "string") return "";
          var title = kp.title.replace(/^#+\s*/, "").trim();
          return title.length > 40 ? title.slice(0, 40) + "…" : title;
        })
        .catch(function () {
          return "";
        });
      kpCache.set(kpId, p);
    }
    return kpCache.get(kpId);
  }

  async function buildPrintModel() {
    var session = await invoke("learning_session_resume", { mode: "practice" });
    var rawQuestions = session && Array.isArray(session.questions) ? session.questions : [];
    if (!rawQuestions.length) {
      throw new Error("当前没有可导出的训练题目，请先点击「生成训练」。");
    }
    var questions = rawQuestions.filter(function (q) {
      return q && q.questionId && q.itemModel !== "constructed_response";
    });
    if (!questions.length) {
      throw new Error("当前训练为申论主观题，暂只支持行测客观题导出 PDF。");
    }

    // 1) 材料：优先题干内联材料，否则按 materialId 读取材料文件
    for (var q of questions) {
      var inline = typeof q.material === "string" ? cleanMaterialText(q.material) : "";
      var mat = null;
      if (inline) {
        mat = {
          key: (q.materialId || "").trim() || "inline:" + hashText(inline),
          body: inline,
          assets: [],
        };
      } else {
        var mid = (q.materialId || "").trim();
        if (mid) {
          var m = await fetchMaterial(mid);
          mat = {
            key: mid,
            body: m && typeof m.body === "string" ? cleanMaterialText(m.body) : "",
            assets: m && Array.isArray(m.assetUrls) ? m.assetUrls : [],
          };
        }
      }
      q.__mat = mat;
    }

    // 2) 收集所有需要的图片附件并转成 data URL
    var assetPaths = new Set();
    questions.forEach(function (q) {
      toList(q.assetUrls).forEach(function (p) {
        var key = normalizeAssetKey(p);
        if (key && !isMaterialLink(key)) assetPaths.add(key);
      });
      collectImageLinks(q.stem, assetPaths);
      collectImageLinks(q.explanation, assetPaths);
      (Array.isArray(q.options) ? q.options : []).forEach(function (o) {
        if (o && o.text) collectImageLinks(o.text, assetPaths);
      });
      if (q.__mat) {
        toList(q.__mat.assets).forEach(function (p) {
          var key = normalizeAssetKey(p);
          if (key && !isMaterialLink(key)) assetPaths.add(key);
        });
        collectImageLinks(q.__mat.body, assetPaths);
      }
    });
    var assets = { byKey: new Map(), byBase: new Map() };
    var list = Array.from(assetPaths).filter(function (p) {
      return p && !isMaterialLink(p) && !/^https?:/i.test(p);
    });
    await mapLimit(list, 6, async function (path) {
      var url = assetCache.get(path);
      if (url === undefined) {
        try {
          url = await invoke("vault_get_asset_data_url", { assetPath: path });
        } catch (e) {
          url = "";
        }
        url = url || "";
        assetCache.set(path, url);
      }
      if (!url) return;
      var key = normalizeAssetKey(path);
      var base = key.split("/").pop();
      assets.byKey.set(key, url);
      if (base && !assets.byBase.has(base)) assets.byBase.set(base, url);
    });

    // 3) 考点名称（用于解析卷「考点 / 规律」带出）
    var kpTitles = {};
    await Promise.all(
      questions.map(async function (q) {
        var ids = Array.isArray(q.knowledgePointIds) ? q.knowledgePointIds.filter(Boolean) : [];
        var titles = [];
        for (var id of ids) {
          var title = await fetchKpTitle(id);
          if (title) titles.push(title);
        }
        if (titles.length) kpTitles[q.questionId] = titles;
      })
    );

    return { questions: questions, assets: assets, kpTitles: kpTitles, session: session };
  }

  // ─── 打印卷渲染 ────────────────────────────────────────────────────

  function answerOf(q) {
    if (Array.isArray(q.correctAnswer)) {
      var joined = q.correctAnswer.join("").trim();
      if (joined) return joined;
    } else if (q.correctAnswer != null && String(q.correctAnswer).trim()) {
      return String(q.correctAnswer).trim();
    }
    return "—";
  }

  function formatDateTime(d) {
    return (
      d.getFullYear() +
      "-" +
      pad2(d.getMonth() + 1) +
      "-" +
      pad2(d.getDate()) +
      " " +
      pad2(d.getHours()) +
      ":" +
      pad2(d.getMinutes())
    );
  }

  function buildMeta(questions, now) {
    var regions = uniq(questions.map(function (q) { return q.region; }).filter(Boolean));
    var years = uniq(
      questions
        .map(function (q) { return q.year; })
        .filter(function (v) { return v !== undefined && v !== null && v !== ""; })
    ).sort(function (a, b) { return Number(a) - Number(b); });
    var subjects = uniq(questions.map(function (q) { return q.subject; }).filter(Boolean));
    var diffs = uniq(
      questions
        .map(function (q) { return q.difficulty; })
        .filter(function (v) { return v !== undefined && v !== null && v !== ""; })
    )
      .map(Number)
      .filter(function (n) { return !isNaN(n); })
      .sort(function (a, b) { return a - b; });

    var regionLabel =
      regions.length === 0 ? "" : regions.length <= 2 ? regions.join("、") : "多地区";
    var yearLabel =
      years.length === 0
        ? ""
        : years.length === 1
        ? years[0] + "年"
        : years.length === 2
        ? years[0] + "、" + years[1] + "年"
        : years[0] + "-" + years[years.length - 1] + "年";
    var subjectLabel =
      subjects.length === 0
        ? ""
        : subjects.length <= 3
        ? subjects.join("、")
        : subjects.slice(0, 2).join("、") + "等";
    var diffLabel =
      diffs.length === 0
        ? ""
        : diffs.length === 1
        ? "难度 " + diffs[0]
        : "难度 " + diffs[0] + "-" + diffs[diffs.length - 1];

    return [
      regionLabel,
      yearLabel,
      subjectLabel,
      diffLabel,
      "共 " + questions.length + " 题",
      "生成时间 " + formatDateTime(now),
    ]
      .filter(Boolean)
      .join(" · ");
  }

  function buildFileName(questions, kind, now) {
    var subjects = uniq(questions.map(function (q) { return q.subject; }).filter(Boolean));
    var subjectPart = subjects.length === 1 ? subjects[0] : subjects.length > 1 ? "综合" : "";
    subjectPart = String(subjectPart).replace(/[\\/:*?"<>|\s]+/g, "").slice(0, 16);
    var stamp =
      now.getFullYear() + pad2(now.getMonth() + 1) + pad2(now.getDate());
    var kindLabel = kind === "answers" ? "解析卷" : "题目卷";
    return (
      ["有望考公", "行测训练", subjectPart, stamp, kindLabel]
        .filter(Boolean)
        .join("_") + ".pdf"
    );
  }

  function sourceLabel(q) {
    var title = typeof q.title === "string" ? q.title.replace(/^#+\s*/, "").trim() : "";
    if (title) return "来源：" + title;
    var parts = [];
    if (q.year) parts.push(q.year + "年");
    if (q.region) parts.push(q.region);
    if (q.questionType) parts.push(q.questionType);
    return parts.length ? "来源：" + parts.join(" ") : "";
  }

  function renderOptions(q, assets) {
    var opts = Array.isArray(q.options) ? q.options : [];
    var items = [];
    opts.forEach(function (opt) {
      if (!opt) return;
      var key = opt.key == null ? "" : String(opt.key).trim();
      var text = cleanOptionText(opt.text);
      if (!text) return;
      var body = inlineHtml(text, assets);
      if (!body) return;
      items.push(
        '<div class="pwe-option"><span class="pwe-option-key">' +
          (key ? escapeHtml(key) + "." : "") +
          '</span><span class="pwe-option-text">' +
          body +
          "</span></div>"
      );
    });
    return items.length ? '<div class="pwe-options">' + items.join("") + "</div>" : "";
  }

  function renderMaterialBlock(mat, assets) {
    var body = cleanMaterialText(mat.body || "");
    var html = renderMarkdown(body, assets);
    // 补充材料登记了但正文里没写图片嵌入的附件
    (mat.assets || []).forEach(function (assetPath) {
      var key = normalizeAssetKey(assetPath);
      if (!key || isMaterialLink(key)) return;
      var base = key.split("/").pop();
      if (body.indexOf(base) >= 0 || body.indexOf(key) >= 0) return;
      var url = lookupAsset(key, assets);
      if (url) {
        html +=
          '<div class="pwe-figure"><img class="pwe-img" src="' +
          url +
          '" alt="材料图片"></div>';
      }
    });
    return html;
  }

  function renderQuestion(q, index, ctx, withAnswers) {
    var parts = [];
    var mat = q.__mat;
    if (mat && mat.key && mat.body && !ctx.printedMaterials.has(mat.key)) {
      ctx.printedMaterials.add(mat.key);
      var matHtml = renderMaterialBlock(mat, ctx.assets);
      if (matHtml) {
        parts.push(
          '<div class="pwe-material"><div class="pwe-material-label">材料</div><div class="pwe-material-body">' +
            matHtml +
            "</div></div>"
        );
      }
    }
    var stemText = cleanStem(q.stem || "");
    var stemHtml = renderMarkdown(stemText, ctx.assets);
    if (!stemHtml) {
      stemHtml =
        '<div class="pwe-md-line">' + escapeHtml(q.title || "") + "</div>";
    }
    parts.push(
      '<div class="pwe-stem"><span class="pwe-qno">' +
        (index + 1) +
        '.</span><div class="pwe-stem-body">' +
        stemHtml +
        "</div></div>"
    );
    var optsHtml = renderOptions(q, ctx.assets);
    if (optsHtml) parts.push(optsHtml);

    if (withAnswers) {
      parts.push(
        '<div class="pwe-answer"><span class="pwe-label">【答案】</span><strong class="pwe-ans">' +
          escapeHtml(answerOf(q)) +
          "</strong></div>"
      );
      var expText = cleanExplanation(q.explanation || "");
      if (expText) {
        var expHtml = renderMarkdown(expText, ctx.assets);
        if (expHtml) {
          parts.push(
            '<div class="pwe-explanation"><span class="pwe-label">【解析】</span><div class="pwe-exp-body">' +
              expHtml +
              "</div></div>"
          );
        }
      }
      var analyses = Array.isArray(q.analyses)
        ? q.analyses.filter(function (a) {
            return a && a.reviewStatus === "approved" && a.body;
          })
        : [];
      analyses.forEach(function (a) {
        var ah = renderMarkdown(String(a.body), ctx.assets);
        if (ah) {
          parts.push(
            '<div class="pwe-explanation"><span class="pwe-label">【补充解析】</span><div class="pwe-exp-body">' +
              ah +
              "</div></div>"
          );
        }
      });
      var kps = ctx.kpTitles[q.questionId];
      if (kps && kps.length) {
        parts.push(
          '<div class="pwe-kp"><span class="pwe-label">【考点】</span>' +
            escapeHtml(kps.join("、")) +
            "</div>"
        );
      }
      var src = sourceLabel(q);
      if (src) parts.push('<div class="pwe-source">' + escapeHtml(src) + "</div>");
    }
    return '<div class="pwe-question">' + parts.join("") + "</div>";
  }

  function renderAnswerKey(questions) {
    var rows = [];
    for (var i = 0; i < questions.length; i += 5) {
      var chunk = questions.slice(i, i + 5);
      var nums = "";
      var answers = "";
      for (var j = 0; j < 5; j++) {
        if (j < chunk.length) {
          nums += "<td>" + (i + j + 1) + "</td>";
          answers +=
            '<td class="pwe-key-ans">' + escapeHtml(answerOf(chunk[j])) + "</td>";
        } else {
          nums += "<td></td>";
          answers += "<td></td>";
        }
      }
      rows.push('<tr class="pwe-key-num"><th>题号</th>' + nums + "</tr>");
      rows.push("<tr><th>答案</th>" + answers + "</tr>");
    }
    return (
      '<section class="pwe-key"><div class="pwe-key-title">答案速查</div><table class="pwe-key-table">' +
      rows.join("") +
      "</table></section>"
    );
  }

  function renderPaper(model, kind) {
    var now = new Date();
    var withAnswers = kind === "answers";
    var title = withAnswers ? "行测训练 · 解析卷" : "行测训练 · 题目卷";
    var header =
      '<header class="pwe-header"><h1 class="pwe-title">' +
      title +
      '</h1><div class="pwe-meta">' +
      escapeHtml(buildMeta(model.questions, now)) +
      "</div>";
    if (!withAnswers) {
      header += '<div class="pwe-name">姓名：____________　　用时：__________</div>';
    }
    header += "</header>";

    var body = "";
    if (withAnswers) body += renderAnswerKey(model.questions);
    var ctx = {
      assets: model.assets,
      kpTitles: model.kpTitles,
      printedMaterials: new Set(),
    };
    var items = model.questions.map(function (q, idx) {
      return renderQuestion(q, idx, ctx, withAnswers);
    });
    body += '<section class="pwe-questions">' + items.join("") + "</section>";
    return '<div class="pwe-doc">' + header + body + "</div>";
  }

  // ─── 打印样式 ──────────────────────────────────────────────────────

  var PRINT_CSS = [
    "@page { size: A4; margin: 16mm 15mm; }",
    "#practice-print-root { display: none; }",
    "@media print {",
    "  html, body { margin: 0 !important; padding: 0 !important; width: auto !important; height: auto !important; overflow: visible !important; background: #fff !important; }",
    "  body > *:not(#practice-print-root) { display: none !important; }",
    "  #practice-print-root { display: block !important; }",
    "}",
    "#practice-print-root { color: #000 !important; background: #fff !important; font-family: 'SimSun', '宋体', 'Songti SC', 'Noto Serif CJK SC', serif !important; font-size: 10.5pt !important; line-height: 1.45 !important; -webkit-print-color-adjust: exact; print-color-adjust: exact; }",
    "#practice-print-root, #practice-print-root * { box-sizing: border-box !important; }",
    "#practice-print-root .pwe-doc { width: 100%; }",
    "#practice-print-root .pwe-header { margin: 0 0 8pt; padding-bottom: 6pt; border-bottom: 1.2pt solid #000; }",
    "#practice-print-root .pwe-title { margin: 0; font-family: 'SimHei', '黑体', 'Heiti SC', sans-serif; font-size: 15pt; font-weight: 700; line-height: 1.25; text-align: center; letter-spacing: 0.5pt; }",
    "#practice-print-root .pwe-meta { margin: 4pt 0 0; font-size: 9pt; line-height: 1.4; text-align: center; }",
    "#practice-print-root .pwe-name { margin: 6pt 0 0; font-size: 10.5pt; line-height: 1.4; text-align: center; }",
    "#practice-print-root .pwe-material { margin: 0 0 5pt; padding: 2pt 0 2pt 6pt; border-left: 2pt solid #8a8a8a; }",
    "#practice-print-root .pwe-material-label { margin: 0 0 1pt; font-family: 'SimHei', '黑体', sans-serif; font-size: 10pt; font-weight: 700; break-after: avoid; page-break-after: avoid; }",
    "#practice-print-root .pwe-question { margin: 0 0 8pt; }",
    "#practice-print-root .pwe-stem { display: flex; align-items: flex-start; }",
    "#practice-print-root .pwe-qno { flex: 0 0 1.6em; width: 1.6em; font-weight: 700; }",
    "#practice-print-root .pwe-stem-body { flex: 1 1 auto; min-width: 0; }",
    "#practice-print-root .pwe-options { margin: 1pt 0 0 1.6em; }",
    "#practice-print-root .pwe-option { display: flex; align-items: flex-start; margin: 0; padding: 0; }",
    "#practice-print-root .pwe-option-key { flex: 0 0 1.5em; width: 1.5em; }",
    "#practice-print-root .pwe-option-text { flex: 1 1 auto; min-width: 0; }",
    "#practice-print-root .pwe-option, #practice-print-root .pwe-figure, #practice-print-root .pwe-table, #practice-print-root .pwe-md-heading, #practice-print-root .pwe-answer, #practice-print-root .pwe-md-li, #practice-print-root .pwe-md-quote { break-inside: avoid; page-break-inside: avoid; }",
    "#practice-print-root .pwe-md-heading { margin: 4pt 0 1pt; font-family: 'SimHei', '黑体', sans-serif; font-size: 10pt; font-weight: 700; break-after: avoid; page-break-after: avoid; }",
    "#practice-print-root .pwe-md-heading:first-child { margin-top: 0; }",
    "#practice-print-root .pwe-md-line, #practice-print-root .pwe-md-li, #practice-print-root .pwe-md-quote { margin: 0; }",
    "#practice-print-root .pwe-md-li { display: flex; align-items: flex-start; }",
    "#practice-print-root .pwe-md-li-marker { flex: 0 0 1.4em; width: 1.4em; }",
    "#practice-print-root .pwe-md-quote { padding-left: 8pt; border-left: 1pt solid #b5b5b5; color: #333; }",
    "#practice-print-root .pwe-table { width: 100%; margin: 4pt 0; border-collapse: collapse; font-size: 9pt; line-height: 1.35; }",
    "#practice-print-root .pwe-table th, #practice-print-root .pwe-table td { padding: 2pt 4pt; border: 0.6pt solid #555; text-align: center; vertical-align: middle; }",
    "#practice-print-root .pwe-table th { font-weight: 700; }",
    "#practice-print-root .pwe-figure { margin: 3pt 0; text-align: center; }",
    "#practice-print-root .pwe-img { display: block; width: auto; height: auto; max-width: 92%; max-height: 190mm; margin: 3pt auto; }",
    "#practice-print-root .pwe-figure .pwe-img { margin: 2pt auto; }",
    "#practice-print-root .pwe-img-missing { color: #666; font-size: 9pt; }",
    "#practice-print-root .pwe-answer { margin: 4pt 0 0; }",
    "#practice-print-root .pwe-explanation { display: flex; align-items: flex-start; margin: 1pt 0 0; }",
    "#practice-print-root .pwe-label { flex: 0 0 auto; white-space: nowrap; }",
    "#practice-print-root .pwe-exp-body { flex: 1 1 auto; min-width: 0; }",
    "#practice-print-root .pwe-kp { margin: 1pt 0 0; font-size: 9.5pt; }",
    "#practice-print-root .pwe-source { margin: 1pt 0 0; font-size: 8.5pt; color: #444; }",
    "#practice-print-root .pwe-key { margin: 4pt 0 10pt; }",
    "#practice-print-root .pwe-key-title { margin: 0 0 3pt; font-family: 'SimHei', '黑体', sans-serif; font-size: 10.5pt; font-weight: 700; }",
    "#practice-print-root .pwe-key-table { width: 100%; max-width: 500pt; margin: 0 auto; border-collapse: collapse; font-size: 9.5pt; }",
    "#practice-print-root .pwe-key-table th, #practice-print-root .pwe-key-table td { padding: 2pt 4pt; border: 0.6pt solid #333; text-align: center; }",
    "#practice-print-root .pwe-key-table th { font-weight: 700; background: #f0f0f0; }",
    "#practice-print-root .pwe-key-table .pwe-key-ans, #practice-print-root .pwe-ans { font-weight: 700; }",
    "#practice-print-root strong { font-weight: 700; }",
    "#practice-print-root code { font-family: Consolas, 'Courier New', monospace; font-size: 9.5pt; }",
  ].join("\n");

  var UI_CSS = [
    "#practice-export-bar.pwex-bar { display: flex; align-items: center; justify-content: flex-end; gap: 8px; flex-wrap: wrap; padding: 8px 2px 0; }",
    "#practice-export-bar .pwex-bar-hint { margin-right: auto; color: #5b6b7f; font-size: 12px; line-height: 1.4; }",
    "#practice-export-bar .pwex-btn { appearance: none; border: 1px solid #c9d5e3; border-radius: 10px; background: #fff; color: #14504c; padding: 7px 14px; font-size: 13px; font-weight: 600; line-height: 1.2; cursor: pointer; transition: background 0.15s, border-color 0.15s, box-shadow 0.15s; }",
    "#practice-export-bar .pwex-btn:hover:not(:disabled) { background: #f1f7f6; border-color: #8fb8b2; box-shadow: 0 1px 4px rgba(13, 61, 58, 0.12); }",
    "#practice-export-bar .pwex-btn:disabled { opacity: 0.55; cursor: default; }",
    "#practice-export-toast.pwex-toast { position: fixed; right: 22px; bottom: 24px; z-index: 2147483000; display: flex; align-items: center; gap: 12px; max-width: min(560px, calc(100vw - 44px)); padding: 12px 14px; border-radius: 12px; background: rgba(19, 39, 37, 0.96); color: #fff; font-size: 13px; line-height: 1.5; box-shadow: 0 10px 30px rgba(0, 0, 0, 0.28); }",
    "#practice-export-toast.pwex-toast.is-error { background: rgba(122, 28, 28, 0.96); }",
    "#practice-export-toast.pwex-toast.is-warn { background: rgba(112, 72, 10, 0.96); }",
    "#practice-export-toast .pwex-toast-text { flex: 1 1 auto; min-width: 0; word-break: break-all; white-space: pre-wrap; }",
    "#practice-export-toast .pwex-toast-action { flex: 0 0 auto; appearance: none; border: 0; border-radius: 8px; background: #fff; color: #14504c; padding: 6px 10px; font-size: 12px; font-weight: 700; cursor: pointer; }",
    "#practice-export-toast .pwex-toast-close { flex: 0 0 auto; appearance: none; border: 0; background: transparent; color: rgba(255, 255, 255, 0.75); font-size: 18px; line-height: 1; cursor: pointer; padding: 0 2px; }",
  ].join("\n");

  function ensureUiStyle() {
    if (document.getElementById(UI_STYLE_ID)) return;
    var style = document.createElement("style");
    style.id = UI_STYLE_ID;
    style.textContent = UI_CSS;
    (document.head || document.documentElement).appendChild(style);
  }

  // ─── 提示条 ────────────────────────────────────────────────────────

  function showToast(message, options) {
    options = options || {};
    ensureUiStyle();
    var host = document.getElementById(TOAST_ID);
    if (!host) {
      host = document.createElement("div");
      host.id = TOAST_ID;
      document.body.appendChild(host);
    }
    host.className =
      "pwex-toast" +
      (options.tone === "error" ? " is-error" : options.tone === "warn" ? " is-warn" : "");
    host.textContent = "";
    var text = document.createElement("span");
    text.className = "pwex-toast-text";
    text.textContent = message;
    host.appendChild(text);
    if (options.action && typeof options.onAction === "function") {
      var action = document.createElement("button");
      action.type = "button";
      action.className = "pwex-toast-action";
      action.textContent = options.action;
      action.addEventListener("click", function () {
        try {
          options.onAction();
        } catch (e) {}
      });
      host.appendChild(action);
    }
    var close = document.createElement("button");
    close.type = "button";
    close.className = "pwex-toast-close";
    close.setAttribute("aria-label", "关闭提示");
    close.textContent = "×";
    close.addEventListener("click", function () {
      if (host.isConnected) host.remove();
    });
    host.appendChild(close);
    host.style.display = "flex";
    clearTimeout(toastTimer);
    toastTimer = setTimeout(
      function () {
        if (host.isConnected) host.remove();
      },
      options.duration || (options.action ? 15000 : 6000)
    );
  }

  // ─── 打印容器挂载与清理 ───────────────────────────────────────────

  function cleanupPrint() {
    var style = document.getElementById(STYLE_ID);
    if (style) style.remove();
    var root = document.getElementById(ROOT_ID);
    if (root) root.remove();
  }

  function mountPrint(html) {
    cleanupPrint();
    var style = document.createElement("style");
    style.id = STYLE_ID;
    style.textContent = PRINT_CSS;
    document.head.appendChild(style);
    var root = document.createElement("div");
    root.id = ROOT_ID;
    root.setAttribute("aria-hidden", "true");
    root.innerHTML = html;
    document.body.appendChild(root);
    return root;
  }

  async function waitForPrintReady(root) {
    try {
      if (document.fonts && document.fonts.ready) await document.fonts.ready;
    } catch (e) {}
    var images = Array.prototype.slice.call(root.querySelectorAll("img"));
    await Promise.all(
      images.map(function (img) {
        if (img.complete && img.naturalWidth > 0) return Promise.resolve();
        return new Promise(function (resolve) {
          var done = false;
          var finish = function () {
            if (done) return;
            done = true;
            img.removeEventListener("load", finish);
            img.removeEventListener("error", finish);
            resolve();
          };
          img.addEventListener("load", finish);
          img.addEventListener("error", finish);
          setTimeout(finish, 6000);
        });
      })
    );
    await new Promise(function (resolve) {
      requestAnimationFrame(function () {
        requestAnimationFrame(resolve);
      });
    });
    await new Promise(function (resolve) {
      setTimeout(resolve, 80);
    });
  }

  function systemPrintFallback() {
    return new Promise(function (resolve) {
      var done = false;
      var finish = function () {
        if (done) return;
        done = true;
        window.removeEventListener("afterprint", finish);
        resolve();
      };
      window.addEventListener("afterprint", finish);
      try {
        window.print();
      } catch (e) {
        finish();
        return;
      }
      setTimeout(finish, 120000);
    });
  }

  function joinPath(dir, name) {
    if (!dir) return name;
    var sep = dir.indexOf("\\") >= 0 ? "\\" : "/";
    return dir.replace(/[\\/]+$/, "") + sep + name;
  }

  // ─── 导出主流程 ────────────────────────────────────────────────────

  function updateButtons() {
    var buttons = document.querySelectorAll("#" + BAR_ID + " button[data-pwe-kind]");
    Array.prototype.forEach.call(buttons, function (btn) {
      var kind = btn.getAttribute("data-pwe-kind");
      btn.disabled = !!busyKind;
      btn.textContent =
        busyKind && busyKind === kind
          ? "正在导出…"
          : kind === "answers"
          ? "导出 PDF 解析"
          : "导出 PDF 题目";
    });
  }

  async function exportPdf(kind) {
    if (busyKind) return;
    busyKind = kind;
    updateButtons();
    var root = null;
    try {
      var model = await buildPrintModel();
      var html = renderPaper(model, kind);
      var now = new Date();
      var fileName = buildFileName(model.questions, kind, now);
      var dir = "";
      try {
        dir = await invoke("practice_export_default_dir");
      } catch (e) {}
      var defaultPath = joinPath(dir || "", fileName);
      var dialogTitle = kind === "answers" ? "导出 PDF 解析" : "导出 PDF 题目";
      var chosen = await invoke("plugin:dialog|save", {
        options: {
          title: dialogTitle,
          defaultPath: defaultPath,
          filters: [{ name: "PDF 文档", extensions: ["pdf"] }],
        },
      });
      if (!chosen) return;
      chosen = String(chosen);
      if (!/\.pdf$/i.test(chosen)) chosen += ".pdf";

      root = mountPrint(html);
      await waitForPrintReady(root);

      var result = null;
      try {
        result = await invoke("practice_export_pdf", { path: chosen });
      } catch (e) {
        result = { ok: false, error: String((e && e.message) || e) };
      }

      if (result && result.ok) {
        var finalPath = result.path || chosen;
        showToast("已导出到 " + finalPath, {
          action: "打开所在文件夹",
          onAction: function () {
            invoke("practice_reveal_path", { path: finalPath }).catch(function () {});
          },
        });
        cleanupPrint();
        root = null;
      } else {
        showToast(
          "直接导出未成功（" +
            ((result && result.error) || "未知原因") +
            "），已打开系统打印窗口，请选择「另存为 PDF」。",
          { tone: "warn", duration: 8000 }
        );
        await systemPrintFallback();
        cleanupPrint();
        root = null;
      }
    } catch (err) {
      var message =
        err && typeof err === "object" && err.message
          ? err.message
          : String(err || "导出失败，请重试");
      showToast(message, { tone: "error" });
    } finally {
      if (root) {
        cleanupPrint();
      }
      busyKind = null;
      updateButtons();
    }
  }

  // ─── 检测训练作答页并注入按钮 ──────────────────────────────────────

  function currentRoute() {
    // 应用使用 Hash 路由（#/practice?mode=...），同时兼容普通 pathname 路由
    var hash = (location.hash || "").replace(/^#/, "");
    var raw = hash || location.pathname + (location.search || "");
    var qIndex = raw.indexOf("?");
    var path = qIndex >= 0 ? raw.slice(0, qIndex) : raw;
    var query = qIndex >= 0 ? raw.slice(qIndex + 1) : "";
    path = path.replace(/\/+$/, "") || "/";
    return { path: path, params: new URLSearchParams(query) };
  }

  function isObjectivePracticeSession() {
    var route = currentRoute();
    var path = route.path;
    if (path !== "/practice" && !path.endsWith("/practice")) return false;
    var mode = route.params.get("mode");
    if (mode === "exam" || mode === "review") return false;
    var page = document.querySelector(".practice-session-page");
    if (!page) return false;
    // 行测客观题作答页包含 .question-card；申论作答页是 .constructed-card
    return !!page.querySelector(".question-card");
  }

  function syncBar() {
    var existing = document.getElementById(BAR_ID);
    if (!isObjectivePracticeSession()) {
      if (existing) existing.remove();
      return;
    }
    var page = document.querySelector(".practice-session-page");
    if (!page) return;
    if (existing && page.contains(existing)) return;
    if (existing) existing.remove();
    ensureUiStyle();
    var bar = document.createElement("div");
    bar.id = BAR_ID;
    bar.className = "pwex-bar";
    var hint = document.createElement("span");
    hint.className = "pwex-bar-hint";
    hint.textContent = "把本组题打印出来刷";
    bar.appendChild(hint);
    [
      { kind: "questions", label: "导出 PDF 题目" },
      { kind: "answers", label: "导出 PDF 解析" },
    ].forEach(function (item) {
      var btn = document.createElement("button");
      btn.type = "button";
      btn.className = "pwex-btn";
      btn.setAttribute("data-pwe-kind", item.kind);
      btn.textContent = item.label;
      bar.appendChild(btn);
    });
    var topbar = page.querySelector(".session-topbar");
    if (topbar && topbar.parentNode === page) {
      topbar.insertAdjacentElement("afterend", bar);
    } else {
      page.insertBefore(bar, page.firstChild);
    }
    if (busyKind) updateButtons();
  }

  var scheduled = false;
  function scheduleSync() {
    if (scheduled) return;
    scheduled = true;
    requestAnimationFrame(function () {
      scheduled = false;
      syncBar();
    });
  }

  try {
    var observer = new MutationObserver(function () {
      scheduleSync();
    });
    observer.observe(document.documentElement, { childList: true, subtree: true });
  } catch (e) {}

  ["pushState", "replaceState"].forEach(function (name) {
    var original = history[name];
    if (typeof original !== "function") return;
    history[name] = function () {
      var result = original.apply(this, arguments);
      scheduleSync();
      return result;
    };
  });
  window.addEventListener("popstate", scheduleSync);
  window.addEventListener("hashchange", scheduleSync);
  window.addEventListener("load", scheduleSync);

  document.addEventListener(
    "click",
    function (event) {
      var target = event.target;
      if (!target || !target.closest) return;
      var btn = target.closest("#" + BAR_ID + " button[data-pwe-kind]");
      if (!btn) return;
      event.preventDefault();
      event.stopPropagation();
      if (busyKind) return;
      exportPdf(btn.getAttribute("data-pwe-kind"));
    },
    true
  );

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", scheduleSync);
  } else {
    scheduleSync();
  }
  setInterval(scheduleSync, 1200);
})();
