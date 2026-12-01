"use strict";

const $ = (selector) => document.querySelector(selector);
const ui = {
    shell: $("#shell"),
    threads: $("#threads"),
    history: $(".history"),
    messages: $("#messages"),
    name: $("#name"),
    avatar: $("#avatar"),
    search: $("#search"),
    form: $("#composer"),
    input: $("#text"),
    send: $("#send"),
    sample: $("#sample"),
    status: $("#status"),
};

let threads = [];
let active = null;
let busy = false;
let refreshJob = null;
let reload = false;
let hasData = false;
let previous = null;
let composing = false;
let imeEnter = false;

async function request(path, body) {
    const options = {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(body),
    };
    const response = await fetch(path, options);
    if (response.status === 204) return null;
    const data = await response.json();
    if (!response.ok) throw new Error(data.error ?? "Không thể thực hiện yêu cầu.");
    return data;
}

function element(tag, className, text) {
    const node = document.createElement(tag);
    if (className) node.className = className;
    node.textContent = text ?? "";
    return node;
}

function renderThreads() {
    const query = ui.search.value.trim().normalize("NFC").toLocaleLowerCase("vi");
    const picked = threads.filter((thread) => thread.name.toLocaleLowerCase("vi").includes(query));
    const buttons = picked.map((thread) => {
        const button = element("button", "thread");
        button.type = "button";
        button.dataset.id = thread.id;
        button.setAttribute("aria-pressed", String(thread.id === active));
        const label = element("div", "thread-copy");
        label.append(element("strong", "", thread.name), element("small", "", thread.preview));
        button.append(element("div", "avatar " + thread.tone, thread.initials), label);
        if (thread.unread) button.append(element("span", "badge", String(thread.unread)));
        return button;
    });
    if (!buttons.length) buttons.push(element("p", "empty", "Không tìm thấy cuộc trò chuyện."));
    const focusedId = ui.threads.contains(document.activeElement) ? document.activeElement.dataset.id : null;
    ui.threads.replaceChildren(...buttons);
    if (focusedId) buttons.find((button) => button.dataset.id === focusedId)?.focus({ preventScroll: true });
}

function renderThread(thread) {
    if (ui.messages.dataset.thread === String(thread.id)
        && ui.messages.dataset.last === String(thread.messages.at(-1)?.id)
        && ui.messages.dataset.epoch === previous?.epoch) return;
    ui.name.textContent = thread.name;
    ui.avatar.textContent = thread.initials;
    ui.avatar.className = "avatar " + thread.tone;
    ui.messages.dataset.epoch = previous?.epoch;
    ui.messages.dataset.thread = thread.id;
    ui.messages.dataset.last = String(thread.messages.at(-1)?.id);
    ui.messages.replaceChildren(...thread.messages.map((message) => (
        element("p", "bubble" + (message.mine ? " mine" : ""), message.text)
    )));
    ui.history.scrollTop = ui.history.scrollHeight;
}

function controls() {
    const disabled = !active || busy || !hasData;
    for (const node of [ui.send, ui.sample]) node.disabled = disabled;
    ui.input.readOnly = busy;
    ui.input.disabled = !active || !hasData;
}

function refresh(force = false) {
    if (busy && !force) return Promise.resolve();
    reload = true;
    if (!refreshJob) {
        refreshJob = (async () => {
            while (reload) {
                reload = false;
                try {
                    await load();
                } catch {
                    if (!hasData) ui.status.textContent = "Chưa kết nối được với Kola trên máy này. Trang sẽ thử lại.";
                }
            }
        })().finally(() => { refreshJob = null; });
    }
    return refreshJob;
}

async function load() {
    const selection = active ?? 0;
    const path = "/api/snapshot/" + selection;
    const cached = previous?.path === path ? previous : null;
    const response = await fetch(path, {
        cache: "no-store",
        headers: cached?.tag ? { "If-None-Match": cached.tag } : {},
    });
    if (!response.ok && response.status !== 304) throw new Error("Không thể tải hộp thư.");
    const data = response.status === 304 ? cached.data : await response.json();
    if (selection !== (active ?? 0)) return;
    if (response.status !== 304) {
        const tag = response.headers.get("ETag");
        previous = { path, tag, data, epoch: tag?.split("-")[0] };
    }

    const thread = data.thread;
    if (active === null) active = thread.id;
    const visible = ui.shell.classList.contains("show-chat") || !matchMedia("(max-width: 730px)").matches;
    const nextThreads = data.threads;
    if (visible && thread.unread) {
        try {
            await request("/api/threads/" + thread.id + "/read", {
                through: thread.messages.at(-1)?.id,
            });
        } catch {
            // A message can arrive between reading the snapshot and marking it.
            // The next refresh will pick up that message without marking it prematurely.
        }
        if (thread.id !== active) return;
    }

    renderThread(thread);
    const changed = threads !== nextThreads;
    threads = nextThreads;
    if (!hasData || changed) renderThreads();
    if (!hasData) ui.status.textContent = "";
    hasData = true;
    controls();
}

async function operate(callback, success) {
    if (busy || active === null) return;
    const id = active;
    busy = true;
    controls();
    ui.status.textContent = "";
    try {
        await callback("/api/threads/" + id);
        if (active === id) {
            ui.status.textContent = success;
            await refresh(true);
        }
    } catch (error) {
        if (active === id) ui.status.textContent = error.message;
    } finally {
        busy = false;
        controls();
    }
}

function showList() {
    ui.shell.classList.remove("show-chat");
    ui.search.focus();
}

ui.threads.addEventListener("click", async (event) => {
    const button = event.target.closest("button[data-id]");
    if (!button || busy) return;
    const next = Number(button.dataset.id);
    if (next !== active) {
        active = next;
        ui.input.value = "";
        ui.status.textContent = "";
        hasData = false;
        delete ui.messages.dataset.thread;
        ui.messages.replaceChildren();
        controls();
    }
    ui.shell.classList.add("show-chat");
    renderThreads();
    await refresh();
});

ui.search.addEventListener("input", renderThreads);
$(".rail-button").addEventListener("click", showList);
$("#back").addEventListener("click", showList);
ui.sample.addEventListener("click", () => operate(
    (path) => request(path + "/demo", {}),
    "Đã nạp tin mẫu. Mỗi cuộc trò chuyện chỉ có một tin mẫu.",
));
ui.input.addEventListener("compositionstart", () => { composing = true; });
ui.input.addEventListener("compositionend", () => { composing = false; });
ui.input.addEventListener("keydown", (event) => {
    if (event.key === "Enter" && (composing || event.isComposing || event.keyCode === 229)) {
        imeEnter = true;
        setTimeout(() => { imeEnter = false; }, 0);
    }
});
ui.form.addEventListener("submit", async (event) => {
    event.preventDefault();
    if (composing || imeEnter) return;
    const text = ui.input.value;
    if (!text.trim()) {
        ui.status.textContent = "Nhập tin nhắn trước khi gửi.";
        return;
    }
    await operate(async (path) => {
        await request(path + "/messages", { text });
        ui.input.value = "";
    }, "Đã gửi trong bản thử nghiệm.");
    ui.input.focus();
});
document.addEventListener("visibilitychange", () => {
    if (!document.hidden) refresh();
});
window.addEventListener("online", () => refresh());
refresh();
setInterval(() => {
    if (!document.hidden) refresh();
}, 2_500);
