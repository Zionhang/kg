"use strict";
var __defProp = Object.defineProperty;
var __getOwnPropDesc = Object.getOwnPropertyDescriptor;
var __getOwnPropNames = Object.getOwnPropertyNames;
var __hasOwnProp = Object.prototype.hasOwnProperty;
var __export = (target, all) => {
  for (var name in all)
    __defProp(target, name, { get: all[name], enumerable: true });
};
var __copyProps = (to, from, except, desc) => {
  if (from && typeof from === "object" || typeof from === "function") {
    for (let key of __getOwnPropNames(from))
      if (!__hasOwnProp.call(to, key) && key !== except)
        __defProp(to, key, { get: () => from[key], enumerable: !(desc = __getOwnPropDesc(from, key)) || desc.enumerable });
  }
  return to;
};
var __toCommonJS = (mod) => __copyProps(__defProp({}, "__esModule", { value: true }), mod);

// src/main.ts
var main_exports = {};
__export(main_exports, {
  default: () => AkaogongCompanionPlugin
});
module.exports = __toCommonJS(main_exports);
var import_obsidian2 = require("obsidian");

// src/client.ts
var import_node_net = require("node:net");

// src/protocol.ts
var import_node_crypto = require("node:crypto");
var PROTOCOL_VERSION = 1;
var PLUGIN_VERSION = "0.1.0";
var MAX_FRAME_BYTES = 1024 * 1024;
var MAX_ASSET_CHUNK_BYTES = 512 * 1024;
var MAX_ASSET_BYTES = 20 * 1024 * 1024;
var ALLOWED_ASSET_MIME_TYPES = /* @__PURE__ */ new Set([
  "image/png",
  "image/jpeg",
  "image/webp",
  "image/gif",
  "image/bmp"
]);
var COMPANION_ENDPOINT_PATTERNS = [
  /^\\\\\.\\pipe\\akaogong-obsidian-[0-9a-f]{32}$/i,
  /^\/(?:private\/)?tmp\/akaogong-[0-9a-f]{32}\/obsidian-[0-9a-f]{32}\.sock$/
];
function parseInvitation(params) {
  const invitation = {
    endpoint: params.endpoint ?? "",
    token: params.token ?? "",
    challenge: params.challenge ?? ""
  };
  const validEndpoint = typeof invitation.endpoint === "string" && COMPANION_ENDPOINT_PATTERNS.some(
    (pattern) => pattern.exec(invitation.endpoint)?.[0] === invitation.endpoint
  );
  if (!validEndpoint || typeof invitation.token !== "string" || invitation.token.length !== 128 || !/^[0-9a-f]{128}$/i.test(invitation.token) || typeof invitation.challenge !== "string" || invitation.challenge.length !== 64 || !/^[0-9a-f]{64}$/i.test(invitation.challenge)) {
    throw new Error("\u4F34\u4FA3\u9080\u8BF7\u683C\u5F0F\u65E0\u6548\uFF0C\u8BF7\u4ECE\u8003\u516C AI \u8F6F\u4EF6\u91CD\u65B0\u6253\u5F00\u3002");
  }
  return invitation;
}
function createHelloParams(invitation) {
  const clientNonce = (0, import_node_crypto.randomBytes)(24).toString("hex");
  const nonce = Buffer.from(clientNonce, "utf8");
  const nonceLength = Buffer.alloc(8);
  nonceLength.writeBigUInt64LE(BigInt(nonce.byteLength));
  const message = Buffer.concat([
    Buffer.from("akaogong-obsidian-companion-v1\0", "utf8"),
    Buffer.from(invitation.challenge, "hex"),
    nonceLength,
    nonce
  ]);
  return {
    pluginVersion: PLUGIN_VERSION,
    clientNonce,
    challengeResponse: (0, import_node_crypto.createHmac)(
      "sha256",
      Buffer.from(invitation.token, "hex")
    ).update(message).digest("hex")
  };
}
function encodeRequest(method, params) {
  const requestId = (0, import_node_crypto.randomUUID)();
  const body = Buffer.from(
    JSON.stringify({
      protocolVersion: PROTOCOL_VERSION,
      requestId,
      method,
      params
    }),
    "utf8"
  );
  if (body.byteLength > MAX_FRAME_BYTES) {
    throw new Error("\u4F34\u4FA3\u8BF7\u6C42\u8D85\u8FC7\u5B89\u5168\u5927\u5C0F\u9650\u5236\u3002");
  }
  const prefix = Buffer.alloc(4);
  prefix.writeUInt32LE(body.byteLength);
  return { requestId, frame: Buffer.concat([prefix, body]) };
}
function sanitizeMarkdown(markdown) {
  return markdown.replace(/<[^>]*>/g, "").replace(/!\[\[[^\]]+\]\]/g, "").replace(/!\[[^\]]*\]\([^)]*\)/g, "").replace(/!\[([^\]]*)\]\((?:https?|file|app|obsidian):[^)]*\)/gi, "$1").replace(/\[([^\]]+)\]\((?:https?|file|app|obsidian):[^)]*\)/gi, "$1");
}
function validateAssetChunk(value, resourceId, expectedOffset) {
  if (!value || typeof value !== "object") throw new Error("\u9644\u4EF6\u54CD\u5E94\u683C\u5F0F\u65E0\u6548\u3002");
  const chunk = value;
  if (chunk.resourceId !== resourceId || !/^asset:[0-9a-f]{64}$/.test(resourceId) || !ALLOWED_ASSET_MIME_TYPES.has(chunk.mimeType ?? "") || !Number.isSafeInteger(chunk.totalSize) || (chunk.totalSize ?? 0) < 0 || (chunk.totalSize ?? 0) > MAX_ASSET_BYTES || chunk.offset !== expectedOffset || typeof chunk.dataBase64 !== "string" || !/^(?:[A-Za-z0-9+/]{4})*(?:[A-Za-z0-9+/]{2}==|[A-Za-z0-9+/]{3}=)?$/.test(
    chunk.dataBase64
  ) || typeof chunk.eof !== "boolean" || !/^[0-9a-f]{64}$/.test(chunk.sha256 ?? "")) {
    throw new Error("\u9644\u4EF6\u54CD\u5E94\u683C\u5F0F\u65E0\u6548\u3002");
  }
  const decodedLength = Buffer.from(chunk.dataBase64, "base64").byteLength;
  if (decodedLength > MAX_ASSET_CHUNK_BYTES || expectedOffset + decodedLength > chunk.totalSize || chunk.eof && expectedOffset + decodedLength !== chunk.totalSize || !chunk.eof && decodedLength === 0) {
    throw new Error("\u9644\u4EF6\u5206\u5757\u8303\u56F4\u65E0\u6548\u3002");
  }
  return chunk;
}
function assetDataUrl(chunks, mimeType, sha256) {
  if (!ALLOWED_ASSET_MIME_TYPES.has(mimeType) || !/^[0-9a-f]{64}$/.test(sha256)) {
    throw new Error("\u9644\u4EF6\u5143\u6570\u636E\u65E0\u6548\u3002");
  }
  const bytes = Buffer.concat(chunks);
  if (bytes.byteLength > MAX_ASSET_BYTES) throw new Error("\u9644\u4EF6\u8D85\u8FC7\u5B89\u5168\u5927\u5C0F\u9650\u5236\u3002");
  if ((0, import_node_crypto.createHash)("sha256").update(bytes).digest("hex") !== sha256) {
    throw new Error("\u9644\u4EF6\u5B8C\u6574\u6027\u6821\u9A8C\u5931\u8D25\u3002");
  }
  return `data:${mimeType};base64,${bytes.toString("base64")}`;
}

// src/client.ts
var CompanionClient = class {
  socket = null;
  received = Buffer.alloc(0);
  pending = /* @__PURE__ */ new Map();
  closed = false;
  disconnectHandler = null;
  disconnectNotified = false;
  setDisconnectHandler(handler) {
    this.disconnectHandler = handler;
  }
  async connect(invitation) {
    this.closed = false;
    this.disconnectNotified = false;
    const socket = new import_node_net.Socket();
    this.socket = socket;
    socket.on("data", (chunk) => this.receive(chunk));
    socket.on("error", (error) => this.terminate(error));
    socket.on("close", () => this.terminate(new Error("\u8003\u516C\u77E5\u8BC6\u5E93\u8FDE\u63A5\u5DF2\u5173\u95ED\u3002")));
    await new Promise((resolve, reject) => {
      socket.once("connect", resolve);
      socket.once("error", reject);
      socket.connect(invitation.endpoint);
    });
    await this.request("session.hello", createHelloParams(invitation));
  }
  listTree(parentId, cursor) {
    return this.request("tree.list", {
      parentId,
      cursor,
      pageSize: 100
    });
  }
  getContent(resourceId) {
    return this.request("content.get", { resourceId });
  }
  async getAssetDataUrl(resourceId) {
    let offset = 0;
    let totalSize;
    let mimeType;
    let sha256;
    const chunks = [];
    do {
      const raw = await this.request("asset.read", {
        resourceId,
        offset,
        length: 512 * 1024
      });
      const chunk = validateAssetChunk(raw, resourceId, offset);
      if (totalSize !== void 0 && chunk.totalSize !== totalSize || mimeType !== void 0 && chunk.mimeType !== mimeType || sha256 !== void 0 && chunk.sha256 !== sha256) {
        throw new Error("\u9644\u4EF6\u5206\u5757\u5143\u6570\u636E\u4E0D\u4E00\u81F4\u3002");
      }
      totalSize = chunk.totalSize;
      mimeType = chunk.mimeType;
      sha256 = chunk.sha256;
      const bytes = Buffer.from(chunk.dataBase64, "base64");
      chunks.push(bytes);
      offset += bytes.byteLength;
      if (chunk.eof) break;
    } while (totalSize === void 0 || offset < totalSize);
    if (totalSize === void 0 || mimeType === void 0 || sha256 === void 0) {
      throw new Error("\u9644\u4EF6\u54CD\u5E94\u4E3A\u7A7A\u3002");
    }
    if (offset !== totalSize) throw new Error("\u9644\u4EF6\u5206\u5757\u4E0D\u5B8C\u6574\u3002");
    return assetDataUrl(chunks, mimeType, sha256);
  }
  close() {
    this.closed = true;
    this.socket?.destroy();
    this.socket = null;
    this.terminate(new Error("\u8003\u516C\u77E5\u8BC6\u5E93\u8FDE\u63A5\u5DF2\u505C\u6B62\u3002"));
  }
  request(method, params) {
    if (!this.socket || this.closed) {
      return Promise.reject(new Error("\u8003\u516C\u77E5\u8BC6\u5E93\u5C1A\u672A\u8FDE\u63A5\u3002"));
    }
    const { requestId, frame } = encodeRequest(method, params);
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(requestId);
        reject(new Error("\u8003\u516C\u77E5\u8BC6\u5E93\u8BF7\u6C42\u8D85\u65F6\u3002"));
      }, 15e3);
      this.pending.set(requestId, {
        resolve: (value) => resolve(value),
        reject,
        timer
      });
      this.socket?.write(frame, (error) => {
        if (error) this.rejectRequest(requestId, error);
      });
    });
  }
  receive(chunk) {
    this.received = Buffer.concat([this.received, chunk]);
    while (this.received.byteLength >= 4) {
      const length = this.received.readUInt32LE(0);
      if (length > MAX_FRAME_BYTES) {
        this.close();
        return;
      }
      if (this.received.byteLength < length + 4) return;
      const body = this.received.subarray(4, length + 4);
      this.received = this.received.subarray(length + 4);
      try {
        this.handleResponse(JSON.parse(body.toString("utf8")));
      } catch {
        this.close();
      }
    }
  }
  handleResponse(response) {
    if (response.protocolVersion !== PROTOCOL_VERSION || typeof response.requestId !== "string") {
      throw new Error("\u4F34\u4FA3\u54CD\u5E94\u683C\u5F0F\u65E0\u6548\u3002");
    }
    const pending = this.pending.get(response.requestId);
    if (!pending) throw new Error("\u4F34\u4FA3\u54CD\u5E94\u4E0E\u5F53\u524D\u8BF7\u6C42\u4E0D\u5339\u914D\u3002");
    clearTimeout(pending.timer);
    this.pending.delete(response.requestId);
    if (response.ok && response.result !== void 0) {
      pending.resolve(response.result);
      return;
    }
    const message = response.error?.action ? `${response.error.message} ${response.error.action}` : response.error?.message || "\u8003\u516C\u77E5\u8BC6\u5E93\u8BF7\u6C42\u5931\u8D25\u3002";
    pending.reject(new Error(message));
  }
  rejectRequest(requestId, error) {
    const pending = this.pending.get(requestId);
    if (!pending) return;
    clearTimeout(pending.timer);
    this.pending.delete(requestId);
    pending.reject(error);
  }
  failAll(error) {
    for (const [requestId] of this.pending) this.rejectRequest(requestId, error);
  }
  terminate(error) {
    this.closed = true;
    this.socket = null;
    this.failAll(error);
    if (this.disconnectNotified) return;
    this.disconnectNotified = true;
    this.disconnectHandler?.();
  }
};

// src/connection.ts
var CompanionConnectionCoordinator = class {
  constructor(createClient, onConnected, onDisconnected) {
    this.createClient = createClient;
    this.onConnected = onConnected;
    this.onDisconnected = onDisconnected;
  }
  createClient;
  onConnected;
  onDisconnected;
  current = null;
  pending = null;
  generation = 0;
  connect(invitation) {
    const key = invitationKey(invitation);
    if (this.current?.key === key) return Promise.resolve(this.current.client);
    if (this.pending?.key === key) return this.pending.promise;
    this.pending?.client.close();
    const client = this.createClient();
    const generation = ++this.generation;
    const promise = this.establish(key, client, invitation, generation);
    this.pending = { key, client, promise };
    void promise.then(
      () => this.clearPending(promise),
      () => this.clearPending(promise)
    );
    return promise;
  }
  close() {
    this.generation += 1;
    this.pending?.client.close();
    this.pending = null;
    this.current?.client.close();
    this.current = null;
  }
  clearPending(promise) {
    if (this.pending?.promise === promise) this.pending = null;
  }
  async establish(key, client, invitation, generation) {
    try {
      await client.connect(invitation);
      if (generation !== this.generation) {
        throw new Error("\u4F34\u4FA3\u9080\u8BF7\u5DF2\u88AB\u65B0\u7684\u8FDE\u63A5\u66FF\u4EE3\u3002");
      }
      const previous = this.current;
      this.current = { key, client };
      client.setDisconnectHandler(() => {
        if (this.current?.client !== client) return;
        this.current = null;
        this.onDisconnected();
      });
      try {
        await this.onConnected(client);
      } catch (error) {
        if (this.current?.client === client) this.current = previous;
        throw error;
      }
      previous?.client.close();
      return client;
    } catch (error) {
      client.close();
      throw error;
    }
  }
};
function invitationKey(invitation) {
  return `${invitation.endpoint}\0${invitation.challenge}`;
}

// src/view.ts
var import_obsidian = require("obsidian");
var COMPANION_VIEW_TYPE = "akaogong-companion-view";
var COMPANION_DIRECTORY_VIEW_TYPE = "akaogong-companion-directory-view";
var COMPANION_OUTLINE_VIEW_TYPE = "akaogong-companion-outline-view";
var CompanionDirectoryView = class extends import_obsidian.ItemView {
  constructor(leaf, openResource) {
    super(leaf);
    this.openResource = openResource;
  }
  openResource;
  client = null;
  tree = null;
  searchInput = null;
  treeStatus = null;
  selectedButton = null;
  getViewType() {
    return COMPANION_DIRECTORY_VIEW_TYPE;
  }
  getDisplayText() {
    return "\u8003\u516C\u77E5\u8BC6\u5E93\u76EE\u5F55";
  }
  getIcon() {
    return "folder-tree";
  }
  async onOpen() {
    this.renderShell();
  }
  async onClose() {
    this.client = null;
  }
  async setClient(client) {
    this.client = client;
    this.renderShell();
    if (client) await this.loadNodes();
  }
  renderShell() {
    this.containerEl.replaceChildren();
    this.containerEl.className = "akaogong-companion akaogong-companion-directory";
    const toolbar = document.createElement("div");
    toolbar.className = "akaogong-companion__directory-toolbar";
    const title = document.createElement("strong");
    title.textContent = "\u8003\u516C\u77E5\u8BC6\u5E93";
    const state = document.createElement("span");
    state.className = "akaogong-companion__directory-state";
    state.textContent = this.client ? "\u53EA\u8BFB" : "\u672A\u8FDE\u63A5";
    toolbar.append(title, state);
    const search = document.createElement("div");
    search.className = "akaogong-companion__search";
    this.searchInput = document.createElement("input");
    this.searchInput.type = "search";
    this.searchInput.placeholder = "\u7B5B\u9009\u5DF2\u5C55\u5F00\u7684\u76EE\u5F55";
    this.searchInput.setAttribute("aria-label", "\u7B5B\u9009\u77E5\u8BC6\u5E93\u76EE\u5F55");
    this.searchInput.disabled = !this.client;
    this.searchInput.addEventListener("input", () => this.filterTree());
    search.append(this.searchInput);
    this.treeStatus = document.createElement("p");
    this.treeStatus.className = "akaogong-companion__tree-status";
    this.treeStatus.textContent = this.client ? "\u5730\u533A \xB7 \u5E74\u4EFD \xB7 \u8BD5\u5377 \xB7 \u9898\u578B" : "\u8BF7\u4ECE\u8003\u516C AI \u8F6F\u4EF6\u6253\u5F00\u77E5\u8BC6\u5E93";
    this.tree = document.createElement("nav");
    this.tree.className = "akaogong-companion__tree";
    this.tree.setAttribute("aria-label", "\u8003\u516C\u77E5\u8BC6\u5E93\u76EE\u5F55");
    this.containerEl.append(toolbar, search, this.treeStatus, this.tree);
  }
  async loadNodes(parentId, target = this.tree) {
    if (!this.client || !target) return;
    try {
      let cursor;
      do {
        const page = await this.client.listTree(parentId, cursor);
        for (const node of page.items) target.append(this.nodeElement(node));
        cursor = page.nextCursor;
      } while (cursor);
    } catch (error) {
      this.showError(error);
    }
  }
  nodeElement(node) {
    const wrapper = document.createElement("div");
    wrapper.className = `akaogong-companion__node akaogong-companion__node--${node.nodeType}`;
    wrapper.dataset.title = node.title.toLocaleLowerCase();
    const button = document.createElement("button");
    button.type = "button";
    button.className = "akaogong-companion__node-button";
    button.title = node.title;
    const icon = document.createElement("span");
    icon.className = "akaogong-companion__node-icon";
    icon.setAttribute("aria-hidden", "true");
    icon.textContent = node.hasChildren ? "\u203A" : "";
    const kindIcon = document.createElement("span");
    kindIcon.className = "akaogong-companion__node-kind";
    kindIcon.setAttribute("aria-hidden", "true");
    (0, import_obsidian.setIcon)(kindIcon, node.hasChildren ? "folder" : "file-text");
    const label = document.createElement("span");
    label.className = "akaogong-companion__node-label";
    label.textContent = node.title;
    button.append(icon, kindIcon, label);
    if (node.questionCount !== void 0 && node.nodeType !== "question") {
      const count = document.createElement("span");
      count.className = "akaogong-companion__node-count";
      count.textContent = `${node.questionCount}`;
      count.setAttribute("aria-label", `${node.questionCount} \u9053\u9898`);
      button.append(count);
    }
    button.addEventListener("click", async () => {
      if (node.hasChildren) {
        let children = wrapper.querySelector(":scope > .akaogong-companion__children");
        if (children) {
          children.hidden = !children.hidden;
          button.setAttribute("aria-expanded", String(!children.hidden));
          wrapper.classList.toggle("is-expanded", !children.hidden);
          return;
        }
        button.classList.add("is-loading");
        button.setAttribute("aria-busy", "true");
        children = document.createElement("div");
        children.className = "akaogong-companion__children";
        wrapper.append(children);
        await this.loadNodes(node.resourceId, children);
        button.classList.remove("is-loading");
        button.removeAttribute("aria-busy");
        button.setAttribute("aria-expanded", "true");
        wrapper.classList.add("is-expanded");
        this.filterTree();
        return;
      }
      await this.openResource(node.resourceId);
      this.selectedButton?.classList.remove("is-selected");
      button.classList.add("is-selected");
      this.selectedButton = button;
    });
    if (node.hasChildren) button.setAttribute("aria-expanded", "false");
    wrapper.append(button);
    return wrapper;
  }
  filterTree() {
    if (!this.tree) return;
    const query = this.searchInput?.value.trim().toLocaleLowerCase() ?? "";
    let visible = 0;
    for (const node of Array.from(
      this.tree.querySelectorAll(".akaogong-companion__node")
    )) {
      if (node.parentElement?.closest(".akaogong-companion__node")) continue;
      const matches = !query || (node.textContent ?? "").toLocaleLowerCase().includes(query);
      node.hidden = !matches;
      if (matches) visible += 1;
    }
    if (this.treeStatus) {
      this.treeStatus.textContent = query ? visible > 0 ? `\u5DF2\u7B5B\u9009\u5F53\u524D\u5C55\u5F00\u76EE\u5F55\uFF0C\u663E\u793A ${visible} \u4E2A\u5730\u533A` : "\u5F53\u524D\u5C55\u5F00\u76EE\u5F55\u6CA1\u6709\u5339\u914D\u9879\uFF0C\u8BF7\u5148\u5C55\u5F00\u5BF9\u5E94\u5730\u533A" : "\u5730\u533A \xB7 \u5E74\u4EFD \xB7 \u8BD5\u5377 \xB7 \u9898\u578B";
    }
  }
  showError(error) {
    if (!this.treeStatus) return;
    this.treeStatus.textContent = error instanceof Error ? error.message : "\u8003\u516C\u77E5\u8BC6\u5E93\u76EE\u5F55\u8BFB\u53D6\u5931\u8D25\u3002";
  }
};
var CompanionContentView = class extends import_obsidian.ItemView {
  constructor(leaf, updateOutline) {
    super(leaf);
    this.updateOutline = updateOutline;
  }
  updateOutline;
  client = null;
  content = null;
  getViewType() {
    return COMPANION_VIEW_TYPE;
  }
  getDisplayText() {
    return "\u8003\u516C\u77E5\u8BC6\u5E93\u6B63\u6587";
  }
  getIcon() {
    return "book-open-text";
  }
  async onOpen() {
    this.renderShell();
  }
  async onClose() {
    this.client = null;
    this.updateOutline(null, []);
  }
  setClient(client) {
    this.client = client;
    this.renderShell();
  }
  renderShell() {
    this.updateOutline(null, []);
    this.containerEl.replaceChildren();
    this.containerEl.className = "akaogong-companion akaogong-companion-content";
    this.content = document.createElement("article");
    this.content.className = "akaogong-companion__content";
    const emptyTitle = document.createElement("h3");
    emptyTitle.textContent = this.client ? "\u4ECE\u5DE6\u4FA7\u76EE\u5F55\u9009\u62E9\u9898\u76EE" : "\u5F53\u524D\u6CA1\u6709\u53EF\u7528\u8FDE\u63A5";
    const emptyHint = document.createElement("p");
    emptyHint.textContent = this.client ? "\u5C55\u5F00\u5730\u533A\u3001\u5E74\u4EFD\u548C\u8BD5\u5377\uFF0C\u70B9\u51FB\u9898\u76EE\u540E\u5728\u6B64\u5904\u9605\u8BFB\u3002" : "\u8BF7\u4ECE\u8003\u516C AI \u8F6F\u4EF6\u91CD\u65B0\u6253\u5F00\u77E5\u8BC6\u5E93\u3002";
    const empty = document.createElement("div");
    empty.className = "akaogong-companion__empty";
    empty.append(emptyTitle, emptyHint);
    this.content.append(empty);
    this.containerEl.append(this.content);
  }
  async openContent(resourceId) {
    if (!this.client || !this.content) return;
    this.content.replaceChildren();
    const loading = document.createElement("div");
    loading.className = "akaogong-companion__loading";
    loading.textContent = "\u6B63\u5728\u8BFB\u53D6\u9898\u76EE\u2026";
    this.content.append(loading);
    try {
      const resource = await this.client.getContent(resourceId);
      this.content.replaceChildren();
      const watermark = document.createElement("div");
      watermark.className = "akaogong-companion__watermark";
      watermark.textContent = `${resource.watermark.customerLabel} \xB7 \u8BBE\u5907 ${resource.watermark.deviceSuffix}`;
      const markdown = document.createElement("div");
      markdown.className = "akaogong-companion__markdown markdown-rendered";
      markdown.addEventListener("click", (event) => {
        const link = event.target?.closest("a");
        if (link) event.preventDefault();
      });
      const promptAssets = await this.assetGroup(
        resource.promptAttachmentResourceIds,
        "\u9898\u5E72\u9644\u4EF6"
      );
      const explanationAssets = await this.assetGroup(
        resource.explanationAttachmentResourceIds,
        "\u89E3\u6790\u9644\u4EF6"
      );
      this.content.append(watermark, promptAssets, markdown, explanationAssets);
      await import_obsidian.MarkdownRenderer.render(
        this.app,
        sanitizeMarkdown(resource.markdown),
        markdown,
        "akaogong-companion",
        this
      );
      const items = Array.from(
        markdown.querySelectorAll("h1, h2, h3, h4, h5, h6")
      ).map((target) => ({
        level: Number(target.tagName.slice(1)),
        target,
        text: target.textContent?.trim() || resource.title
      }));
      this.updateOutline(resource.title, items);
    } catch (error) {
      this.updateOutline(null, []);
      this.showError(error);
    }
  }
  async assetGroup(resourceIds, label) {
    const group = document.createElement("section");
    group.className = "akaogong-companion__assets";
    group.setAttribute("aria-label", label);
    for (const [index, resourceId] of resourceIds.entries()) {
      try {
        const image = document.createElement("img");
        image.alt = `${label} ${index + 1}`;
        image.loading = "lazy";
        image.decoding = "async";
        image.src = await this.client?.getAssetDataUrl(resourceId) ?? "";
        group.append(image);
      } catch {
        const unavailable = document.createElement("p");
        unavailable.className = "akaogong-companion__asset-error";
        unavailable.textContent = `${label}\u6682\u65F6\u65E0\u6CD5\u8BFB\u53D6\u3002`;
        group.append(unavailable);
      }
    }
    return group;
  }
  showError(error) {
    if (!this.content) return;
    this.content.textContent = error instanceof Error ? error.message : "\u8003\u516C\u77E5\u8BC6\u5E93\u8BFB\u53D6\u5931\u8D25\u3002";
  }
};
var CompanionOutlineView = class extends import_obsidian.ItemView {
  title = null;
  items = [];
  constructor(leaf) {
    super(leaf);
  }
  getViewType() {
    return COMPANION_OUTLINE_VIEW_TYPE;
  }
  getDisplayText() {
    return "\u9898\u76EE\u5927\u7EB2";
  }
  getIcon() {
    return "list-tree";
  }
  async onOpen() {
    this.render();
  }
  async onClose() {
    this.title = null;
    this.items = [];
  }
  setOutline(title, items) {
    this.title = title;
    this.items = title ? items : [];
    this.render();
  }
  render() {
    this.containerEl.replaceChildren();
    this.containerEl.className = "akaogong-companion akaogong-companion-outline";
    const heading = document.createElement("strong");
    heading.className = "akaogong-companion__outline-title";
    heading.textContent = this.title ?? "\u9898\u76EE\u5927\u7EB2";
    const navigation = document.createElement("nav");
    navigation.className = "akaogong-companion__outline";
    navigation.setAttribute("aria-label", "\u5F53\u524D\u9898\u76EE\u5927\u7EB2");
    if (!this.title || this.items.length === 0) {
      const empty = document.createElement("p");
      empty.className = "akaogong-companion__outline-empty";
      empty.textContent = this.title ? "\u5F53\u524D\u9898\u76EE\u6CA1\u6709\u53EF\u7528\u6807\u9898\u3002" : "\u4ECE\u5DE6\u4FA7\u76EE\u5F55\u6253\u5F00\u9898\u76EE\u540E\u663E\u793A\u5927\u7EB2\u3002";
      navigation.append(empty);
    } else {
      const baseLevel = Math.min(...this.items.map((item) => item.level));
      for (const item of this.items) {
        const button = document.createElement("button");
        button.type = "button";
        button.className = "akaogong-companion__outline-link";
        button.style.setProperty("--akaogong-outline-depth", String(item.level - baseLevel));
        button.textContent = item.text;
        button.addEventListener("click", () => {
          item.target.scrollIntoView({ block: "start", behavior: "smooth" });
        });
        navigation.append(button);
      }
    }
    this.containerEl.append(heading, navigation);
  }
};

// src/main.ts
var AkaogongCompanionPlugin = class extends import_obsidian2.Plugin {
  client = null;
  connection = new CompanionConnectionCoordinator(
    () => new CompanionClient(),
    async (client) => {
      this.client = client;
      try {
        const { directory, content, outline } = await this.activateViews();
        content.setClient(client);
        outline.setOutline(null, []);
        await directory.setClient(client);
      } catch (error) {
        if (this.client === client) {
          this.client = null;
          this.clearViews();
        }
        throw error;
      }
    },
    () => {
      this.client = null;
      this.clearViews();
    }
  );
  async onload() {
    this.registerView(
      COMPANION_VIEW_TYPE,
      (leaf) => new CompanionContentView(leaf, (title, items) => this.updateOutline(title, items))
    );
    this.registerView(
      COMPANION_DIRECTORY_VIEW_TYPE,
      (leaf) => new CompanionDirectoryView(leaf, (resourceId) => this.openResource(resourceId))
    );
    this.registerView(
      COMPANION_OUTLINE_VIEW_TYPE,
      (leaf) => new CompanionOutlineView(leaf)
    );
    this.registerObsidianProtocolHandler(
      "akaogong-companion",
      async (params) => {
        try {
          const invitation = parseInvitation(params);
          await this.connection.connect(invitation);
          new import_obsidian2.Notice("\u8003\u516C\u77E5\u8BC6\u5E93\u5DF2\u8FDE\u63A5\u3002", 3e3);
        } catch (error) {
          new import_obsidian2.Notice(
            error instanceof Error ? error.message : "\u8003\u516C\u77E5\u8BC6\u5E93\u8FDE\u63A5\u5931\u8D25\u3002",
            8e3
          );
        }
      }
    );
    this.addCommand({
      id: "open-companion-view",
      name: "\u6253\u5F00\u8003\u516C\u77E5\u8BC6\u5E93\u76EE\u5F55\u548C\u6B63\u6587",
      callback: () => this.activateViews().then(() => void 0)
    });
  }
  onunload() {
    this.connection.close();
    this.client = null;
  }
  async activateViews() {
    let contentLeaf = this.app.workspace.getLeavesOfType(COMPANION_VIEW_TYPE)[0];
    if (!contentLeaf) {
      contentLeaf = this.app.workspace.getLeaf("tab");
      await contentLeaf.setViewState({ type: COMPANION_VIEW_TYPE, active: true });
    }
    let directoryLeaf = this.app.workspace.getLeavesOfType(COMPANION_DIRECTORY_VIEW_TYPE)[0];
    if (!directoryLeaf) {
      const leftLeaf = this.app.workspace.getLeftLeaf(false) ?? this.app.workspace.getLeftLeaf(true);
      if (!leftLeaf) throw new Error("Obsidian \u5DE6\u4FA7\u76EE\u5F55\u680F\u65E0\u6CD5\u6253\u5F00\u3002");
      directoryLeaf = leftLeaf;
      await leftLeaf.setViewState({ type: COMPANION_DIRECTORY_VIEW_TYPE, active: true });
    }
    let outlineLeaf = this.app.workspace.getLeavesOfType(COMPANION_OUTLINE_VIEW_TYPE)[0];
    if (!outlineLeaf) {
      const rightLeaf = this.app.workspace.getRightLeaf(false) ?? this.app.workspace.getRightLeaf(true);
      if (!rightLeaf) throw new Error("Obsidian \u53F3\u4FA7\u5927\u7EB2\u680F\u65E0\u6CD5\u6253\u5F00\u3002");
      outlineLeaf = rightLeaf;
      await rightLeaf.setViewState({ type: COMPANION_OUTLINE_VIEW_TYPE, active: true });
    }
    await this.app.workspace.revealLeaf(directoryLeaf);
    await this.app.workspace.revealLeaf(outlineLeaf);
    await this.app.workspace.revealLeaf(contentLeaf);
    if (!(directoryLeaf.view instanceof CompanionDirectoryView)) {
      throw new Error("\u8003\u516C\u77E5\u8BC6\u5E93\u76EE\u5F55\u672A\u6B63\u786E\u52A0\u8F7D\u3002");
    }
    if (!(contentLeaf.view instanceof CompanionContentView)) {
      throw new Error("\u8003\u516C\u77E5\u8BC6\u5E93\u6B63\u6587\u672A\u6B63\u786E\u52A0\u8F7D\u3002");
    }
    if (!(outlineLeaf.view instanceof CompanionOutlineView)) {
      throw new Error("\u8003\u516C\u77E5\u8BC6\u5E93\u5927\u7EB2\u672A\u6B63\u786E\u52A0\u8F7D\u3002");
    }
    return { directory: directoryLeaf.view, content: contentLeaf.view, outline: outlineLeaf.view };
  }
  async openResource(resourceId) {
    if (!this.client) throw new Error("\u8003\u516C\u77E5\u8BC6\u5E93\u5C1A\u672A\u8FDE\u63A5\u3002");
    const { content } = await this.activateViews();
    content.setClient(this.client);
    await content.openContent(resourceId);
  }
  clearViews() {
    for (const leaf of this.app.workspace.getLeavesOfType(COMPANION_DIRECTORY_VIEW_TYPE)) {
      if (leaf.view instanceof CompanionDirectoryView) void leaf.view.setClient(null);
    }
    for (const leaf of this.app.workspace.getLeavesOfType(COMPANION_VIEW_TYPE)) {
      if (leaf.view instanceof CompanionContentView) leaf.view.setClient(null);
    }
    this.updateOutline(null, []);
  }
  updateOutline(title, items) {
    for (const leaf of this.app.workspace.getLeavesOfType(COMPANION_OUTLINE_VIEW_TYPE)) {
      if (leaf.view instanceof CompanionOutlineView) leaf.view.setOutline(title, items);
    }
  }
};
